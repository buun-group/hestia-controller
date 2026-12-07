//! A machine connection's own login, offered as a terminal: a Linux or Windows machine added over SSH already holds
//! a user, a key or password and a pinned host key, so its page opens a terminal without a second login. These logins
//! are not kept apart: they are read from the connection each time, carry the id `connection:<id>`, and go when the
//! connection goes. Opening and closing one is audited like any terminal.

use hestia_core::ResourceId;
use hestia_proto::{ConnectionInfo, LoginKind, ShellInfo};
use hestia_ssh::{Login, Target};

use crate::api::{ApiError, AppState, blocking};
use crate::saved;

/// What a connection's login id starts with.
pub const PREFIX: &str = hestia_proto::LINKED_SHELL;

/// True when `adapter` reaches its machine over SSH with a login of its own.
fn logs_in(info: &ConnectionInfo) -> bool {
    [hestia_provider_host::ADAPTER, hestia_provider_host::WINDOWS_ADAPTER].contains(&info.adapter.as_str())
        && info.url.as_deref().is_some_and(|url| !hestia_provider_host::is_local(url))
}

/// The login and its target for a connection, when it logs in over SSH and its key is kept.
fn login(state: &AppState, info: &ConnectionInfo) -> Option<(ShellInfo, Target)> {
    if !logs_in(info) {
        return None;
    }
    let secret = state.secrets.get(&info.id)?;
    let target = hestia_provider_host::ssh_target(info.url.as_deref()?, info.account.as_deref(), &secret, info.fingerprint.as_deref()).ok()?;
    let shell = ShellInfo {
        id: format!("{PREFIX}{}", info.id),
        label: info.label.clone(),
        host: target.host.clone(),
        port: target.port,
        user: target.user.clone(),
        login: if matches!(target.login, Login::Password(_)) { LoginKind::Password } else { LoginKind::Key },
        fingerprint: target.fingerprint.clone().unwrap_or_default(),
        resource: Some(ResourceId::new(&info.id, hestia_provider_host::HOST)),
        public_key: None,
        created_at: info.created_at,
        icon: info.icon.clone(),
        through: None,
    };
    Some((shell, target))
}

/// Every machine connection's login.
///
/// # Errors
/// When the saved connections cannot be read.
pub async fn list(state: &AppState) -> Result<Vec<ShellInfo>, ApiError> {
    let store = state.store.clone();
    let saved = blocking(move || saved::list(&store)).await?;
    Ok(saved.iter().filter_map(|info| login(state, info).map(|(shell, _)| shell)).collect())
}

/// The login and target `id` (`connection:<id>`) names; none for any other id, or a connection without a login.
///
/// # Errors
/// When the saved connections cannot be read.
pub async fn find(state: &AppState, id: &str) -> Result<Option<(ShellInfo, Target)>, ApiError> {
    let Some(connection) = id.strip_prefix(PREFIX).map(str::to_owned) else { return Ok(None) };
    let store = state.store.clone();
    let info = blocking(move || saved::get(&store, &connection)).await?;
    Ok(info.and_then(|info| login(state, &info)))
}
