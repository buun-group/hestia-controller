//! A shell on a pseudo-terminal, split in two so one task reads what the machine prints while another sends keys.

use russh::client::{self, Msg};
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf};

use crate::{Checker, SshError};

/// The terminal type the shell is told it runs in. alacritty and xterm agree on every sequence Hestia draws.
const TERM: &str = "xterm-256color";

/// A terminal's size in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
}

/// What the machine sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Bytes for the terminal: text and escape sequences, standard output and standard error alike.
    Data(Vec<u8>),
    /// The shell ended, with its exit status when the machine said.
    Closed(Option<u32>),
}

/// An open shell.
pub struct Shell {
    handle: client::Handle<Checker>,
    reader: ChannelReadHalf,
    writer: ChannelWriteHalf<Msg>,
}

/// The half that reads.
pub struct Reader {
    reader: ChannelReadHalf,
    status: Option<u32>,
}

/// The half that writes. Holds the session, so dropping it hangs up.
pub struct Writer {
    handle: client::Handle<Checker>,
    writer: ChannelWriteHalf<Msg>,
}

fn failed(error: &russh::Error) -> SshError {
    SshError::Session(error.to_string())
}

impl Shell {
    /// Opens a session channel on `handle`, asks for a terminal of `size`, and starts the login shell.
    pub(crate) async fn start(handle: client::Handle<Checker>, size: Size, command: Option<&str>) -> Result<Self, SshError> {
        let channel = handle.channel_open_session().await.map_err(|error| failed(&error))?;
        channel.request_pty(false, TERM, u32::from(size.cols), u32::from(size.rows), 0, 0, &[]).await.map_err(|error| failed(&error))?;
        match command {
            Some(command) => channel.exec(false, command).await.map_err(|error| failed(&error))?,
            None => channel.request_shell(false).await.map_err(|error| failed(&error))?,
        }
        let (reader, writer) = channel.split();
        Ok(Self { handle, reader, writer })
    }

    /// The reading and writing halves.
    #[must_use]
    pub fn split(self) -> (Reader, Writer) {
        (Reader { reader: self.reader, status: None }, Writer { handle: self.handle, writer: self.writer })
    }
}

impl Reader {
    /// The next thing the machine sends; [`Output::Closed`] once the shell has ended, and from then on.
    pub async fn next(&mut self) -> Output {
        loop {
            match self.reader.wait().await {
                Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => return Output::Data(data.to_vec()),
                Some(ChannelMsg::ExitStatus { exit_status }) => self.status = Some(exit_status),
                Some(ChannelMsg::Close) | None => return Output::Closed(self.status),
                Some(_) => {}
            }
        }
    }
}

impl Writer {
    /// Sends keys, or pasted text, to the shell.
    ///
    /// # Errors
    /// When the session has ended.
    pub async fn send(&self, bytes: &[u8]) -> Result<(), SshError> {
        self.writer.data_bytes(bytes.to_vec()).await.map_err(|error| failed(&error))
    }

    /// Tells the shell its terminal is now `size`.
    ///
    /// # Errors
    /// When the session has ended.
    pub async fn resize(&self, size: Size) -> Result<(), SshError> {
        self.writer.window_change(u32::from(size.cols), u32::from(size.rows), 0, 0).await.map_err(|error| failed(&error))
    }

    /// Ends the shell and hangs up.
    pub async fn close(self) {
        let _ = self.writer.eof().await;
        let _ = self.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    }
}
