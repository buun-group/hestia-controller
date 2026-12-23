//! The terminal's stream: one HTTP request upgraded to a two-way stream of frames (`hestia_proto::frame`). Plain
//! sockets, since `ureq` does not hand over an upgraded connection; the daemon listens on loopback only until TLS
//! lands, so a remote daemon is reached through an SSH tunnel, as the rest of the API is.

use std::io::{Chain, Cursor, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::time::Duration;

use hestia_proto::{ACTOR, ErrorBody, TERMINAL_CODE, frame, routes, valid_distro};

use super::{ACTOR_NAME, ApiClient, ClientError, DEVICE_TIMEOUT, TIMEOUT};

/// The most bytes of an answer's head read before giving up on it.
const MAX_HEAD: usize = 16 * 1024;
/// The scheme the stream can use.
const PLAIN: &str = "http://";
/// The end of an HTTP head.
const HEAD_END: &[u8] = b"\r\n\r\n";

/// What the daemon sent down the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// Bytes the shell printed, for the terminal.
    Data(Vec<u8>),
    /// The terminal closed, and why, in words.
    Closed(String),
}

/// The half that reads. Blocks, so it runs on a background thread.
pub struct TerminalReader {
    stream: Chain<Cursor<Vec<u8>>, TcpStream>,
}

/// The half that writes.
pub struct TerminalWriter {
    stream: TcpStream,
}

impl TerminalReader {
    /// The next frame worth showing; [`Incoming::Closed`] when the stream ends, and from then on.
    pub fn next(&mut self) -> Incoming {
        loop {
            let mut head = [0u8; frame::HEADER];
            if self.stream.read_exact(&mut head).is_err() {
                return Incoming::Closed(crate::copy::TERMINAL_LOST.to_owned());
            }
            let Some((kind, length)) = frame::header(head) else {
                return Incoming::Closed(crate::copy::TERMINAL_LOST.to_owned());
            };
            let mut payload = vec![0; length];
            if self.stream.read_exact(&mut payload).is_err() {
                return Incoming::Closed(crate::copy::TERMINAL_LOST.to_owned());
            }
            match kind {
                frame::DATA => return Incoming::Data(payload),
                frame::CLOSED => return Incoming::Closed(String::from_utf8_lossy(&payload).into_owned()),
                _ => {}
            }
        }
    }
}

impl TerminalWriter {
    /// Sends keys or pasted text.
    ///
    /// # Errors
    /// When the stream has closed.
    pub fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.stream.write_all(&frame::encode(frame::DATA, bytes))
    }

    /// Tells the shell its terminal is now `cols` by `rows`.
    ///
    /// # Errors
    /// When the stream has closed.
    pub fn resize(&mut self, cols: u16, rows: u16) -> std::io::Result<()> {
        self.stream.write_all(&frame::resize(cols, rows))
    }

    /// Hangs up; the reader then sees the stream end.
    pub fn close(&self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl ApiClient {
    /// Opens a terminal on saved login `id`, `cols` by `rows`. The daemon logs in first, so a failed login comes back
    /// here as an error.
    ///
    /// # Errors
    /// When the daemon cannot be reached, is not on plain HTTP, or the machine refuses.
    pub fn open_terminal(
        &self,
        id: &str,
        cols: u16,
        rows: u16,
        code: Option<&str>,
        wsl: Option<&str>,
    ) -> Result<(TerminalReader, TerminalWriter), ClientError> {
        // Only a name the daemon would take goes on the request line, so nothing in it can split the request.
        let path = match wsl.filter(|distro| valid_distro(distro)) {
            Some(distro) => format!("{}?wsl={distro}&", routes::TERMINAL.replace("{id}", id)),
            None => format!("{}?", routes::TERMINAL.replace("{id}", id)),
        };
        self.open_stream(&path, cols, rows, code)
    }

    /// Attaches to running session `id`, `cols` by `rows`.
    ///
    /// # Errors
    /// When the daemon cannot be reached, is not on plain HTTP, or the session is not running.
    pub fn open_run_terminal(&self, id: i64, cols: u16, rows: u16, code: Option<&str>) -> Result<(TerminalReader, TerminalWriter), ClientError> {
        self.open_stream(&format!("{}?", routes::FLEET_TERMINAL.replace("{id}", &id.to_string())), cols, rows, code)
    }

    /// Opens a stream on `path`, which ends in `?` or `&` for the size to follow; `code` is the reveal code, sent while
    /// terminals are locked.
    fn open_stream(&self, path: &str, cols: u16, rows: u16, code: Option<&str>) -> Result<(TerminalReader, TerminalWriter), ClientError> {
        let authority = self.base.strip_prefix(PLAIN).ok_or_else(|| ClientError::Refused(crate::copy::TERMINAL_NEEDS_HTTP.to_owned()))?;
        let address = authority.to_socket_addrs().ok().and_then(|mut found| found.next()).ok_or_else(|| self.unreachable())?;
        if let Some(own) = &self.own {
            own.check()?;
        }
        let mut stream = TcpStream::connect_timeout(&address, TIMEOUT).map_err(|_| self.unreachable())?;
        let _ = stream.set_nodelay(true);
        stream.set_read_timeout(Some(DEVICE_TIMEOUT)).map_err(|_| self.unreachable())?;
        // A code with a line break would split the request, so it is dropped.
        let code = code.filter(|code| !code.contains(['\r', '\n'])).map(|code| format!("{TERMINAL_CODE}: {code}\r\n")).unwrap_or_default();
        let request = format!(
            "GET {path}cols={cols}&rows={rows} HTTP/1.1\r\nHost: {authority}\r\nAuthorization: {}\r\n{ACTOR}: {ACTOR_NAME}\r\n{code}Connection: upgrade\r\nUpgrade: {}\r\n\r\n",
            self.bearer(),
            frame::PROTOCOL
        );
        stream.write_all(request.as_bytes()).map_err(|_| self.unreachable())?;
        let (head, rest) = read_head(&mut stream).ok_or_else(|| self.unreachable())?;
        let status = head.split(' ').nth(1).and_then(|code| code.parse::<u16>().ok()).unwrap_or_default();
        match status {
            101 => {
                stream.set_read_timeout(None::<Duration>).map_err(|_| self.unreachable())?;
                let writer = stream.try_clone().map_err(|_| self.unreachable())?;
                Ok((TerminalReader { stream: Cursor::new(rest).chain(stream) }, TerminalWriter { stream: writer }))
            }
            401 => Err(ClientError::Unauthorized),
            423 => Err(ClientError::Locked(refusal(&head, rest, &mut stream, status))),
            _ => Err(ClientError::Refused(refusal(&head, rest, &mut stream, status))),
        }
    }
}

/// Reads an answer's head; answers it as text and whatever bytes came after it.
fn read_head(stream: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(end) = bytes.windows(HEAD_END.len()).position(|window| window == HEAD_END) {
            let rest = bytes.split_off(end + HEAD_END.len());
            return Some((String::from_utf8_lossy(&bytes).into_owned(), rest));
        }
        if bytes.len() > MAX_HEAD {
            return None;
        }
        let read = stream.read(&mut chunk).ok().filter(|read| *read > 0)?;
        bytes.extend_from_slice(&chunk[..read]);
    }
}

/// The daemon's error sentence from a refused upgrade.
fn refusal(head: &str, mut body: Vec<u8>, stream: &mut TcpStream, status: u16) -> String {
    let length = head
        .lines()
        .find_map(|line| line.split_once(':').filter(|(name, _)| name.trim().eq_ignore_ascii_case("content-length")))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or_default()
        .min(MAX_HEAD);
    if body.len() < length {
        let mut more = vec![0; length - body.len()];
        if stream.read_exact(&mut more).is_ok() {
            body.extend_from_slice(&more);
        }
    }
    serde_json::from_slice::<ErrorBody>(&body).map_or_else(|_| format!("controllerd answered {status}"), |answer| answer.error)
}
