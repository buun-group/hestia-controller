//! Saved credentials in the window: the list, the form that keeps one, and the add form's choice of one. The key typed
//! here goes to the daemon once and the field empties; a connection that uses a credential sends only its id.

use gpui::{AppContext, Context, Entity};
use hestia_proto::{CredentialInfo, CredentialRequest};

use crate::connections::Stage;
use crate::copy;
use crate::input::TextInput;
use crate::workspace::Workspace;

/// What the window knows of saved credentials.
#[derive(Default)]
pub struct Credentials {
    /// True once the first fetch has answered, so the view shows skeletons until then.
    pub loaded: bool,
    /// Every saved credential, without keys.
    pub list: Vec<CredentialInfo>,
    /// The form that keeps a new one, while open.
    pub form: Option<CredentialForm>,
}

/// The form that keeps a credential.
pub struct CredentialForm {
    /// Its name.
    pub label: Entity<TextInput>,
    /// The user or account.
    pub user: Entity<TextInput>,
    /// The key or password, emptied once the daemon answers.
    pub secret: Entity<TextInput>,
    /// True while the daemon keeps it.
    pub saving: bool,
    /// Why the last save failed.
    pub error: Option<String>,
}

impl Workspace {
    /// Shows the credentials page and fetches what it lists.
    pub fn select_credentials(&mut self, cx: &mut Context<Self>) {
        self.selection = crate::workspace::Selection::Credentials;
        self.notice = None;
        self.refresh_credentials(cx);
    }

    /// Fetches the saved credentials again.
    pub fn refresh_credentials(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let fetched = cx.background_executor().spawn(async move { api.credentials() }).await;
            let _ = this.update(cx, |this, cx| {
                this.credentials.loaded = true;
                if let Ok(list) = fetched {
                    this.credentials.list = list;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the form that keeps a credential.
    pub fn open_credential_form(&mut self, cx: &mut Context<Self>) {
        let label = cx.new(|cx| TextInput::new(copy::CREDENTIAL_NAME_PLACEHOLDER, false, cx));
        let user = cx.new(|cx| TextInput::new(copy::CREDENTIAL_USER_PLACEHOLDER, false, cx));
        let secret = cx.new(|cx| TextInput::new(copy::SECRET_PLACEHOLDER, true, cx));
        self.credentials.form = Some(CredentialForm { label, user, secret, saving: false, error: None });
        cx.notify();
    }

    /// Closes the form, dropping what was typed.
    pub fn close_credential_form(&mut self, cx: &mut Context<Self>) {
        self.credentials.form = None;
        cx.notify();
    }

    /// Sends the form to the daemon, which seals the key; the form closes when it answers.
    pub fn save_credential(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let Some(form) = self.credentials.form.as_mut() else { return };
        if form.saving {
            return;
        }
        let read = |field: &Entity<TextInput>| field.read(cx).text().trim().to_owned();
        let user = read(&form.user);
        let request = CredentialRequest { label: read(&form.label), user: (!user.is_empty()).then_some(user), secret: form.secret.read(cx).text().to_owned() };
        form.saving = true;
        form.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let saved = cx.background_executor().spawn(async move { api.add_credential(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                match saved {
                    Ok(info) => {
                        this.credentials.list.push(info);
                        this.credentials.form = None;
                    }
                    Err(error) => {
                        if let Some(form) = this.credentials.form.as_mut() {
                            form.saving = false;
                            form.error = Some(error.to_string());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Forgets a credential and its key. Connections added with it keep their own copy.
    pub fn remove_credential(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let gone = id.clone();
            let removed = cx.background_executor().spawn(async move { api.remove_credential(&gone) }).await;
            let _ = this.update(cx, |this, cx| {
                if removed.is_ok() {
                    this.credentials.list.retain(|info| info.id != id);
                    if let Some(form) = this.connections.form.as_mut()
                        && form.credential.as_deref() == Some(id.as_str())
                    {
                        form.credential = None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Picks the saved credential the add form uses, filling its account with the credential's user; none to type
    /// them. A new credential needs a new test.
    pub fn choose_credential(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let user = id.as_deref().and_then(|id| self.credentials.list.iter().find(|info| info.id == id)).and_then(|info| info.user.clone());
        let Some(form) = self.connections.form.as_mut() else { return };
        if let Some(user) = user {
            form.account.update(cx, |input, cx| input.set_text(&user, cx));
        }
        form.secret.update(cx, TextInput::clear);
        form.credential = id;
        form.stage = Stage::Editing;
        cx.notify();
    }
}
