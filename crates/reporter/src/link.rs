//! The link: lets the daemon reach this machine's own SSH server through the gateway, so Hestia can open terminals
//! here with no port open. It is off until `hestia-reporter link` is run on this machine with a one-time code from
//! Hestia, and `hestia-reporter unlink` turns it off again. While it is on, the running reporter holds the link open
//! beside its reports, and notices within [`CHECK_EVERY`] when the settings change.
//!
//! The link answers only the daemon whose key it kept, and only by joining a stream to the SSH server on loopback
//! (`hestia_link::machine`). SSH still needs the daemon's key to log in.

use std::time::Duration;

use hestia_link::machine::{self, Link};
use hestia_link::noise::Identity;

use crate::ReporterError;
use crate::settings::{self, LinkSettings, Settings};

/// How often the running reporter reads its settings again, to start, change or stop the link.
const CHECK_EVERY: Duration = Duration::from_secs(15);
/// The first wait before holding the link again after it failed, and the longest.
const BACKOFF_MIN: Duration = Duration::from_secs(5);
const BACKOFF_MAX: Duration = Duration::from_secs(300);

/// Links this machine with the one-time `code` from its page in Hestia, reaching the SSH server on `port`.
///
/// # Errors
/// When the reporter does not send through a gateway, the gateway cannot be reached, or the code is refused.
pub fn link(code: &str, port: u16) -> Result<Settings, ReporterError> {
    let mut settings = settings::load()?;
    let Some(token) = settings.gateway_token.clone() else {
        return Err(ReporterError::Settings(
            "this reporter sends to the daemon's reporter port, not through a gateway. A link needs the gateway: install the reporter with Hestia's Add a machine.".to_owned(),
        ));
    };
    if port == 0 {
        return Err(ReporterError::Settings("the SSH port must be 1 to 65535.".to_owned()));
    }
    let linked = machine::link(&settings.daemon, &token, code).map_err(|error| ReporterError::Settings(format!("could not link: {error}")))?;
    settings.link = Some(LinkSettings { identity: linked.identity.private_hex(), daemon: linked.daemon, port });
    settings::save(&settings)?;
    Ok(settings)
}

/// Turns the link off.
///
/// # Errors
/// When the settings cannot be read or written.
pub fn unlink() -> Result<bool, ReporterError> {
    let mut settings = settings::load()?;
    let was = settings.link.take().is_some();
    settings::save(&settings)?;
    Ok(was)
}

/// The link the settings file holds now, if it is on and complete.
fn current() -> Option<Link> {
    let settings = settings::load().ok()?;
    let kept = settings.link?;
    Some(Link {
        url: settings.daemon,
        token: settings.gateway_token?,
        identity: Identity::from_private_hex(&kept.identity).ok()?,
        daemon: kept.daemon,
        port: kept.port,
    })
}

/// True when `a` and `b` are the same link.
fn same(a: &Link, b: &Link) -> bool {
    a.identity.public_hex() == b.identity.public_hex() && a.daemon == b.daemon && a.port == b.port && a.url == b.url
}

/// Waits until the settings no longer hold `link`: it was turned off or changed.
async fn changed(link: &Link) {
    loop {
        tokio::time::sleep(CHECK_EVERY).await;
        if !current().is_some_and(|now| same(&now, link)) {
            return;
        }
    }
}

/// Holds the link open while the settings have it on, dialling again with a growing wait when it fails. Runs until
/// the reporter stops.
pub async fn hold() {
    let mut wait = BACKOFF_MIN;
    loop {
        let Some(link) = current() else {
            tokio::time::sleep(CHECK_EVERY).await;
            continue;
        };
        tokio::select! {
            outcome = machine::serve(&link) => {
                if let Err(error) = outcome {
                    eprintln!("link: {error}");
                }
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = changed(&link) => {}
                }
                wait = (wait * 2).min(BACKOFF_MAX);
            }
            () = changed(&link) => wait = BACKOFF_MIN,
        }
    }
}
