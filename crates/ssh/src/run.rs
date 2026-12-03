//! One command, no terminal: log in, run it, read what it prints to standard output, hang up. For an adapter that
//! reads a machine's state, such as the host adapter's readings.

use std::time::Duration;

use russh::ChannelMsg;

use crate::{SshError, Target, login};

/// How long a command may run before it is cut off.
const RUN_TIMEOUT: Duration = Duration::from_secs(20);

/// What a command printed, and the host key the machine showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    /// Standard output, cut at the limit asked for, read as UTF-8 with bad bytes replaced.
    pub output: String,
    /// The host key, as `SHA256:...`.
    pub fingerprint: String,
}

/// Logs in to `target`, runs `command`, and answers at most `limit` bytes of what it printed.
///
/// # Errors
/// As [`crate::probe`], or when the machine will not run the command or it runs too long.
pub async fn run(target: &Target, command: &str, limit: usize) -> Result<Ran, SshError> {
    let connected = login(target).await?;
    let read = async {
        let mut channel = connected.handle.channel_open_session().await.map_err(|error| SshError::Session(error.to_string()))?;
        channel.exec(true, command).await.map_err(|error| SshError::Session(error.to_string()))?;
        let mut output = Vec::new();
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } if output.len() < limit => {
                    let room = limit - output.len();
                    output.extend_from_slice(&data[..data.len().min(room)]);
                }
                ChannelMsg::Close | ChannelMsg::Eof => break,
                _ => {}
            }
        }
        Ok::<_, SshError>(output)
    };
    let output = tokio::time::timeout(RUN_TIMEOUT, read).await.map_err(|_| SshError::Session("the command ran too long".to_owned()))??;
    let _ = connected.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    Ok(Ran { output: String::from_utf8_lossy(&output).into_owned(), fingerprint: connected.fingerprint })
}
