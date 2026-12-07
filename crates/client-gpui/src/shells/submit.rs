//! Testing and saving the SSH login form: the request it describes, then the daemon's answer. Part of `shells.rs`.

use gpui::{AppContext, Context, Entity, Window};
use hestia_proto::{ShellLogin, ShellRequest};

use super::{Method, Stage, expand};
use crate::input::TextInput;
use crate::workspace::Workspace;

impl Workspace {
    /// The request the form describes; an error sentence when it is not ready.
    fn shell_request(&self, cx: &Context<Self>, fingerprint: Option<String>) -> Result<ShellRequest, String> {
        let form = self.shells.form.as_ref().ok_or_else(String::new)?;
        let read = |field: &Entity<TextInput>| field.read(cx).text().trim().to_owned();
        let (host, user) = (form.through.clone().unwrap_or_else(|| read(&form.host)), read(&form.user));
        let login = match form.method {
            Method::Made => ShellLogin::Made { key: form.made.as_ref().map(|made| made.key.clone()).ok_or_else(|| crate::copy::MAKE_KEY_FIRST.to_owned())? },
            Method::File => {
                let path = expand(&read(&form.key_file));
                let private = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", crate::copy::KEY_FILE_UNREADABLE))?;
                ShellLogin::Key { private }
            }
            Method::Password => ShellLogin::Password { password: form.password.read(cx).text().to_owned() },
        };
        let label = Some(read(&form.label)).filter(|label| !label.is_empty()).unwrap_or_else(|| crate::copy::login_name(&user, &host));
        Ok(ShellRequest {
            label,
            port: read(&form.port).parse().map_err(|_| crate::copy::PORT_INVALID.to_owned())?,
            host,
            user,
            login,
            fingerprint,
            resource: form.resource.clone(),
            through: form.through.clone(),
        })
    }

    fn form_failed(&mut self, error: String, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.shells.form {
            form.stage = Stage::Editing;
            form.error = Some(error);
        }
        cx.notify();
    }

    /// Asks the daemon to log in with the form, learning the machine's host key.
    pub fn test_shell_form(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let request = match self.shell_request(cx, None) {
            Ok(request) => request,
            Err(error) => return self.form_failed(error, cx),
        };
        if let Some(form) = &mut self.shells.form {
            form.stage = Stage::Testing;
            form.error = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let tested = cx.background_executor().spawn(async move { api.test_shell(&request) }).await;
            let _ = this.update(cx, |this, cx| match tested {
                Ok(found) => {
                    if let Some(form) = &mut this.shells.form {
                        form.stage = Stage::Tested(found.fingerprint);
                    }
                    cx.notify();
                }
                Err(error) => this.form_failed(error.to_string(), cx),
            });
        })
        .detach();
    }

    /// Trusts the tested host key and saves the login, then opens a terminal on it.
    pub fn save_shell_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Stage::Tested(fingerprint)) = self.shells.form.as_ref().map(|form| form.stage.clone()) else { return };
        let Some(api) = self.api.clone() else { return };
        let request = match self.shell_request(cx, Some(fingerprint)) {
            Ok(request) => request,
            Err(error) => return self.form_failed(error, cx),
        };
        if let Some(form) = &mut self.shells.form {
            form.stage = Stage::Saving;
        }
        cx.notify();
        let window_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let saved = cx.background_executor().spawn(async move { api.add_shell(&request) }).await;
            let _ = cx.update_window(window_handle, |_, window, cx| {
                let _ = this.update(cx, |this, cx| match saved {
                    Ok(info) => {
                        this.shells.list.push(info.clone());
                        this.close_shell_form(cx);
                        this.open_terminal(info, window, cx);
                    }
                    Err(error) => this.form_failed(error.to_string(), cx),
                });
            });
        })
        .detach();
    }
}
