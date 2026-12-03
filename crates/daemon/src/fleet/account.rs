//! The `github_account` table: the GitHub account the git token came from, when the owner signed in rather than
//! pasted one. Never the token: that is in `secrets.json`. Calls block; callers run them on the blocking pool.

use hestia_proto::GithubAccount;
use rusqlite::{OptionalExtension, params};

use crate::error::DaemonError;
use crate::store::Store;

/// The signed-in account, if any.
///
/// # Errors
/// When the read fails.
pub fn account(store: &Store) -> Result<Option<GithubAccount>, DaemonError> {
    let row: Option<(String, String, i64)> = store
        .lock()
        .query_row("SELECT login, orgs, linked_at FROM github_account WHERE id = 1", [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .optional()?;
    Ok(row.map(|(login, orgs, linked_at)| GithubAccount { login, orgs: serde_json::from_str(&orgs).unwrap_or_default(), linked_at }))
}

/// Keeps the signed-in account.
///
/// # Errors
/// When the write fails.
pub fn save_account(store: &Store, account: &GithubAccount) -> Result<(), DaemonError> {
    let orgs = serde_json::to_string(&account.orgs).map_err(|error| DaemonError::Invalid(error.to_string()))?;
    store.lock().execute(
        "INSERT INTO github_account (id, login, orgs, linked_at) VALUES (1, ?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET login = ?1, orgs = ?2, linked_at = ?3",
        params![account.login, orgs, account.linked_at],
    )?;
    Ok(())
}

/// Forgets the signed-in account, as when a token is pasted in its place.
///
/// # Errors
/// When the write fails.
pub fn forget_account(store: &Store) -> Result<(), DaemonError> {
    store.lock().execute("DELETE FROM github_account", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_is_kept_and_forgotten() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        assert_eq!(account(&store)?, None);
        let me = GithubAccount { login: "octocat".to_owned(), orgs: vec!["buun-group".to_owned(), "acme".to_owned()], linked_at: 7 };
        save_account(&store, &me)?;
        assert_eq!(account(&store)?, Some(me));
        forget_account(&store)?;
        assert_eq!(account(&store)?, None);
        Ok(())
    }
}
