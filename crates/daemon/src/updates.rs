//! Asks GitHub whether a newer Hestia release is out: twice a day on the stable channel, so the app can show its update
//! button, and whenever the window asks (`POST /v1/updates/check`), on the channel the person chose there: stable, or
//! beta as well. The request carries nothing about the lab: only the generic user agent. `[updates] check = false` in
//! `config.toml` turns the twice-daily check off. While the repository has no public release, GitHub answers 404.

use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use axum::Json;
use axum::http::StatusCode;
use hestia_net::{Client, NetError, Pin, Trust};
use hestia_proto::{Release, UpdateCheckRequest, UpdateStatus};
use serde::Deserialize;

use crate::api::ApiError;

/// GitHub's API.
const API: &str = "https://api.github.com";
/// The newest published stable release of Hestia.
const LATEST: &str = "/repos/buun-group/hestia-controller/releases/latest";
/// The newest releases, betas included, newest first.
const RECENT: &str = "/repos/buun-group/hestia-controller/releases?per_page=20";
/// One release, by tag.
const BY_TAG: &str = "/repos/buun-group/hestia-controller/releases/tags/v";
/// How long after start the first check waits, so it never slows startup.
const FIRST_AFTER: Duration = Duration::from_secs(10);
/// How often it checks after that.
const EVERY: Duration = Duration::from_hours(12);
/// The version this daemon is.
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// GitHub's status for a repository with no public release yet.
const NOT_FOUND: u16 = 404;
/// The rank of a stable release against betas of the same version.
const STABLE_RANK: u8 = 1;

/// The newest release found, when it is newer than this daemon. Cheap to clone.
pub type Latest = Arc<RwLock<Option<Release>>>;

/// One release as GitHub describes it.
#[derive(Deserialize)]
pub struct Answer {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    /// Its files.
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// One file of a release.
#[derive(Deserialize)]
pub struct Asset {
    /// Its file name.
    pub name: String,
    /// Where it downloads from.
    pub browser_download_url: String,
}

impl Answer {
    /// True for a published release of this repository.
    fn usable(&self) -> bool {
        !self.draft && self.html_url.starts_with(hestia_proto::REPOSITORY)
    }

    fn release(&self) -> Release {
        Release { version: self.tag_name.trim_start_matches('v').to_owned(), url: self.html_url.clone(), beta: self.prerelease }
    }
}

/// The release the last check found, if any.
pub fn current(latest: &Latest) -> Option<Release> {
    latest.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Checks the stable channel now and then every [`EVERY`], keeping what it finds in `latest`. Never returns.
pub async fn run(latest: Latest) {
    tokio::time::sleep(FIRST_AFTER).await;
    loop {
        match tokio::task::spawn_blocking(|| newest(false)).await {
            Ok(Ok(found)) => {
                let found = found.filter(|release| newer(&release.version, CURRENT));
                if let Some(release) = &found {
                    tracing::info!(version = %release.version, "a newer Hestia release is out");
                }
                *latest.write().unwrap_or_else(PoisonError::into_inner) = found;
            }
            Ok(Err(error)) => tracing::debug!(%error, "update check failed; trying again later"),
            Err(error) => tracing::debug!(%error, "update check task failed"),
        }
        tokio::time::sleep(EVERY).await;
    }
}

/// `POST /v1/updates/check`: the newest release on the asked channel, and whether it is later than this daemon.
pub async fn check(Json(request): Json<UpdateCheckRequest>) -> Result<Json<UpdateStatus>, ApiError> {
    let found = tokio::task::spawn_blocking(move || newest(request.beta))
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("the update check stopped: {error}.")))?
        .map_err(|error| ApiError(StatusCode::BAD_GATEWAY, format!("cannot reach GitHub to check for updates: {error}.")))?;
    let newer = found.as_ref().is_some_and(|release| newer(&release.version, CURRENT));
    Ok(Json(UpdateStatus { current: CURRENT.to_owned(), latest: found, newer }))
}

/// GitHub's API, with the headers it asks for.
fn github() -> Result<Client, NetError> {
    Ok(Client::new(API, Trust::new(Pin::Public))?
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "hestia-controller"))
}

/// One published release by its version, with its files.
///
/// # Errors
/// When GitHub cannot be reached, or the version is no published release.
pub fn release(version: &str) -> Result<Answer, NetError> {
    let value = github()?.get(&format!("{BY_TAG}{version}"))?;
    let answer: Answer = serde_json::from_value(value).map_err(|error| NetError::Unreadable(error.to_string()))?;
    if answer.usable() { Ok(answer) } else { Err(NetError::Unreadable(format!("v{version} is not a published Hestia release"))) }
}

/// The newest published release: stable only, or betas too.
fn newest(beta: bool) -> Result<Option<Release>, NetError> {
    let route = if beta { RECENT } else { LATEST };
    let value = match github()?.get(route) {
        Ok(value) => value,
        Err(NetError::Status { code: NOT_FOUND, .. }) => return Ok(None),
        Err(error) => return Err(error),
    };
    let answers: Vec<Answer> = if beta { serde_json::from_value(value) } else { serde_json::from_value(value).map(|one| vec![one]) }
        .map_err(|error| NetError::Unreadable(error.to_string()))?;
    Ok(answers.iter().filter(|answer| answer.usable() && (beta || !answer.prerelease)).map(Answer::release).max_by_key(|release| rank(&release.version)))
}

/// A version's place in release order: `major.minor.patch`, then a stable release after its betas, then the beta
/// number (`0.3.0-beta.1` < `0.3.0-beta.2` < `0.3.0`). None when it is not a version.
fn rank(version: &str) -> Option<(u64, u64, u64, u8, u64)> {
    let version = version.trim_start_matches('v');
    let (core, suffix) = version.split_once('-').map_or((version, None), |(core, suffix)| (core, Some(suffix)));
    let core = core.split('+').next()?;
    let mut numbers = core.split('.').map(str::parse::<u64>);
    let (major, minor, patch) = (numbers.next()?.ok()?, numbers.next().unwrap_or(Ok(0)).ok()?, numbers.next().unwrap_or(Ok(0)).ok()?);
    let beta = suffix.map(|suffix| suffix.rsplit('.').next().and_then(|number| number.parse().ok()).unwrap_or(0));
    Some((major, minor, patch, if beta.is_some() { 0 } else { STABLE_RANK }, beta.unwrap_or(0)))
}

/// True when `candidate` is a later version than `current`. A stable release is later than a beta of the same
/// version (`0.3.0` after `0.3.0-beta.2`), so someone on a beta is told once it ships.
fn newer(candidate: &str, current: &str) -> bool {
    matches!((rank(candidate), rank(current)), (Some(later), Some(now)) if later > now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_later_version_counts() {
        assert!(newer("0.2.0", "0.1.0"));
        assert!(newer("v1.0", "0.9.9"));
        assert!(newer("0.1.10", "0.1.9"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
        assert!(!newer("nightly", "0.1.0"));
        assert!(newer("0.3.0", "0.3.0-beta.2"));
        assert!(newer("0.3.0-beta.3", "0.3.0-beta.2"));
        assert!(newer("0.3.0-beta.10", "0.3.0-beta.9"));
        assert!(!newer("0.3.0-beta.1", "0.3.0"));
        assert!(!newer("0.2.9", "0.3.0-beta.1"));
    }
}
