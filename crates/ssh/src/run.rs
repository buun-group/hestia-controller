//! One command, no terminal: log in, run it, read what it prints, hang up. For an adapter that reads a machine's state,
//! such as the host adapter's readings, or starts something on it, such as a sandbox. [`run_with`] also feeds the
//! command its standard input, which is how a secret reaches a machine without ever sitting on a command line.

use std::time::Duration;

use russh::ChannelMsg;

use crate::{SshError, Target, login};

/// How long a command may run before it is cut off, unless the caller says otherwise.
const RUN_TIMEOUT: Duration = Duration::from_secs(20);

/// What a command printed, and the host key the machine showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    /// Standard output, cut at the limit asked for, read as UTF-8 with bad bytes replaced.
    pub output: String,
    /// The host key, as `SHA256:...`.
    pub fingerprint: String,
}

/// What a command fed by [`run_with`] did: its output, what it printed as errors, and how it exited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// Standard output and the host key, as [`run`] answers them.
    pub ran: Ran,
    /// Standard error, cut at the same limit.
    pub errors: String,
    /// The exit code, or none when the machine sent none.
    pub status: Option<u32>,
}

/// Logs in to `target`, runs `command`, and answers at most `limit` bytes of what it printed.
///
/// # Errors
/// As [`crate::probe`], or when the machine will not run the command or it runs too long.
pub async fn run(target: &Target, command: &str, limit: usize) -> Result<Ran, SshError> {
    run_with(target, command, None, limit, RUN_TIMEOUT).await.map(|finished| finished.ran)
}

/// Logs in to `target`, runs `command` with `input` on its standard input (then closed), and waits up to `timeout`.
///
/// # Errors
/// As [`crate::probe`], or when the machine will not run the command or it runs longer than `timeout`.
pub async fn run_with(target: &Target, command: &str, input: Option<&[u8]>, limit: usize, timeout: Duration) -> Result<Finished, SshError> {
    let connected = login(target).await?;
    let session = |error: russh::Error| SshError::Session(error.to_string());
    let read = async {
        let mut channel = connected.handle.channel_open_session().await.map_err(session)?;
        channel.exec(true, command).await.map_err(session)?;
        if let Some(input) = input {
            channel.data(input).await.map_err(session)?;
        }
        channel.eof().await.map_err(session)?;
        let (mut output, mut errors, mut status) = (Vec::new(), Vec::new(), None);
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } => keep(&mut output, &data, limit),
                ChannelMsg::ExtendedData { data, .. } => keep(&mut errors, &data, limit),
                ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        Ok::<_, SshError>((output, errors, status))
    };
    let (output, errors, status) = tokio::time::timeout(timeout, read).await.map_err(|_| SshError::Session("the command ran too long".to_owned()))??;
    let _ = connected.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    Ok(Finished {
        ran: Ran { output: String::from_utf8_lossy(&output).into_owned(), fingerprint: connected.fingerprint },
        errors: String::from_utf8_lossy(&errors).into_owned(),
        status,
    })
}

/// Adds `data` to `into` up to `limit` bytes.
fn keep(into: &mut Vec<u8>, data: &[u8], limit: usize) {
    let room = limit.saturating_sub(into.len());
    into.extend_from_slice(&data[..data.len().min(room)]);
}
