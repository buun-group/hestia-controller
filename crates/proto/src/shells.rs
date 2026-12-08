//! SSH logins and the terminal. The owner saves a login for a machine once (its address, user, and a key Hestia makes
//! or one they paste, or a password); the daemon tests it, pins the machine's host key, and keeps the secret in its
//! owner-only file. Opening a terminal then takes one click: the client asks the daemon to upgrade an HTTP request on
//! [`super::routes::TERMINAL`], and from then on the connection carries [`frame`]s both ways.

use hestia_core::ResourceId;
use serde::{Deserialize, Serialize};

/// How a login proves who it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShellLogin {
    /// A key pair the daemon made with [`super::routes::SHELL_KEYS`]: `key` is the id it answered.
    Made {
        /// The made key's id.
        key: String,
    },
    /// An unencrypted OpenSSH private key the owner pasted.
    Key {
        /// `-----BEGIN OPENSSH PRIVATE KEY-----` text.
        private: String,
    },
    /// A password.
    Password {
        /// The password.
        password: String,
    },
}

/// How a saved login proves who it is, without the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginKind {
    /// A private key.
    Key,
    /// A password.
    Password,
}

/// `POST /v1/shells/test` and `POST /v1/shells`: a login to try or keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellRequest {
    /// The words the UI shows for it, such as `docker-01`.
    pub label: String,
    /// The machine's address or host name.
    pub host: String,
    /// Its SSH port.
    pub port: u16,
    /// The user to log in as.
    pub user: String,
    /// How to log in. Goes to the daemon once; never answered back.
    pub login: ShellLogin,
    /// The host key to trust, as `SHA256:...`. Empty on a first test, which learns it; required to keep the login.
    pub fingerprint: Option<String>,
    /// The resource it opens a terminal on, such as a VM, so its page offers the terminal.
    pub resource: Option<ResourceId>,
    /// The reporter connection whose link carries it, for a machine reached through the gateway; `host` is then
    /// only a label, since the link always ends at the machine's own SSH server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
}

/// A saved login, without its secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellInfo {
    /// Its id.
    pub id: String,
    /// The words the UI shows for it.
    pub label: String,
    /// The machine's address or host name.
    pub host: String,
    /// Its SSH port.
    pub port: u16,
    /// The user it logs in as.
    pub user: String,
    /// How it logs in.
    pub login: LoginKind,
    /// The machine's trusted host key, as `SHA256:...`.
    pub fingerprint: String,
    /// The resource it opens a terminal on.
    pub resource: Option<ResourceId>,
    /// The public half of its key, for `authorized_keys`, when it logs in with one.
    pub public_key: Option<String>,
    /// When it was saved, in Unix milliseconds.
    pub created_at: u64,
    /// The icon the owner chose, such as `icon:server`; none for the terminal glyph.
    #[serde(default)]
    pub icon: Option<String>,
    /// The reporter connection whose link carries it, when it is reached through the gateway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
}

/// What a machine connection's own login id starts with (`connection:<id>`): listed with the saved logins, it opens
/// a terminal with the connection's key, and goes with the connection.
pub const LINKED_SHELL: &str = "connection:";

/// The answer to `POST /v1/shells/{id}/monitor`: the reporter connection made for the machine, and the end of what
/// the install printed. It never carries the connection's key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorResponse {
    /// The new reporter connection.
    pub connection: crate::ConnectionInfo,
    /// The last lines the install printed.
    pub output: String,
}

/// The longest WSL distribution name a terminal opens into.
pub const WSL_DISTRO_MAX: usize = 64;

/// True when `name` can be a WSL distribution to open a terminal in: letters, digits, dots, dashes and underscores,
/// so it goes on `wsl.exe`'s command line as one word, with nothing a shell would read.
#[must_use]
pub fn valid_distro(name: &str) -> bool {
    !name.is_empty() && name.len() <= WSL_DISTRO_MAX && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// The answer to `GET /v1/shells`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellsResponse {
    /// Every saved login, oldest first.
    pub shells: Vec<ShellInfo>,
}

/// The answer to a test: the machine let the user in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellTestResponse {
    /// The machine's host key, as `SHA256:...`, for the owner to compare before trusting it.
    pub fingerprint: String,
}

/// The answer to `POST /v1/shells/keys`: a key pair the daemon made and holds for a while.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewKeyResponse {
    /// Its id, for [`ShellLogin::Made`].
    pub key: String,
    /// The line to add to the machine's `~/.ssh/authorized_keys`.
    pub public: String,
}

/// The terminal stream's framing. After the upgrade, each side sends frames: one kind byte, a big-endian `u32`
/// length, then that many bytes.
pub mod frame {
    /// The `Upgrade` header's value for the terminal.
    pub const PROTOCOL: &str = "hestia-terminal";
    /// Client to daemon: keys or pasted text. Daemon to client: what the shell printed.
    pub const DATA: u8 = 0;
    /// Client to daemon: the terminal's new size, columns then rows, each a big-endian `u16`.
    pub const RESIZE: u8 = 1;
    /// Daemon to client: the shell ended; the payload says why, in words.
    pub const CLOSED: u8 = 2;
    /// The bytes before a frame's payload.
    pub const HEADER: usize = 5;
    /// The longest payload either side sends or accepts.
    pub const MAX: usize = 1 << 20;

    /// One frame, ready to write.
    #[must_use]
    pub fn encode(kind: u8, payload: &[u8]) -> Vec<u8> {
        let length = u32::try_from(payload.len().min(MAX)).unwrap_or(u32::MAX);
        let mut out = Vec::with_capacity(HEADER + payload.len());
        out.push(kind);
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(&payload[..payload.len().min(MAX)]);
        out
    }

    /// A resize frame.
    #[must_use]
    pub fn resize(cols: u16, rows: u16) -> Vec<u8> {
        let mut size = cols.to_be_bytes().to_vec();
        size.extend_from_slice(&rows.to_be_bytes());
        encode(RESIZE, &size)
    }

    /// Reads a frame header: its kind and payload length, or none when the length is over [`MAX`].
    #[must_use]
    pub fn header(bytes: [u8; HEADER]) -> Option<(u8, usize)> {
        let length = usize::try_from(u32::from_be_bytes([bytes[1], bytes[2], bytes[3], bytes[4]])).ok()?;
        (length <= MAX).then_some((bytes[0], length))
    }

    /// Reads a resize payload.
    #[must_use]
    pub fn size(payload: &[u8]) -> Option<(u16, u16)> {
        match payload {
            [c0, c1, r0, r1] => Some((u16::from_be_bytes([*c0, *c1]), u16::from_be_bytes([*r0, *r1]))),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::frame;

    #[test]
    fn a_frame_reads_back_as_it_was_written() {
        let bytes = frame::resize(120, 40);
        let header: [u8; frame::HEADER] = [bytes[0], bytes[1], bytes[2], bytes[3], bytes[4]];
        assert_eq!(frame::header(header), Some((frame::RESIZE, 4)));
        assert_eq!(frame::size(&bytes[frame::HEADER..]), Some((120, 40)));
        assert_eq!(frame::header([frame::DATA, 0xFF, 0xFF, 0xFF, 0xFF]), None);
    }

    #[test]
    fn only_a_plain_distribution_name_opens_a_wsl_terminal() {
        for good in ["Ubuntu", "Ubuntu-24.04", "docker-desktop", "my_distro"] {
            assert!(super::valid_distro(good), "{good} should be taken");
        }
        for bad in ["", "Ubuntu; calc", "a b", "x&y", "$(id)", "Ubuntu\r\n", &"a".repeat(super::WSL_DISTRO_MAX + 1)] {
            assert!(!super::valid_distro(bad), "{bad:?} should be refused");
        }
    }
}
