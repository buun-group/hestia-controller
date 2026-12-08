//! `GET /v1/shells/{id}/terminal`: the owner's one-click terminal. The daemon logs in to the machine with the kept
//! secret first, so a failed login answers as an ordinary error; then it upgrades the request and carries frames both
//! ways: keys and sizes in, what the shell prints out. Opening and closing each write an audit row.

use std::time::Instant;

use async_trait::async_trait;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hestia_core::{ActionId, ResourceId};
use hestia_core::{TermOutput, TermReader, TermWriter};
use hestia_proto::{ACTOR, ShellInfo, frame};
use hestia_ssh::{Output, Size, Target};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::api::{ApiError, AppState, blocking};
use crate::store::NewAudit;
use crate::{hosts, poller, shells};

/// The provider part of the resource a terminal is audited under when its login names none.
const SSH_PROVIDER: &str = "ssh";
/// The action an audit row names.
const TERMINAL_ACTION: &str = "terminal";
/// The actor when the client names none.
const UNKNOWN_ACTOR: &str = "unknown";
/// The largest terminal accepted, either way.
const MAX_CELLS: u16 = 1000;
/// Bytes read from the client per frame header.
const HEADER: usize = frame::HEADER;

/// The terminal's size when it opens.
#[derive(Deserialize)]
pub struct SizeQuery {
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
    /// On a Windows machine, the WSL distribution to open in place of PowerShell.
    #[serde(default)]
    pub wsl: Option<String>,
}

/// What a terminal into a WSL distribution runs: the distribution's own shell, started in its home folder.
fn wsl_command(distro: &str) -> String {
    format!("wsl.exe -d {distro} --cd ~")
}

pub(crate) fn clamp(cols: u16, rows: u16) -> Size {
    Size { cols: cols.clamp(1, MAX_CELLS), rows: rows.clamp(1, MAX_CELLS) }
}

/// Login `id` and how to reach its machine: a machine connection's own login first, then a saved one.
///
/// # Errors
/// When there is no such login, or its secret is gone.
pub(crate) async fn login(state: &AppState, id: &str) -> Result<(ShellInfo, Target), ApiError> {
    if let Some(found) = crate::linked::find(state, id).await? {
        return Ok(found);
    }
    let (store, row_id) = (state.store.clone(), id.to_owned());
    let info = blocking(move || hosts::get(&store, &row_id)).await?.ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("there is no SSH login {id}.")))?;
    let secret = state
        .secrets
        .get(&hosts::secret_id(id))
        .ok_or_else(|| ApiError(StatusCode::CONFLICT, format!("{id} has no secret kept. Remove the login and add it again.")))?;
    let target = shells::reach(&state.gateway, &info, secret);
    Ok((info, target))
}

/// Opens a terminal on login `id`.
pub async fn open(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(size): Query<SizeQuery>,
    headers: HeaderMap,
    mut request: Request,
) -> Result<Response, ApiError> {
    let upgrade = headers.get(header::UPGRADE).and_then(|value| value.to_str().ok()).unwrap_or_default();
    if !upgrade.eq_ignore_ascii_case(frame::PROTOCOL) {
        return Err(ApiError(StatusCode::UPGRADE_REQUIRED, format!("open a terminal with Upgrade: {}.", frame::PROTOCOL)));
    }
    crate::quick::admit(&state, &headers, &format!("login {id}")).await?;
    let (info, target) = login(&state, &id).await?;
    let size_cells = clamp(size.cols, size.rows);
    let shell = match size.wsl.as_deref() {
        Some(distro) if !hestia_proto::valid_distro(distro) => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                format!("{distro:?} is not a WSL distribution name: letters, digits, dots, dashes and underscores only."),
            ));
        }
        Some(distro) => hestia_ssh::open_command(&target, size_cells, &wsl_command(distro)).await,
        None => hestia_ssh::open(&target, size_cells).await,
    }
    .map_err(|error| shells::refused(&error))?;
    let inside = size.wsl.as_deref().map(|distro| format!(", in WSL {distro}")).unwrap_or_default();
    let actor = headers.get(ACTOR).and_then(|value| value.to_str().ok()).filter(|value| !value.is_empty()).unwrap_or(UNKNOWN_ACTOR).to_owned();
    audit(&state, &info, &actor, format!("Opened a terminal as {}@{}{inside}.", info.user, info.host)).await;
    let upgraded = hyper::upgrade::on(&mut request);
    tokio::spawn(async move {
        let started = Instant::now();
        let ended = match upgraded.await {
            Ok(upgraded) => {
                let (reader, writer) = shell.split();
                carry(Box::new(SshReader(reader)), Box::new(SshWriter(writer)), TokioIo::new(upgraded)).await
            }
            Err(error) => format!("the client left before the terminal opened ({error})"),
        };
        let minutes = started.elapsed().as_secs() / 60;
        audit(&state, &info, &actor, format!("Closed the terminal after {minutes} min: {ended}.")).await;
    });
    let mut response = StatusCode::SWITCHING_PROTOCOLS.into_response();
    response.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
    response.headers_mut().insert(header::UPGRADE, HeaderValue::from_static(frame::PROTOCOL));
    Ok(response)
}

/// Carries frames until either side ends; answers why it ended.
pub async fn carry(mut reader: Box<dyn TermReader>, writer: Box<dyn TermWriter>, io: impl AsyncRead + AsyncWrite + Send + 'static) -> String {
    let (mut from_client, mut to_client) = tokio::io::split(io);
    let keys = async move {
        let ended = keys(&mut from_client, writer.as_ref()).await;
        (writer, ended)
    };
    let output = async move {
        loop {
            match reader.next().await {
                TermOutput::Data(bytes) => {
                    if to_client.write_all(&frame::encode(frame::DATA, &bytes)).await.is_err() {
                        return "the window closed".to_owned();
                    }
                }
                TermOutput::Closed(why) => {
                    let _ = to_client.write_all(&frame::encode(frame::CLOSED, why.as_bytes())).await;
                    let _ = to_client.shutdown().await;
                    return why;
                }
            }
        }
    };
    tokio::select! {
        (writer, ended) = keys => {
            writer.close().await;
            ended
        }
        ended = output => ended,
    }
}

/// Reads the client's frames and hands them to the shell, until the client goes or sends something unreadable.
async fn keys(from_client: &mut (impl AsyncRead + Unpin), writer: &dyn TermWriter) -> String {
    let mut head = [0u8; HEADER];
    loop {
        if from_client.read_exact(&mut head).await.is_err() {
            return "the window closed".to_owned();
        }
        let Some((kind, length)) = frame::header(head) else {
            return "the window sent a frame too large".to_owned();
        };
        let mut payload = vec![0; length];
        if from_client.read_exact(&mut payload).await.is_err() {
            return "the window closed".to_owned();
        }
        let sent = match kind {
            frame::DATA => writer.send(&payload).await,
            frame::RESIZE => match frame::size(&payload) {
                Some((cols, rows)) => {
                    let size = clamp(cols, rows);
                    writer.resize(size.cols, size.rows).await
                }
                None => Ok(()),
            },
            _ => Ok(()),
        };
        if let Err(error) = sent {
            return error.to_string();
        }
    }
}

/// An SSH login's shell, as a terminal [`carry`] reads.
struct SshReader(hestia_ssh::Reader);

#[async_trait]
impl TermReader for SshReader {
    async fn next(&mut self) -> TermOutput {
        match self.0.next().await {
            Output::Data(bytes) => TermOutput::Data(bytes),
            Output::Closed(status) => {
                TermOutput::Closed(status.map_or_else(|| "the machine hung up".to_owned(), |code| format!("the shell exited with {code}")))
            }
        }
    }
}

/// An SSH login's shell, as a terminal [`carry`] writes to.
struct SshWriter(hestia_ssh::Writer);

#[async_trait]
impl TermWriter for SshWriter {
    async fn send(&self, bytes: &[u8]) -> hestia_core::Result<()> {
        self.0.send(bytes).await.map_err(|error| hestia_core::ProviderError::Protocol { provider: SSH_PROVIDER.to_owned(), reason: error.to_string() })
    }

    async fn resize(&self, cols: u16, rows: u16) -> hestia_core::Result<()> {
        self.0
            .resize(Size { cols, rows })
            .await
            .map_err(|error| hestia_core::ProviderError::Protocol { provider: SSH_PROVIDER.to_owned(), reason: error.to_string() })
    }

    async fn close(self: Box<Self>) {
        self.0.close().await;
    }
}

/// Writes one audit row for the terminal; a failed write is logged, never fatal.
async fn audit(state: &AppState, info: &ShellInfo, actor: &str, message: String) {
    let resource = info.resource.clone().unwrap_or_else(|| ResourceId::new(SSH_PROVIDER, &info.id));
    let (store, actor) = (state.store.clone(), actor.to_owned());
    let written = blocking(move || {
        let action = ActionId(TERMINAL_ACTION.to_owned());
        store.record_audit(&NewAudit { at: poller::now_ms(), actor: &actor, resource: &resource, action: &action, ok: true, message: &message })
    })
    .await;
    if written.is_err() {
        tracing::warn!(id = %info.id, "terminal audit row not written");
    }
}
