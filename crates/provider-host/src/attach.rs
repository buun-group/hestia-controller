//! Attaching to the interactive session in a sandbox: tmux session `claude`, which `deploy/agent/hestia-agent.sh`
//! starts in session mode. On a machine over SSH, a terminal runs `docker exec -it` there, so SSH carries keys and
//! sizes. On this machine there is no terminal to borrow, so Docker's own API on its socket makes one inside the
//! container (`attach/local.rs`, Linux and macOS).

use async_trait::async_trait;
use hestia_core::{ProviderError, Result, TermOutput, TermReader, TermWriter};
use hestia_ssh::{Output, Size, SshError};
use tokio::sync::Mutex;

use crate::{HostProvider, Source, docker::safe_name};

#[cfg(unix)]
mod local;

/// The tmux session the sandbox runs Claude in.
const SESSION: &str = "claude";
/// The terminal type the session is told it runs in.
const TERM: &str = "xterm-256color";
/// The user the session runs as in the sandbox; its entrypoint runs as root, which has no session.
const USER: &str = "agent";
/// The keys the container was started with, blanked for what is run in it afterwards, so attaching hands neither over.
const BLANKED: [&str; 2] = ["CLAUDE_CODE_OAUTH_TOKEN=", "GH_TOKEN="];

impl HostProvider {
    /// Opens a terminal on sandbox `name`'s session.
    pub(crate) async fn open_session(&self, name: &str, cols: u16, rows: u16) -> Result<(Box<dyn TermReader>, Box<dyn TermWriter>)> {
        if !safe_name(name) {
            return Err(self.problem(format!("{name:?} is not a Hestia sandbox")));
        }
        match &self.source {
            Source::Pushed => Err(self.problem("a machine that only sends its readings opens no sessions".to_owned())),
            Source::Ssh(target) => {
                let wsl = if self.windows { format!("{} ", crate::probe::WSL) } else { String::new() };
                let command = format!("{wsl}docker exec -it -u {USER} -e TERM={TERM} -e {} -e {} {name} tmux attach -t {SESSION}", BLANKED[0], BLANKED[1]);
                let shell = hestia_ssh::open_command(target, Size { cols, rows }, &command).await.map_err(|error| self.failed(&error))?;
                let (reader, writer) = shell.split();
                Ok((Box::new(SshReader(reader)), Box::new(SshWriter(Mutex::new(Some(writer))))))
            }
            #[cfg(unix)]
            Source::Local => local::open(name, cols, rows).await.map_err(|reason| self.problem(reason)),
            #[cfg(not(unix))]
            Source::Local => {
                Err(self
                    .problem("Sessions on this Windows machine are not supported yet: lend a Linux machine over SSH and start the session there.".to_owned()))
            }
        }
    }

    fn problem(&self, reason: String) -> ProviderError {
        ProviderError::Protocol { provider: self.info.id.clone(), reason }
    }
}

struct SshReader(hestia_ssh::Reader);

#[async_trait]
impl TermReader for SshReader {
    async fn next(&mut self) -> TermOutput {
        match self.0.next().await {
            Output::Data(bytes) => TermOutput::Data(bytes),
            Output::Closed(status) => TermOutput::Closed(match status {
                Some(0) => "you left the session; it keeps running".to_owned(),
                Some(code) => format!("the session ended with {code}"),
                None => "the machine hung up".to_owned(),
            }),
        }
    }
}

struct SshWriter(Mutex<Option<hestia_ssh::Writer>>);

fn ssh_failed(error: &SshError) -> ProviderError {
    ProviderError::Protocol { provider: String::new(), reason: error.to_string() }
}

#[async_trait]
impl TermWriter for SshWriter {
    async fn send(&self, bytes: &[u8]) -> Result<()> {
        match self.0.lock().await.as_ref() {
            Some(writer) => writer.send(bytes).await.map_err(|error| ssh_failed(&error)),
            None => Ok(()),
        }
    }

    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        match self.0.lock().await.as_ref() {
            Some(writer) => writer.resize(Size { cols, rows }).await.map_err(|error| ssh_failed(&error)),
            None => Ok(()),
        }
    }

    async fn close(self: Box<Self>) {
        if let Some(writer) = self.0.lock().await.take() {
            writer.close().await;
        }
    }
}
