//! SSH logins, as the window holds them: the saved ones, and the form that saves one. A login's secret (a key file's
//! text or a password) goes to the daemon on test and save, then leaves the form; a key the daemon makes never comes
//! here at all, only its public line. Every call runs on the background executor through `api.rs`.

use gpui::{AppContext, ClipboardItem, Context, Entity};
use hestia_core::{Resource, ResourceId};
use hestia_proto::{NewKeyResponse, ShellInfo};

use crate::input::TextInput;
use crate::workspace::Workspace;

mod submit;

/// SSH's own port.
const SSH_PORT: &str = "22";
/// The user a new login starts with.
const DEFAULT_USER: &str = "root";
/// The properties an adapter puts a machine's address under.
const ADDRESS_KEYS: [&str; 2] = ["IP address", "Address"];

/// How a login proves who it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// A key pair the daemon makes.
    Made,
    /// A private key file on this computer, read once and sent to the daemon.
    File,
    /// A password.
    Password,
}

impl Method {
    /// Every method, in the form's order.
    pub const ALL: [Self; 3] = [Self::Made, Self::File, Self::Password];
}

/// Where the form stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// Being filled in.
    Editing,
    /// The daemon is trying it.
    Testing,
    /// It logged in; the machine's host key, to trust.
    Tested(String),
    /// The daemon is saving it.
    Saving,
}

/// The form that saves a login.
pub struct Form {
    /// The resource it opens a terminal on, when started from one.
    pub resource: Option<ResourceId>,
    /// The login's name.
    pub label: Entity<TextInput>,
    /// The machine's address.
    pub host: Entity<TextInput>,
    /// Its SSH port.
    pub port: Entity<TextInput>,
    /// True while the list of common ports is open.
    pub port_open: bool,
    /// The user.
    pub user: Entity<TextInput>,
    /// A private key file's path.
    pub key_file: Entity<TextInput>,
    /// The password, masked.
    pub password: Entity<TextInput>,
    /// How it logs in.
    pub method: Method,
    /// The key the daemon made, when it made one.
    pub made: Option<NewKeyResponse>,
    /// True once the public line was copied.
    pub copied: bool,
    /// Where it stands.
    pub stage: Stage,
    /// The last thing that went wrong.
    pub error: Option<String>,
    /// The reporter connection whose link the login goes through, when it does; the address and port then do not
    /// apply, since the link reaches only the machine's own SSH server.
    pub through: Option<String>,
}

/// The SSH logins' state.
#[derive(Default)]
pub struct Shells {
    /// True once the first fetch has answered, so the view shows skeletons until then.
    pub loaded: bool,
    /// Every saved login.
    pub list: Vec<ShellInfo>,
    /// The form, while open.
    pub form: Option<Form>,
    /// The login whose Forget was pressed once.
    pub arming: Option<String>,
    /// The last thing that went wrong.
    pub error: Option<String>,
}

/// A key file's path, with `~` as the home folder.
pub(crate) fn expand(path: &str) -> std::path::PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))) {
        (Some(rest), Some(home)) => std::path::Path::new(&home).join(rest),
        _ => std::path::PathBuf::from(path),
    }
}

/// The address an adapter reported for `resource`, when it reported one.
pub fn address(resource: &Resource) -> Option<&String> {
    ADDRESS_KEYS.iter().find_map(|key| resource.properties.get(*key))
}

impl Workspace {
    /// Fetches the saved logins.
    pub fn refresh_shells(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let fetched = cx.background_executor().spawn(async move { api.shells() }).await;
            let _ = this.update(cx, |this, cx| {
                this.shells.loaded = true;
                match fetched {
                    Ok(list) => {
                        this.shells.list = list;
                        this.shells.error = None;
                    }
                    Err(error) => this.shells.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The saved login that opens a terminal on `resource`.
    pub fn shell_for(&self, resource: &ResourceId) -> Option<&ShellInfo> {
        self.shells.list.iter().find(|shell| shell.resource.as_ref() == Some(resource))
    }

    /// Opens the form, filled in from `resource` when started from one.
    pub fn open_shell_form(&mut self, resource: Option<&Resource>, cx: &mut Context<Self>) {
        let address = resource.and_then(address).cloned().unwrap_or_default();
        let name = resource.map(|resource| resource.name.clone()).unwrap_or_default();
        let field = |placeholder: &str, text: &str, masked: bool, cx: &mut Context<Self>| {
            let (placeholder, text) = (placeholder.to_owned(), text.to_owned());
            cx.new(move |cx| TextInput::new(placeholder, masked, cx).with_text(&text))
        };
        self.shells.form = Some(Form {
            resource: resource.map(|resource| resource.id.clone()),
            label: field(&name, &name, false, cx),
            host: field(crate::copy::HOST_PLACEHOLDER, &address, false, cx),
            port: field(SSH_PORT, SSH_PORT, false, cx),
            port_open: false,
            user: field(DEFAULT_USER, DEFAULT_USER, false, cx),
            key_file: field(crate::copy::KEY_FILE_PLACEHOLDER, "", false, cx),
            password: field(crate::copy::PASSWORD_PLACEHOLDER, "", true, cx),
            method: Method::Made,
            made: None,
            copied: false,
            stage: Stage::Editing,
            error: None,
            through: None,
        });
        cx.notify();
    }

    /// Opens or closes the list of common ports.
    pub fn toggle_port_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.shells.form {
            form.port_open = !form.port_open;
            cx.notify();
        }
    }

    /// Closes the list of common ports.
    pub fn close_port_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.shells.form
            && form.port_open
        {
            form.port_open = false;
            cx.notify();
        }
    }

    /// Puts common port `port` in the field and closes the list.
    pub fn choose_port(&mut self, port: u16, cx: &mut Context<Self>) {
        let Some(form) = &mut self.shells.form else { return };
        form.port_open = false;
        let text = port.to_string();
        form.port.update(cx, |input, cx| input.set_text(&text, cx));
        cx.notify();
    }

    /// Closes the form, emptying its password.
    pub fn close_shell_form(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = self.shells.form.take() {
            form.password.update(cx, TextInput::clear);
        }
        cx.notify();
    }

    /// Chooses how the login proves who it is.
    pub fn choose_method(&mut self, method: Method, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.shells.form {
            form.method = method;
            form.stage = Stage::Editing;
            form.error = None;
        }
        cx.notify();
    }

    /// Asks the daemon for a key pair; its public line shows in the form.
    pub fn make_key(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { api.new_key() }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = &mut this.shells.form {
                    match made {
                        Ok(key) => {
                            form.made = Some(key);
                            form.copied = false;
                        }
                        Err(error) => form.error = Some(error.to_string()),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Copies the made key's public line.
    pub fn copy_public_key(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &mut self.shells.form else { return };
        if let Some(made) = &form.made {
            cx.write_to_clipboard(ClipboardItem::new_string(made.public.clone()));
            form.copied = true;
        }
        cx.notify();
    }

    /// Forgets a saved login, on the second press.
    pub fn forget_shell(&mut self, id: String, cx: &mut Context<Self>) {
        if self.shells.arming.as_ref() != Some(&id) {
            self.shells.arming = Some(id);
            cx.notify();
            return;
        }
        self.shells.arming = None;
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let target = id.clone();
            let removed = cx.background_executor().spawn(async move { api.remove_shell(&target) }).await;
            let _ = this.update(cx, |this, cx| {
                match removed {
                    Ok(()) => this.shells.list.retain(|shell| shell.id != id),
                    Err(error) => this.shells.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_path_starting_with_a_tilde_is_under_home() {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
        if let Some(home) = home {
            assert_eq!(expand("~/.ssh/id_ed25519"), std::path::Path::new(&home).join(".ssh/id_ed25519"));
        }
        assert_eq!(expand("/etc/key"), std::path::PathBuf::from("/etc/key"));
    }
}
