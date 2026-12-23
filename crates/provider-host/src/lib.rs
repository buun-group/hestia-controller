//! One Linux machine: the one the daemon runs on (`local`), or one it reaches over SSH (`ssh://runner.lan`). Reads
//! CPU, memory, swap, load, temperature, network, each file system, each NVIDIA GPU and each running Docker container,
//! so a CI machine shows its runners going busy and what that costs. Read only: it runs one script that reads files and
//! asks `df`, `nvidia-smi` and `docker stats`; it changes nothing.
//!
//! Over SSH the host key is pinned like a device certificate: its SHA-256, shown and kept as hex.

mod attach;
mod docker;
mod here;
pub use here::{no_window, read_here};
pub use map::HOST;
pub use probe::{OUTPUT_LIMIT, WINDOWS_COMMAND};
pub mod inbox;
mod keyprint;
mod kube;
mod map;
mod parse;
mod probe;
mod windows;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hestia_core::{Action, ActionResult, ActionSpec, Inventory, Metric, Provider, ProviderError, ProviderInfo, ProviderKind, Resource, ResourceId, Result};
use hestia_net::{Pin, Trust};
use hestia_ssh::{Login, SshError, Target};

use parse::Reading;

/// The adapter's name in `config.toml` and the API.
pub const ADAPTER: &str = "host";
/// The adapter for a Windows machine, read with PowerShell over its built-in OpenSSH server.
pub const WINDOWS_ADAPTER: &str = "windows";
/// The adapter for a machine that sends its own readings with `hestia-reporter`.
pub const REPORTER_ADAPTER: &str = "reporter";
/// How old a reporter's latest report may be before the machine counts as silent: four of its default sends.
const SILENT_AFTER: std::time::Duration = std::time::Duration::from_secs(60);
/// The address that means the machine the daemon runs on.
pub const LOCAL: &str = "local";
/// The scheme of a machine reached over SSH.
const SSH_SCHEME: &str = "ssh://";
/// SSH's port, when the address names none.
const SSH_PORT: u16 = 22;
/// How long one reading is reused, so one poll's inventory and metrics share it.
const CACHE_FOR: Duration = Duration::from_secs(2);
/// How long a Windows machine may take to answer: the login, then the script within its own limit, and a little more.
const WINDOWS_PATIENCE: Duration = Duration::from_secs(50);
/// What starts a private key, as opposed to a password.
const KEY_START: &str = "-----BEGIN";

/// What the adapter needs to connect.
pub struct Settings {
    /// The provider id.
    pub id: String,
    /// The words the UI shows for it.
    pub label: String,
    /// `local`, or `ssh://[user@]host[:port]`.
    pub url: String,
    /// The user to log in as over SSH, when the address names none.
    pub user: Option<String>,
    /// An OpenSSH private key or a password; empty for `local`.
    pub secret: String,
    /// The host key to accept, in hex, and where to record the one shown.
    pub trust: Arc<Trust>,
    /// True for a Windows machine: PowerShell reads it instead of a POSIX shell, and it runs no sandboxes.
    pub windows: bool,
    /// True for a machine that sends its own readings with `hestia-reporter`; the address is then only a name.
    pub pushed: bool,
}

/// Where the readings come from.
enum Source {
    /// This machine, by running the script here.
    Local,
    /// Another machine, over SSH.
    Ssh(Target),
    /// A machine that sends its readings, through [`inbox`].
    Pushed,
}

/// The last reading, and the one before it, which CPU use and network speed are measured from.
#[derive(Default)]
struct Readings {
    now: Option<(Instant, Arc<Reading>)>,
    then: Option<Arc<Reading>>,
}

/// One machine.
pub struct HostProvider {
    info: ProviderInfo,
    source: Source,
    trust: Arc<Trust>,
    readings: Mutex<Readings>,
    windows: bool,
}

/// True when `url` is the machine the daemon runs on, which needs no key and no pin.
#[must_use]
pub fn is_local(url: &str) -> bool {
    url.trim().eq_ignore_ascii_case(LOCAL)
}

/// True for an adapter whose machine is reached over SSH.
#[must_use]
pub fn is_host(adapter: &str) -> bool {
    [ADAPTER, WINDOWS_ADAPTER].contains(&adapter)
}

/// An SSH host key as OpenSSH prints it (`SHA256:...`), in Hestia's hex; none for anything else.
#[must_use]
pub fn host_key_hex(text: &str) -> Option<String> {
    let text = text.trim();
    text.starts_with("SHA256:").then(|| keyprint::to_hex(text)).flatten().filter(|hex| hex.split(':').count() == 32)
}

/// The SSH login an `ssh://[user@]host[:port]` connection makes: its user (from the address, else `user`), its key or
/// password, and the host key it trusts (`pin`, in hex). The daemon opens a connection's terminal with it.
///
/// # Errors
/// When the address is not an `ssh://` address, names no user, or has a port that is not a number.
pub fn ssh_target(url: &str, user: Option<&str>, secret: &str, pin: Option<&str>) -> std::result::Result<Target, String> {
    let url = url.trim();
    let rest = url.strip_prefix(SSH_SCHEME).ok_or_else(|| format!("{url:?} is not local or an ssh:// address. Write it like ssh://runner.lan"))?;
    let (user, address) = match rest.split_once('@') {
        Some((user, address)) => (Some(user.to_owned()), address),
        None => (user.map(str::trim).filter(|user| !user.is_empty()).map(str::to_owned), rest),
    };
    let user = user.ok_or_else(|| "name the user to log in as, in the address (ssh://me@runner.lan) or the user field.".to_owned())?;
    let address = address.trim_end_matches('/');
    let (host, port) = match address.rsplit_once(':') {
        Some((host, port)) => (host.to_owned(), port.parse().map_err(|_| format!("{port:?} is not a port."))?),
        None => (address.to_owned(), SSH_PORT),
    };
    let secret = secret.trim();
    let login = if secret.starts_with(KEY_START) { Login::Key(secret.to_owned()) } else { Login::Password(secret.to_owned()) };
    Ok(Target { host, port, user, login, fingerprint: pin.and_then(keyprint::to_openssh), through: None })
}

impl HostProvider {
    /// A provider for the machine `settings` names.
    ///
    /// # Errors
    /// When the address is neither `local` nor an `ssh://` address, or names no user.
    pub fn new(settings: Settings) -> Result<Self> {
        let invalid = |reason: String| ProviderError::Protocol { provider: settings.id.clone(), reason };
        let url = settings.url.trim();
        let source = if settings.pushed {
            Source::Pushed
        } else if is_local(url) {
            Source::Local
        } else {
            let pin = match settings.trust.pin() {
                Pin::Exactly(hex) => Some(hex),
                Pin::Learn | Pin::Public => None,
            };
            Source::Ssh(ssh_target(url, settings.user.as_deref(), &settings.secret, pin.map(String::as_str)).map_err(invalid)?)
        };
        let (adapter, brand) = if settings.pushed {
            (REPORTER_ADAPTER, map::LINUX_BRAND)
        } else if settings.windows {
            (WINDOWS_ADAPTER, windows::WINDOWS_BRAND)
        } else {
            (ADAPTER, map::LINUX_BRAND)
        };
        let info =
            ProviderInfo { id: settings.id, kind: ProviderKind::Compute, label: settings.label, adapter: adapter.to_owned(), brand: Some(brand.to_owned()) };
        Ok(Self { info, source, trust: settings.trust, readings: Mutex::new(Readings::default()), windows: settings.windows })
    }

    fn failed(&self, error: &SshError) -> ProviderError {
        let provider = self.info.id.clone();
        match error {
            SshError::Refused { .. } | SshError::BadKey(_) => ProviderError::Unauthorized { provider },
            SshError::Session(_) => ProviderError::Protocol { provider, reason: error.to_string() },
            SshError::Unreachable { .. } | SshError::HostKeyChanged { .. } => ProviderError::Unreachable { provider, reason: error.to_string() },
        }
    }

    /// Runs the script and answers what it printed.
    async fn run(&self) -> Result<String> {
        match &self.source {
            Source::Local => {
                let provider = self.info.id.clone();
                // The daemon on Windows reads its own machine with PowerShell, as it reads one over SSH.
                match tokio::task::spawn_blocking(read_here).await {
                    Ok(Ok(output)) => Ok(output),
                    Ok(Err(error)) => Err(ProviderError::Unsupported { provider, what: format!("reading this machine needs a POSIX shell: {error}") }),
                    Err(error) => Err(ProviderError::Protocol { provider, reason: error.to_string() }),
                }
            }
            // A reporter's readings come through the inbox; nothing is run for them.
            Source::Pushed => Err(ProviderError::Unsupported { provider: self.info.id.clone(), what: "running the script on a reporter's machine".to_owned() }),
            Source::Ssh(target) => {
                let ran = if self.windows {
                    let input = Some(probe::WINDOWS_SCRIPT.as_bytes());
                    hestia_ssh::run_with(target, probe::WINDOWS_COMMAND, input, probe::OUTPUT_LIMIT, probe::WINDOWS_TIMEOUT).await.map(|finished| finished.ran)
                } else {
                    hestia_ssh::run(target, probe::SCRIPT, probe::OUTPUT_LIMIT).await
                };
                if let Some(seen) = match &ran {
                    Ok(ran) => keyprint::to_hex(&ran.fingerprint),
                    Err(SshError::HostKeyChanged { shown, .. }) => keyprint::to_hex(shown),
                    Err(_) => None,
                } {
                    self.trust.saw(seen);
                }
                ran.map(|ran| ran.output).map_err(|error| self.failed(&error))
            }
        }
    }

    /// The latest reading and the one before it, reading afresh when the cached one is old.
    async fn reading(&self) -> Result<(Arc<Reading>, Option<Arc<Reading>>)> {
        if matches!(self.source, Source::Pushed) {
            return self.pushed_reading();
        }
        {
            let readings = self.readings.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((at, now)) = &readings.now
                && at.elapsed() < CACHE_FOR
            {
                return Ok((Arc::clone(now), readings.then.clone()));
            }
        }
        let output = self.run().await?;
        let fresh = Arc::new(parse::reading(&output));
        if fresh.hostname.is_empty() && fresh.cpu_ticks.1 == 0 {
            return Err(ProviderError::Protocol {
                provider: self.info.id.clone(),
                reason: if self.windows {
                    "the machine printed nothing Hestia can read. Is it Windows with OpenSSH Server running?".to_owned()
                } else {
                    "the machine printed nothing Hestia can read. Is it Linux?".to_owned()
                },
            });
        }
        let mut readings = self.readings.lock().unwrap_or_else(PoisonError::into_inner);
        readings.then = readings.now.take().map(|(_, now)| now);
        readings.now = Some((Instant::now(), Arc::clone(&fresh)));
        Ok((fresh, readings.then.clone()))
    }
}

#[async_trait]
impl Provider for HostProvider {
    fn info(&self) -> ProviderInfo {
        // The logo follows the distribution once the machine has been read: Ubuntu's for Ubuntu, Tux before.
        let readings = self.readings.lock().unwrap_or_else(PoisonError::into_inner);
        let before = if self.windows { windows::WINDOWS_BRAND } else { map::LINUX_BRAND };
        let distro = readings.now.as_ref().map_or(before, |(_, now)| map::distro_brand(&now.distro));
        ProviderInfo { brand: Some(distro.to_owned()), ..self.info.clone() }
    }

    fn patience(&self) -> Option<Duration> {
        (self.windows && !matches!(self.source, Source::Pushed)).then_some(WINDOWS_PATIENCE)
    }

    async fn discover(&self) -> Result<Vec<Resource>> {
        let (now, _) = self.reading().await?;
        Ok(map::resources(&self.info.id, &now).into_iter().take(1).collect())
    }

    async fn inventory(&self) -> Result<Inventory> {
        let (now, _) = self.reading().await?;
        Ok(Inventory { resources: map::resources(&self.info.id, &now) })
    }

    async fn metrics(&self) -> Result<Vec<Metric>> {
        let (now, then) = self.reading().await?;
        Ok(map::metrics(&self.info.id, &now, then.as_deref()))
    }

    async fn actions(&self, _resource: &ResourceId) -> Result<Vec<ActionSpec>> {
        Ok(Vec::new())
    }

    async fn execute(&self, action: Action) -> Result<ActionResult> {
        Err(ProviderError::UnknownAction { resource: action.resource, action: action.action })
    }

    fn sandboxes(&self) -> Option<&dyn hestia_core::Sandboxes> {
        // Sandboxes are Docker driven with POSIX shell scripts: a Windows machine over SSH runs them in its WSL; the
        // daemon's own Windows machine has no shell for them.
        let windows_here = (self.windows && matches!(self.source, Source::Local)) || matches!(self.source, Source::Pushed);
        (!windows_here).then_some(self as &dyn hestia_core::Sandboxes)
    }
}
