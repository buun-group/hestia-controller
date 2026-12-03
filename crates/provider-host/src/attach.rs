//! Attaching to the interactive session in a sandbox: tmux session `claude`, which `deploy/agent/hestia-agent.sh`
//! starts in session mode. On a machine over SSH, a terminal runs `docker exec -it` there, so SSH carries keys and
//! sizes. On this machine there is no terminal to borrow, so Docker's own API on its socket makes one inside the
//! container (an exec with a TTY), carries the raw stream, and resizes it.

use async_trait::async_trait;
use hestia_core::{ProviderError, Result, TermOutput, TermReader, TermWriter};
use hestia_ssh::{Output, Size, SshError};
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::UnixStream;
use tokio::sync::Mutex;

use crate::{HostProvider, Source, docker::safe_name};

/// The tmux session the sandbox runs Claude in.
const SESSION: &str = "claude";
/// The terminal type the session is told it runs in.
const TERM: &str = "xterm-256color";
/// Docker's socket when `DOCKER_HOST` names none.
const DOCKER_SOCKET: &str = "/var/run/docker.sock";
/// The prefix of a `DOCKER_HOST` that names a socket.
const UNIX_PREFIX: &str = "unix://";
/// The most of an HTTP answer read, headers and body together, before the stream.
const MAX_ANSWER: usize = 64 * 1024;
/// Bytes read from the stream at a time.
const CHUNK: usize = 16 * 1024;
/// Docker's API answers.
const OK_CREATED: u16 = 201;
const SWITCHING: u16 = 101;
const OK: u16 = 200;
const NO_CONTENT: u16 = 204;

impl HostProvider {
    /// Opens a terminal on sandbox `name`'s session.
    pub(crate) async fn open_session(&self, name: &str, cols: u16, rows: u16) -> Result<(Box<dyn TermReader>, Box<dyn TermWriter>)> {
        if !safe_name(name) {
            return Err(self.problem(format!("{name:?} is not a Hestia sandbox")));
        }
        match &self.source {
            Source::Ssh(target) => {
                let command = format!("docker exec -it -e TERM={TERM} {name} tmux attach -t {SESSION}");
                let shell = hestia_ssh::open_command(target, Size { cols, rows }, &command).await.map_err(|error| self.failed(&error))?;
                let (reader, writer) = shell.split();
                Ok((Box::new(SshReader(reader)), Box::new(SshWriter(Mutex::new(Some(writer))))))
            }
            Source::Local => {
                let socket = socket();
                let exec = create_exec(&socket, name).await.map_err(|reason| self.problem(reason))?;
                let (reader, writer) = start_exec(&socket, &exec).await.map_err(|reason| self.problem(reason))?;
                let writer = LocalWriter { socket, exec, writer: Mutex::new(writer) };
                let _ = writer.resize(cols, rows).await;
                Ok((Box::new(reader), Box::new(writer)))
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

/// Docker's socket on this machine.
fn socket() -> String {
    std::env::var("DOCKER_HOST").ok().and_then(|host| host.strip_prefix(UNIX_PREFIX).map(str::to_owned)).unwrap_or_else(|| DOCKER_SOCKET.to_owned())
}

/// Makes an exec with a TTY that attaches to the session; answers its id.
async fn create_exec(socket: &str, name: &str) -> std::result::Result<String, String> {
    let body = serde_json::json!({
        "AttachStdin": true, "AttachStdout": true, "AttachStderr": true, "Tty": true,
        "Env": [format!("TERM={TERM}")],
        "Cmd": ["tmux", "attach", "-t", SESSION],
    })
    .to_string();
    let (status, answer) = call(socket, "POST", &format!("/containers/{name}/exec"), Some(&body)).await?;
    if status != OK_CREATED {
        return Err(format!("Docker would not open the session ({status}): {}", answer.trim()));
    }
    let value: serde_json::Value = serde_json::from_str(&answer).map_err(|error| format!("Docker's answer was unreadable: {error}"))?;
    value["Id"].as_str().filter(|id| id.chars().all(|c| c.is_ascii_hexdigit())).map(str::to_owned).ok_or_else(|| "Docker gave no exec id".to_owned())
}

/// Starts the exec and takes over the connection as the terminal's stream.
async fn start_exec(socket: &str, exec: &str) -> std::result::Result<(LocalReader, WriteHalf<UnixStream>), String> {
    let mut stream = connect(socket).await?;
    let body = r#"{"Detach":false,"Tty":true}"#;
    let head = format!(
        "POST /exec/{exec}/start HTTP/1.1\r\nHost: docker\r\nContent-Type: application/json\r\nConnection: Upgrade\r\nUpgrade: tcp\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.map_err(|error| error.to_string())?;
    let mut read = Vec::new();
    let mut chunk = [0u8; 1024];
    let end = loop {
        if let Some(at) = find(&read, b"\r\n\r\n") {
            break at + 4;
        }
        if read.len() > MAX_ANSWER {
            return Err("Docker's answer had no end".to_owned());
        }
        let got = stream.read(&mut chunk).await.map_err(|error| error.to_string())?;
        if got == 0 {
            return Err("Docker hung up before the session opened".to_owned());
        }
        read.extend_from_slice(&chunk[..got]);
    };
    let status = status_of(&read[..end]);
    if status != SWITCHING && status != OK {
        return Err(format!("Docker would not start the session ({status})"));
    }
    let early = read[end..].to_vec();
    let (reader, writer) = tokio::io::split(stream);
    Ok((LocalReader { reader, early: (!early.is_empty()).then_some(early), ended: false }, writer))
}

/// One request on its own connection; answers the status and the body.
async fn call(socket: &str, method: &str, path: &str, body: Option<&str>) -> std::result::Result<(u16, String), String> {
    let mut stream = connect(socket).await?;
    let body = body.unwrap_or_default();
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: docker\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.map_err(|error| error.to_string())?;
    let mut answer = Vec::new();
    stream.take(MAX_ANSWER as u64).read_to_end(&mut answer).await.map_err(|error| error.to_string())?;
    let end = find(&answer, b"\r\n\r\n").ok_or_else(|| "Docker's answer was cut short".to_owned())?;
    let head = String::from_utf8_lossy(&answer[..end]).to_ascii_lowercase();
    let raw = &answer[end + 4..];
    let body = if head.contains("transfer-encoding: chunked") { unchunk(raw) } else { raw.to_vec() };
    Ok((status_of(&answer[..end]), String::from_utf8_lossy(&body).into_owned()))
}

async fn connect(socket: &str) -> std::result::Result<UnixStream, String> {
    UnixStream::connect(socket).await.map_err(|error| format!("cannot reach Docker at {socket}: {error}. Is the daemon's user in the docker group?"))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// The status in an HTTP answer's first line.
fn status_of(head: &[u8]) -> u16 {
    String::from_utf8_lossy(head).split_whitespace().nth(1).and_then(|code| code.parse().ok()).unwrap_or(0)
}

/// A chunked body, put back together.
fn unchunk(mut raw: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    while let Some(line) = find(raw, b"\r\n") {
        let size = usize::from_str_radix(String::from_utf8_lossy(&raw[..line]).trim(), 16).unwrap_or(0);
        if size == 0 || raw.len() < line + 2 + size {
            break;
        }
        body.extend_from_slice(&raw[line + 2..line + 2 + size]);
        raw = raw.get(line + 2 + size + 2..).unwrap_or_default();
    }
    body
}

struct LocalReader {
    reader: ReadHalf<UnixStream>,
    early: Option<Vec<u8>>,
    ended: bool,
}

#[async_trait]
impl TermReader for LocalReader {
    async fn next(&mut self) -> TermOutput {
        if let Some(early) = self.early.take() {
            return TermOutput::Data(early);
        }
        if self.ended {
            return TermOutput::Closed("the session closed".to_owned());
        }
        let mut chunk = vec![0u8; CHUNK];
        match self.reader.read(&mut chunk).await {
            Ok(0) | Err(_) => {
                self.ended = true;
                TermOutput::Closed("you left the session, or it ended".to_owned())
            }
            Ok(got) => {
                chunk.truncate(got);
                TermOutput::Data(chunk)
            }
        }
    }
}

struct LocalWriter {
    socket: String,
    exec: String,
    writer: Mutex<WriteHalf<UnixStream>>,
}

fn local_failed(reason: String) -> ProviderError {
    ProviderError::Protocol { provider: String::new(), reason }
}

#[async_trait]
impl TermWriter for LocalWriter {
    async fn send(&self, bytes: &[u8]) -> Result<()> {
        self.writer.lock().await.write_all(bytes).await.map_err(|error| local_failed(error.to_string()))
    }

    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let path = format!("/exec/{}/resize?h={rows}&w={cols}", self.exec);
        let (status, answer) = call(&self.socket, "POST", &path, None).await.map_err(local_failed)?;
        if status == OK || status == NO_CONTENT || status == OK_CREATED {
            Ok(())
        } else {
            Err(local_failed(format!("Docker would not resize the session ({status}): {}", answer.trim())))
        }
    }

    async fn close(self: Box<Self>) {
        let _ = self.writer.lock().await.shutdown().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunked_bodies_are_put_back_together() {
        assert_eq!(unchunk(b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"), b"hello world".to_vec());
        assert_eq!(unchunk(b"0\r\n\r\n"), Vec::<u8>::new());
    }

    #[test]
    fn the_status_is_read_from_the_first_line() {
        assert_eq!(status_of(b"HTTP/1.1 101 UPGRADED\r\nUpgrade: tcp"), 101);
        assert_eq!(status_of(b"garbage"), 0);
    }
}
