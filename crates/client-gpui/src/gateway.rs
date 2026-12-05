//! Remote access through the Hestia Gateway. On another computer, this window pairs once with the daemon's one-time
//! code and keeps the pairing (the gateway's address and client token, this computer's key pair, the daemon's public
//! key) in an owner-only file beside its preferences. It then runs a proxy on loopback that carries every API call and
//! terminal through one end-to-end encrypted session, so the rest of the window works as it does on the daemon's own
//! machine. It never holds the daemon's API token: the daemon adds it to what arrives from a paired computer. On the
//! daemon's machine, Settings makes pairing codes and lists the paired computers.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use gpui::{AppContext, Context, Entity};
use hestia_link::app::{LinkState, Proxy, Remote};
use hestia_link::noise::Identity;
use hestia_proto::gateway::{GatewayStatus, PairCode};
use serde::{Deserialize, Serialize};

use crate::copy;
use crate::input::TextInput;
use crate::workspace::{Link, Workspace};

/// The pairing's file, beside the preferences.
const FILE: &str = "gateway.json";

/// What pairing keeps.
#[derive(Serialize, Deserialize)]
struct Pairing {
    /// The gateway's address.
    url: String,
    /// The gateway's client token.
    token: String,
    /// This computer's private key, in hex.
    private: String,
    /// The daemon's public key, in hex.
    daemon: String,
}

/// The running proxy, with the gateway it reaches.
static PROXY: Mutex<Option<(String, Proxy)>> = Mutex::new(None);

fn path() -> Option<PathBuf> {
    crate::chrome::app_folder().map(|folder| folder.join(FILE))
}

fn load() -> Option<Pairing> {
    serde_json::from_slice(&std::fs::read(path()?).ok()?).ok()
}

/// Writes the pairing, readable by this user only.
fn save(pairing: &Pairing) -> Result<(), String> {
    let path = path().ok_or_else(|| copy::NO_SETTINGS_FOLDER.to_owned())?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(pairing).map_err(|error| error.to_string())?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&path).map_err(|error| error.to_string())?;
    std::io::Write::write_all(&mut file, &bytes).map_err(|error| error.to_string())
}

/// Where API calls go when this computer is paired: the proxy, started on first use. None on the daemon's own
/// machine.
pub fn base() -> Option<String> {
    let mut proxy = PROXY.lock().unwrap_or_else(PoisonError::into_inner);
    if proxy.is_none() {
        let pairing = load()?;
        let identity = Identity::from_private_hex(&pairing.private).ok()?;
        let started = hestia_link::app::start(Remote { url: pairing.url.clone(), token: pairing.token, identity, daemon: pairing.daemon }).ok()?;
        *proxy = Some((pairing.url, started));
    }
    proxy.as_ref().map(|(_, started)| format!("http://{}", started.addr()))
}

/// The gateway this window works through, if it does.
pub fn url() -> Option<String> {
    PROXY.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(|(url, _)| url.clone())
}

/// True while this window works through a gateway.
pub fn active() -> bool {
    PROXY.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

/// Why the gateway is not carrying calls now, when it is not.
pub fn trouble() -> Option<String> {
    let proxy = PROXY.lock().unwrap_or_else(PoisonError::into_inner);
    match proxy.as_ref()?.1.state() {
        LinkState::Online => None,
        LinkState::Connecting => Some(copy::GATEWAY_CONNECTING.to_owned()),
        LinkState::DaemonAway => Some(copy::GATEWAY_DAEMON_AWAY.to_owned()),
        LinkState::Failed(why) => Some(why),
    }
}

/// Pairs with the daemon behind the gateway at `url` and keeps the pairing; blocks until the daemon answers.
fn pair(url: &str, token: &str, code: &str) -> Result<(), String> {
    let paired = hestia_link::app::pair(url, token, code, &computer_name()).map_err(|error| error.to_string())?;
    save(&Pairing { url: url.to_owned(), token: token.to_owned(), private: paired.identity.private_hex(), daemon: paired.daemon })?;
    // A proxy for an older pairing stops; the next call starts one for this one.
    PROXY.lock().unwrap_or_else(PoisonError::into_inner).take();
    Ok(())
}

/// Stops using the gateway on this computer and forgets the pairing.
fn forget() {
    PROXY.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(path) = path() {
        let _ = std::fs::remove_file(path);
    }
}

/// This computer's name, for the daemon's list of paired computers.
fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| copy::THIS_COMPUTER.to_owned())
}

/// The window's remote access state.
#[derive(Default)]
pub struct Gateway {
    /// The connect form on the offline card: address, client token, pairing code.
    pub form: Option<(Entity<TextInput>, Entity<TextInput>, Entity<TextInput>)>,
    /// True while pairing, or while the daemon makes a code.
    pub busy: bool,
    /// Why the last pairing, code or unpairing failed.
    pub error: Option<String>,
    /// Settings: the daemon's gateway link and paired computers, once asked.
    pub status: Option<GatewayStatus>,
    /// Settings: the reveal code field that makes a pairing code.
    pub code_field: Option<Entity<TextInput>>,
    /// Settings: the pairing code just made.
    pub made: Option<PairCode>,
}

impl Workspace {
    /// Opens the connect form on the offline card.
    pub fn open_gateway_form(&mut self, cx: &mut Context<Self>) {
        if self.gateway.form.is_none() {
            let url = cx.new(|cx| TextInput::new(copy::GATEWAY_URL_PLACEHOLDER, false, cx));
            let token = cx.new(|cx| TextInput::new(copy::GATEWAY_TOKEN_PLACEHOLDER, true, cx));
            let code = cx.new(|cx| TextInput::new(copy::PAIR_CODE_PLACEHOLDER, false, cx));
            self.gateway.form = Some((url, token, code));
        }
        self.gateway.error = None;
        cx.notify();
    }

    /// Pairs with the typed address, token and code. The token and code fields are emptied either way.
    pub fn submit_gateway_pair(&mut self, cx: &mut Context<Self>) {
        let Some((url, token, code)) = self.gateway.form.clone() else { return };
        let (address, secret, typed) = (url.read(cx).text().trim().to_owned(), token.read(cx).text().trim().to_owned(), code.read(cx).text().trim().to_owned());
        token.update(cx, TextInput::clear);
        code.update(cx, TextInput::clear);
        if address.is_empty() || secret.is_empty() || typed.is_empty() {
            self.gateway.error = Some(copy::FILL_ALL_THREE.to_owned());
            cx.notify();
            return;
        }
        self.gateway.busy = true;
        self.gateway.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let paired = cx.background_executor().spawn(async move { pair(&address, &secret, &typed) }).await;
            let _ = this.update(cx, |this, cx| {
                this.gateway.busy = false;
                match paired {
                    Ok(()) => {
                        this.gateway.form = None;
                        this.reconnect(cx);
                    }
                    Err(error) => this.gateway.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Stops using the gateway on this computer, and looks for a daemon here instead.
    pub fn forget_gateway(&mut self, cx: &mut Context<Self>) {
        forget();
        self.reconnect(cx);
    }

    /// Drops the client, so the next poll makes one for where the daemon is now.
    fn reconnect(&mut self, cx: &mut Context<Self>) {
        self.api = None;
        self.link = Link::Connecting;
        cx.notify();
    }

    /// Settings: asks the daemon for its gateway link and paired computers.
    pub fn load_gateway(&mut self, cx: &mut Context<Self>) {
        if self.gateway.code_field.is_none() {
            self.gateway.code_field = Some(cx.new(|cx| TextInput::new(copy::ENTER_CODE, true, cx)));
        }
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let status = cx.background_executor().spawn(async move { api.gateway_status() }).await;
            let _ = this.update(cx, |this, cx| {
                match status {
                    Ok(status) => this.gateway.status = Some(status),
                    Err(error) => this.gateway.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Settings: makes a pairing code with the typed reveal code. The field is emptied either way.
    pub fn make_pair_code(&mut self, cx: &mut Context<Self>) {
        let (Some(api), Some(field)) = (self.api.clone(), self.gateway.code_field.clone()) else { return };
        let code = field.read(cx).text().to_owned();
        field.update(cx, TextInput::clear);
        if code.is_empty() {
            return;
        }
        self.gateway.busy = true;
        self.gateway.error = None;
        self.gateway.made = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { api.gateway_pair(&code) }).await;
            let _ = this.update(cx, |this, cx| {
                this.gateway.busy = false;
                match made {
                    Ok(made) => this.gateway.made = Some(made),
                    Err(error) => this.gateway.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Settings: unpairs the computer with key `key`, then reads the list again.
    pub fn unpair_device(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { api.gateway_unpair(&key) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = done {
                    this.gateway.error = Some(error.to_string());
                }
                this.load_gateway(cx);
            });
        })
        .detach();
    }
}
