//! Asks GitHub twice a day whether a newer Hestia release is out, so the app can show its update button. The request
//! carries nothing about the lab: only the generic user agent. `[updates] check = false` in `config.toml` turns it off.
//! While the repository has no public release, GitHub answers 404 and nothing shows.

use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use hestia_net::{Client, NetError, Pin, Trust};
use hestia_proto::Release;
use serde::Deserialize;

/// GitHub's API.
const API: &str = "https://api.github.com";
/// The newest published release of Hestia.
const LATEST: &str = "/repos/buun-group/hestia-controller/releases/latest";
/// How long after start the first check waits, so it never slows startup.
const FIRST_AFTER: Duration = Duration::from_secs(10);
/// How often it checks after that.
const EVERY: Duration = Duration::from_hours(12);
/// The version this daemon is.
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// GitHub's status for a repository with no public release yet.
const NOT_FOUND: u16 = 404;

/// The newest release found, when it is newer than this daemon. Cheap to clone.
pub type Latest = Arc<RwLock<Option<Release>>>;

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The release the last check found, if any.
pub fn current(latest: &Latest) -> Option<Release> {
    latest.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Checks now and then every [`EVERY`], keeping what it finds in `latest`. Never returns.
pub async fn run(latest: Latest) {
    tokio::time::sleep(FIRST_AFTER).await;
    loop {
        match tokio::task::spawn_blocking(check).await {
            Ok(Ok(found)) => {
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

fn check() -> Result<Option<Release>, NetError> {
    let client = Client::new(API, Trust::new(Pin::Public))?
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "hestia-controller");
    let value = match client.get(LATEST) {
        Ok(value) => value,
        Err(NetError::Status { code: NOT_FOUND, .. }) => return Ok(None),
        Err(error) => return Err(error),
    };
    let answer: Answer = serde_json::from_value(value).map_err(|error| NetError::Unreadable(error.to_string()))?;
    let version = answer.tag_name.trim_start_matches('v').to_owned();
    let usable = !answer.draft && !answer.prerelease && answer.html_url.starts_with(hestia_proto::REPOSITORY);
    Ok((usable && newer(&version, CURRENT)).then_some(Release { version, url: answer.html_url }))
}

/// `major.minor.patch` as numbers; anything after a `-` or `+` is ignored.
fn parts(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.trim_start_matches('v').split(['-', '+']).next()?;
    let mut numbers = core.split('.').map(str::parse::<u64>);
    Some((numbers.next()?.ok()?, numbers.next().unwrap_or(Ok(0)).ok()?, numbers.next().unwrap_or(Ok(0)).ok()?))
}

/// True when `candidate` is a later version than `current`. A stable release is later than a beta of the same
/// version (`0.3.0` after `0.3.0-beta.2`), so someone on a beta is told once it ships.
fn newer(candidate: &str, current: &str) -> bool {
    let beta = |version: &str| version.contains('-');
    match (parts(candidate), parts(current)) {
        (Some(later), Some(now)) => later > now || (later == now && beta(current) && !beta(candidate)),
        _ => false,
    }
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
        assert!(!newer("0.3.0-beta.3", "0.3.0-beta.2"));
        assert!(!newer("0.2.9", "0.3.0-beta.1"));
    }
}
