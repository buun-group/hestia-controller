//! Who the hub lets in. A channel's first message names a mode: a paired app, an app pairing with the pairing code, a
//! linked machine, or a machine linking with the link code. Each mode checks its key against its own table only, so an
//! app key never opens a link and a machine key never reaches the API.

use hestia_proto::gateway::{MODE_LINKED, MODE_LINKING, MODE_PAIRED, MODE_PAIRING};

use super::enroll::{GATEWAY, shown};
use super::pairing::{add_device, audit_as, paired};
use super::{Gateway, links};
use crate::api::{AppState, blocking};

/// What a channel's first message asked for.
pub(super) enum Mode {
    /// A paired app.
    Paired,
    /// An app pairing with the pairing code.
    Pairing,
    /// A linked machine.
    Linked,
    /// A machine linking with the link code, for this reporter connection.
    Linking(String),
}

impl Mode {
    /// The mode `byte` names, with the code its handshake is keyed by; none for a byte that names no mode, or a code
    /// that is not in force.
    pub(super) fn of(byte: u8, gateway: &Gateway) -> Option<(Self, Option<String>)> {
        match byte {
            MODE_PAIRED => Some((Self::Paired, None)),
            MODE_PAIRING => Some((Self::Pairing, Some(gateway.code()?))),
            MODE_LINKED => Some((Self::Linked, None)),
            MODE_LINKING => {
                let (code, connection) = gateway.link_code()?;
                Some((Self::Linking(connection), Some(code)))
            }
            _ => None,
        }
    }

    /// Counts a failed handshake against the code it used, so a guessed code is spent after a few tries.
    pub(super) fn failed(&self, gateway: &Gateway) {
        match self {
            Self::Pairing => gateway.code_failed(),
            Self::Linking(_) => gateway.link_code_failed(),
            Self::Paired | Self::Linked => {}
        }
    }
}

/// Decides whether the key that finished a handshake in `mode` is let in. Answers the reporter connection when it is
/// a linked machine, none when it is an app; refuses (the outer none) a key its mode does not allow.
pub(super) async fn admit(state: &AppState, mode: &Mode, key: &str, said: &[u8]) -> Option<Option<String>> {
    let (store, row) = (state.store.clone(), key.to_owned());
    match mode {
        Mode::Pairing => {
            let name = shown(&String::from_utf8_lossy(said), hestia_proto::gateway::DEVICE_NAME_MAX);
            let named = name.clone();
            blocking(move || add_device(&store, &row, &named)).await.ok()?;
            state.gateway.code_used();
            tracing::info!(key = %&key[..16], "an app paired through the gateway");
            audit_as(state, GATEWAY.to_owned(), true, format!("Paired {name} through the gateway, key {}.", &key[..16])).await;
            Some(None)
        }
        Mode::Paired => {
            if blocking(move || paired(&store, &row)).await.unwrap_or(false) {
                Some(None)
            } else {
                tracing::warn!(key = %&key[..16], "an unpaired app was refused");
                None
            }
        }
        Mode::Linking(connection) => {
            let linking = connection.clone();
            blocking(move || links::put(&store, &row, &linking)).await.ok()?;
            state.gateway.link_code_used();
            tracing::info!(%connection, key = %&key[..16], "a machine linked through the gateway");
            links::audit(state, GATEWAY.to_owned(), connection, true, format!("Linked {connection} through the gateway, key {}.", &key[..16])).await;
            Some(Some(connection.clone()))
        }
        Mode::Linked => {
            if let Ok(Some(connection)) = blocking(move || links::linked(&store, &row)).await {
                Some(Some(connection))
            } else {
                tracing::warn!(key = %&key[..16], "an unlinked machine was refused");
                None
            }
        }
    }
}
