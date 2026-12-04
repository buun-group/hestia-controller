//! Remote Desktop to a Windows machine: opens the system's own RDP client on the machine's address. The window holds
//! no password; the RDP client asks for it, as it always does.

use std::process::Command;

use gpui::Context;

use crate::actions::Notice;
use crate::copy;
use crate::launch::quiet;
use crate::workspace::Workspace;

/// The port Remote Desktop listens on.
const RDP_PORT: u16 = 3389;
/// The RDP clients tried on Linux, newest first: `xfreerdp3`, `xfreerdp`, then `remmina`.
#[cfg(all(unix, not(target_os = "macos")))]
const LINUX_CLIENTS: [&str; 3] = ["xfreerdp3", "xfreerdp", "remmina"];

/// The machine's host name or address, from a connection address such as `ssh://user@192.168.1.215:22`.
#[must_use]
pub fn host(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://").map_or(url.trim(), |(_, rest)| rest);
    let authority = rest.split('/').next()?;
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next()?,
        None => authority.split(':').next()?,
    };
    (!host.is_empty()).then(|| host.to_owned())
}

/// Starts the RDP client on `host`, without waiting for it.
fn launch(host: &str) -> std::io::Result<()> {
    let address = format!("{host}:{RDP_PORT}");
    #[cfg(windows)]
    {
        quiet(Command::new("mstsc").arg(format!("/v:{address}"))).spawn().map(drop)
    }
    #[cfg(target_os = "macos")]
    {
        quiet(Command::new("open").arg(format!("rdp://full%20address=s:{address}"))).spawn().map(drop)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut last = std::io::Error::from(std::io::ErrorKind::NotFound);
        for client in LINUX_CLIENTS {
            let mut command = Command::new(client);
            if client == "remmina" {
                command.arg(format!("rdp://{address}"));
            } else {
                command.arg(format!("/v:{address}"));
            }
            match quiet(&mut command).spawn() {
                Ok(_) => return Ok(()),
                Err(error) => last = error,
            }
        }
        Err(last)
    }
}

impl Workspace {
    /// Opens Remote Desktop to the machine at connection address `url`; says what to install when no client is found.
    pub fn open_remote_desktop(&mut self, url: &str, cx: &mut Context<Self>) {
        let opened = host(url).ok_or(copy::RDP_NO_HOST.to_owned()).and_then(|host| launch(&host).map_err(|error| copy::rdp_failed(&error.to_string())));
        if let Err(text) = opened {
            self.notice = Some(Notice { ok: false, text });
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_comes_out_of_any_address() {
        assert_eq!(host("ssh://192.168.1.215").as_deref(), Some("192.168.1.215"));
        assert_eq!(host("ssh://admin@win.lan:2222").as_deref(), Some("win.lan"));
        assert_eq!(host("ssh://[fe80::1]:22").as_deref(), Some("fe80::1"));
        assert_eq!(host("ssh://"), None);
    }
}
