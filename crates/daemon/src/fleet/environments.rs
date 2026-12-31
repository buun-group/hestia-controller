//! Environments: what a sandbox gets for one repository, as cloud sessions have. A setup command run after the clone
//! (`pnpm install`, `cargo fetch`), kept in `fleet_environment`, and environment variables, whose values are sealed in
//! `secrets.json` as `fleet:env:<repo>` and only their names are listed. A repository's own `.hestia/setup.sh` runs
//! after the command, with no setup here at all. An environment also says whether its sandboxes get the graphics
//! tools: the image with Chromium and Blender, more shared memory, and the machine's graphics card.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use hestia_core::plain;
use hestia_proto::{EnvironmentRequest, FleetEnvironment, FleetSettings};
use rusqlite::params;

use crate::api::{ApiError, AppState, blocking};
use crate::audit;
use crate::error::DaemonError;
use crate::secrets::Secrets;
use crate::store::Store;

/// The secret holding a repository's variables, before its key.
const SECRET_PREFIX: &str = "fleet:env:";
/// The longest setup command, and the most variables.
const MAX_SETUP: usize = 4000;
const MAX_VARS: usize = 50;
/// Names a repository may not set: the ones the sandbox runs on.
const RESERVED: [&str; 5] = ["CLAUDE_CODE_OAUTH_TOKEN", "GH_TOKEN", "PATH", "HOME", "USER"];
const RESERVED_PREFIX: &str = "HESTIA_";

/// A repository address as environments are matched: no trailing `/` or `.git`, lower case.
#[must_use]
pub fn key(repo: &str) -> String {
    let repo = repo.trim().trim_end_matches('/');
    repo.strip_suffix(".git").unwrap_or(repo).to_ascii_lowercase()
}

/// Every environment, by repository.
///
/// # Errors
/// When the read fails.
pub fn list(store: &Store) -> Result<Vec<FleetEnvironment>, DaemonError> {
    let connection = store.lock();
    let mut query = connection.prepare("SELECT repo, setup, env_keys, graphics FROM fleet_environment ORDER BY repo")?;
    let rows = query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, bool>(3)?)))?;
    let mut out = Vec::new();
    for row in rows {
        let (repo, setup, keys, graphics) = row?;
        out.push(FleetEnvironment { repo, setup, env_keys: serde_json::from_str(&keys).unwrap_or_default(), graphics });
    }
    Ok(out)
}

/// The repositories agents may work in without asking, as [`key`] spells them: the owner's list, and each repository the
/// owner keeps an environment for.
///
/// # Errors
/// When the read fails.
pub fn allowed(store: &Store, settings: &FleetSettings) -> Result<BTreeSet<String>, DaemonError> {
    let kept = list(store)?.into_iter().map(|environment| key(&environment.repo));
    Ok(settings.repos.iter().flatten().map(|repo| key(repo)).chain(kept).collect())
}

/// What a sandbox gets for its repository.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// The setup command; empty for none.
    pub setup: String,
    /// The variables, values included.
    pub vars: Vec<(String, String)>,
    /// True when its sandboxes get the graphics tools.
    pub graphics: bool,
}

/// What a sandbox for `repo` gets: the setup command, the variables and whether it gets the graphics tools, when an
/// environment matches; nothing otherwise.
///
/// # Errors
/// When the read fails.
pub fn for_repo(store: &Store, secrets: &Secrets, repo: &str) -> Result<Kept, DaemonError> {
    let wanted = key(repo);
    let Some(found) = list(store)?.into_iter().find(|environment| key(&environment.repo) == wanted) else {
        return Ok(Kept::default());
    };
    let vars: BTreeMap<String, String> = secrets.get(&format!("{SECRET_PREFIX}{wanted}")).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    Ok(Kept { setup: found.setup, vars: vars.into_iter().collect(), graphics: found.graphics })
}

/// `PUT /v1/fleet/environments`.
pub async fn put(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<EnvironmentRequest>) -> Result<Json<Vec<FleetEnvironment>>, ApiError> {
    let bad = |reason: String| ApiError(StatusCode::BAD_REQUEST, reason);
    let repo = request.repo.trim().to_owned();
    if !repo.starts_with("https://") || repo.contains(char::is_whitespace) {
        return Err(bad("Name the repository by its https address, like https://github.com/me/app.".to_owned()));
    }
    let setup = request.setup.trim().to_owned();
    if setup.chars().count() > MAX_SETUP {
        return Err(bad(format!("Keep the setup command under {MAX_SETUP} characters; put a longer one in .hestia/setup.sh.")));
    }
    let vars = match &request.env {
        Some(text) => Some(parse(text).map_err(bad)?),
        None => None,
    };
    let (store, secrets, remove, graphics) = (state.store.clone(), state.secrets.clone(), request.remove, request.graphics);
    let message = format!("{} the environment for {}.", if remove { "Removed" } else { "Saved" }, plain(&repo));
    blocking(move || save(&store, &secrets, &Change { repo: &repo, setup: &setup, vars: vars.as_ref(), graphics, remove })).await?;
    audit::record(&state, &audit::actor(&headers), super::AUDITED, "change_environment", true, message).await;
    let store = state.store.clone();
    Ok(Json(blocking(move || list(&store)).await?))
}

/// One change to a repository's environment.
struct Change<'a> {
    repo: &'a str,
    setup: &'a str,
    /// None keeps the variables kept.
    vars: Option<&'a BTreeMap<String, String>>,
    /// None keeps the choice kept.
    graphics: Option<bool>,
    remove: bool,
}

fn save(store: &Store, secrets: &Secrets, change: &Change<'_>) -> Result<(), DaemonError> {
    let Change { repo, setup, vars, graphics, remove } = *change;
    let wanted = key(repo);
    let secret = format!("{SECRET_PREFIX}{wanted}");
    let existing: Vec<FleetEnvironment> = list(store)?.into_iter().filter(|environment| key(&environment.repo) == wanted).collect();
    for old in &existing {
        store.lock().execute("DELETE FROM fleet_environment WHERE repo = ?1", [&old.repo])?;
    }
    if remove {
        return secrets.remove(&secret);
    }
    let graphics = graphics.unwrap_or_else(|| existing.iter().any(|old| old.graphics));
    let keys: Vec<String> = if let Some(vars) = vars {
        if vars.is_empty() {
            secrets.remove(&secret)?;
        } else {
            let text = serde_json::to_string(vars).map_err(|error| DaemonError::Invalid(error.to_string()))?;
            secrets.put(&secret, &text)?;
        }
        vars.keys().cloned().collect()
    } else {
        let kept: BTreeMap<String, String> = secrets.get(&secret).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        kept.into_keys().collect()
    };
    let keys = serde_json::to_string(&keys).map_err(|error| DaemonError::Invalid(error.to_string()))?;
    store.lock().execute("INSERT INTO fleet_environment (repo, setup, env_keys, graphics) VALUES (?1, ?2, ?3, ?4)", params![repo, setup, keys, graphics])?;
    Ok(())
}

/// Reads `KEY=VALUE` pairs separated by spaces or lines.
fn parse(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut vars = BTreeMap::new();
    for pair in text.split_whitespace() {
        let Some((name, value)) = pair.split_once('=') else {
            return Err(format!("{pair:?} is not KEY=VALUE."));
        };
        let well_formed = name.chars().next().is_some_and(|first| first.is_ascii_uppercase() || first == '_')
            && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
        if !well_formed {
            return Err(format!("{name:?} is not a variable name: use capitals, digits and underscores."));
        }
        if RESERVED.contains(&name) || name.starts_with(RESERVED_PREFIX) {
            return Err(format!("{name} is set by Hestia itself; pick another name."));
        }
        vars.insert(name.to_owned(), value.to_owned());
    }
    if vars.len() > MAX_VARS {
        return Err(format!("Keep it to {MAX_VARS} variables."));
    }
    Ok(vars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repositories_match_however_they_are_written() {
        assert_eq!(key("https://github.com/Buun-Group/App.git/"), "https://github.com/buun-group/app");
        assert_eq!(key("https://github.com/buun-group/app"), key("https://github.com/buun-group/app.git"));
    }

    #[test]
    fn only_listed_repositories_need_no_asking() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let settings = FleetSettings { repos: Some(vec!["https://github.com/me/App.git".to_owned()]), ..FleetSettings::default() };
        store.lock().execute("INSERT INTO fleet_environment (repo, setup, env_keys) VALUES ('https://github.com/me/tools', '', '[]')", [])?;
        let allowed = allowed(&store, &settings)?;
        assert!(allowed.contains(&key("https://github.com/me/app/")));
        assert!(allowed.contains(&key("https://github.com/me/tools.git")), "one with an environment was listed by the owner too");
        assert!(!allowed.contains(&key("https://github.com/me/app-evil")) && !allowed.contains(&key("https://github.com/me")));
        assert!(super::allowed(&Store::in_memory()?, &FleetSettings::default())?.is_empty(), "nothing is listed until the owner lists it");
        Ok(())
    }

    #[test]
    fn graphics_is_kept_until_it_is_changed() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let (store, secrets) = (Store::in_memory()?, Secrets::open(folder.path(), crate::seal::Key::new()?)?);
        let repo = "https://github.com/me/models";
        let change = |graphics| Change { repo, setup: "pnpm install", vars: None, graphics, remove: false };
        save(&store, &secrets, &change(Some(true)))?;
        assert!(for_repo(&store, &secrets, "https://github.com/Me/models.git")?.graphics);
        // A window older than the choice sends none: what is kept stays.
        save(&store, &secrets, &change(None))?;
        assert_eq!(list(&store)?.first().map(|kept| kept.graphics), Some(true));
        save(&store, &secrets, &change(Some(false)))?;
        assert!(!for_repo(&store, &secrets, repo)?.graphics);
        assert!(!for_repo(&store, &secrets, "https://github.com/me/other")?.graphics, "no environment, no graphics");
        Ok(())
    }

    #[test]
    fn variables_are_read_and_checked() {
        let vars = parse("DATABASE_URL=postgres://x\nRUST_LOG=debug").unwrap_or_default();
        assert_eq!(vars.get("RUST_LOG").map(String::as_str), Some("debug"));
        assert!(parse("lower=1").is_err());
        assert!(parse("GH_TOKEN=x").is_err());
        assert!(parse("HESTIA_MODE=run").is_err());
        assert!(parse("NOEQUALS").is_err());
    }
}
