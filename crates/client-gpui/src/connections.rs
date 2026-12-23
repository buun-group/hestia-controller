//! Connections, as the window holds them: the devices the daemon talks to, and the form that adds one. The form's key
//! goes to the daemon on test and add, then the field is emptied; the client never keeps it. Every call runs on the
//! background executor through `api.rs`.

use gpui::{AppContext, Context, Entity};
use hestia_proto::{AdapterSpec, ConnectionInfo, ConnectionRequest, TestResponse};

use crate::api::ClientError;
use crate::input::TextInput;
use crate::workspace::{Selection, Workspace};

/// Characters in a SHA-256 fingerprint written as colon-separated hex.
const FINGERPRINT_LEN: usize = 95;
/// What a changed-certificate error says before the fingerprint the device showed.
const SHOWN: &str = "shown ";

/// Where the add form stands.
pub enum Stage {
    /// Being filled in.
    Editing,
    /// The daemon is trying it.
    Testing,
    /// The test reached the device: what it found and the certificate to trust.
    Tested(TestResponse),
    /// The daemon is adding it.
    Adding,
}

/// The add form for one adapter.
pub struct Form {
    /// The adapter and the words for its fields.
    pub adapter: AdapterSpec,
    /// The connection's name.
    pub name: Entity<TextInput>,
    /// The device's address.
    pub url: Entity<TextInput>,
    /// The account, when the adapter takes one.
    pub account: Entity<TextInput>,
    /// The key, masked.
    pub secret: Entity<TextInput>,
    /// Where it stands.
    pub stage: Stage,
    /// The last thing that went wrong.
    pub error: Option<String>,
    /// The saved SSH login to reach the device through; none to connect straight to it.
    pub via: Option<String>,
    /// The saved credential whose key the daemon fills in; none when the key is typed.
    pub credential: Option<String>,
    /// The reveal code field, once the daemon asked for the code: a saved key was not used at this address before.
    pub code: Option<Entity<TextInput>>,
}

impl Form {
    /// Goes back to editing with why, and a field for the reveal code when the daemon asked for it.
    fn refused(&mut self, error: &ClientError, cx: &mut Context<Workspace>) {
        self.stage = Stage::Editing;
        self.code = matches!(error, ClientError::Locked(_)).then(|| cx.new(|cx| TextInput::new(crate::copy::ENTER_CODE, true, cx)));
        self.error = Some(error.to_string());
    }
}

/// The connections page's state.
#[derive(Default)]
pub struct Connections {
    /// True once the first fetch has answered, so the view shows skeletons until then.
    pub loaded: bool,
    /// Every connection, config first.
    pub list: Vec<ConnectionInfo>,
    /// What the app can connect.
    pub adapters: Vec<AdapterSpec>,
    /// The add form, while open.
    pub form: Option<Form>,
    /// The connection whose Remove was pressed once; a second press removes.
    pub arming: Option<String>,
    /// The connection whose new certificate's Trust was pressed once.
    pub trusting: Option<String>,
    /// The last thing that went wrong on the page.
    pub error: Option<String>,
    /// The daemon's reporter port, when it listens for reporters.
    pub reporter: Option<hestia_proto::ReporterEndpoint>,
    /// True when reporters reach the daemon through the gateway (it has the client token), so no port is needed.
    pub through_gateway: bool,
    /// The manifest path field, for systems without a file picker; made when the page first opens.
    pub manifest_path: Option<Entity<TextInput>>,
}

/// The fingerprint a changed-certificate error says the device showed.
pub fn shown_fingerprint(error: &str) -> Option<String> {
    let after = error.split(SHOWN).nth(1)?;
    let fingerprint: String = after.chars().take_while(|c| c.is_ascii_hexdigit() || *c == ':').collect();
    (fingerprint.len() == FINGERPRINT_LEN).then_some(fingerprint)
}

impl Workspace {
    /// Shows the connections page and fetches what it lists.
    pub fn select_connections(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection::Connections;
        self.notice = None;
        if self.connections.manifest_path.is_none() {
            self.connections.manifest_path = Some(cx.new(|cx| TextInput::new(crate::copy::IMPORT_PATH_PLACEHOLDER, false, cx)));
        }
        self.refresh_connections(cx);
        self.refresh_shells(cx);
        self.refresh_credentials(cx);
    }

    /// Fetches the connections and adapters again, such as after an import added some.
    pub fn refresh_connections(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move {
                    let gateway = api.gateway_status().is_ok_and(|status| status.reporters);
                    Ok::<_, crate::api::ClientError>((api.adapters()?, api.connections()?, gateway))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.connections.loaded = true;
                match fetched {
                    Ok((adapters, answer, gateway)) => {
                        this.connections.adapters = adapters;
                        this.connections.list = answer.connections;
                        this.connections.reporter = answer.reporter;
                        this.connections.through_gateway = gateway;
                        this.connections.error = None;
                    }
                    Err(error) => this.connections.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the add form for `adapter`.
    pub fn open_form(&mut self, adapter: AdapterSpec, cx: &mut Context<Self>) {
        let name = cx.new(|cx| TextInput::new(adapter.label.clone(), false, cx));
        let url = cx.new(|cx| TextInput::new(adapter.url_example.clone(), false, cx));
        let account = cx.new(|cx| TextInput::new(adapter.account_example.clone().unwrap_or_default(), false, cx));
        let secret = cx.new(|cx| TextInput::new(crate::copy::SECRET_PLACEHOLDER, true, cx));
        self.connections.form = Some(Form { adapter, name, url, account, secret, stage: Stage::Editing, error: None, via: None, credential: None, code: None });
        cx.notify();
    }

    /// Closes the add form, emptying its key.
    pub fn close_form(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = self.connections.form.take() {
            form.secret.update(cx, TextInput::clear);
        }
        cx.notify();
    }

    fn form_request(&self, cx: &Context<Self>, fingerprint: Option<String>) -> Option<ConnectionRequest> {
        let form = self.connections.form.as_ref()?;
        let read = |field: &Entity<TextInput>| field.read(cx).text().trim().to_owned();
        let name = read(&form.name);
        let account = read(&form.account);
        Some(ConnectionRequest {
            adapter: form.adapter.id.clone(),
            label: if name.is_empty() { form.adapter.label.clone() } else { name },
            url: read(&form.url),
            account: (form.adapter.account.is_some() && !account.is_empty()).then_some(account),
            secret: form.secret.read(cx).text().to_owned(),
            fingerprint,
            via: form.via.clone(),
            credential: form.credential.clone(),
            code: form.code.as_ref().map(read).filter(|code| !code.is_empty()),
        })
    }

    /// Picks the SSH login the form's device is reached through; none for straight to it. A new route needs a new test.
    pub fn choose_through(&mut self, via: Option<String>, cx: &mut Context<Self>) {
        if let Some(form) = self.connections.form.as_mut() {
            form.via = via;
            form.stage = Stage::Editing;
        }
        cx.notify();
    }

    /// Has the daemon read the certificate or host key the form's device shows. The key is not sent to the device until
    /// the person trusts it ([`Self::add_form`]).
    pub fn test_form(&mut self, cx: &mut Context<Self>) {
        let (Some(api), Some(request)) = (self.api.clone(), self.form_request(cx, None)) else { return };
        if let Some(form) = &mut self.connections.form {
            form.stage = Stage::Testing;
            form.error = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let tested = cx.background_executor().spawn(async move { api.test_connection(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = &mut this.connections.form {
                    match tested {
                        Ok(found) => {
                            form.code = None;
                            form.stage = Stage::Tested(found);
                        }
                        Err(error) => form.refused(&error, cx),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Trusts the tested certificate and adds the connection. The key field is emptied once the daemon has it.
    pub fn add_form(&mut self, cx: &mut Context<Self>) {
        let fingerprint = match self.connections.form.as_ref().map(|form| &form.stage) {
            Some(Stage::Tested(found)) => found.fingerprint.clone(),
            _ => return,
        };
        let (Some(api), Some(request)) = (self.api.clone(), self.form_request(cx, fingerprint)) else { return };
        if let Some(form) = &mut self.connections.form {
            form.stage = Stage::Adding;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let added = cx.background_executor().spawn(async move { api.add_connection(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                match added {
                    Ok(info) => {
                        this.connections.list.push(info);
                        this.close_form(cx);
                        this.refresh(cx);
                    }
                    Err(error) => {
                        if let Some(form) = &mut this.connections.form {
                            form.refused(&error, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Removes a connection added in the app, on the second press.
    pub fn remove_connection(&mut self, id: String, cx: &mut Context<Self>) {
        if self.connections.arming.as_ref() != Some(&id) {
            self.connections.arming = Some(id);
            cx.notify();
            return;
        }
        self.connections.arming = None;
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let target = id.clone();
            let removed = cx.background_executor().spawn(async move { api.remove_connection(&target) }).await;
            let _ = this.update(cx, |this, cx| {
                match removed {
                    Ok(()) => this.connections.list.retain(|info| info.id != id),
                    Err(error) => this.connections.error = Some(error.to_string()),
                }
                this.refresh(cx);
            });
        })
        .detach();
    }

    /// Pins the certificate a renewed device now shows, on the second press.
    pub fn trust_new(&mut self, id: String, fingerprint: String, cx: &mut Context<Self>) {
        if self.connections.trusting.as_ref() != Some(&id) {
            self.connections.trusting = Some(id);
            cx.notify();
            return;
        }
        self.connections.trusting = None;
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let trusted = cx.background_executor().spawn(async move { api.trust_connection(&id, &fingerprint) }).await;
            let _ = this.update(cx, |this, cx| {
                match trusted {
                    Ok(info) => {
                        if let Some(kept) = this.connections.list.iter_mut().find(|kept| kept.id == info.id) {
                            *kept = info;
                        }
                    }
                    Err(error) => this.connections.error = Some(error.to_string()),
                }
                this.refresh(cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shown_fingerprint_is_read_from_a_changed_certificate_error() {
        let shown = ["AB"; 32].join(":");
        let error = format!("lab did not answer: the device's certificate changed. Trusted {}, shown {shown}. If you renewed it", ["CD"; 32].join(":"));
        assert_eq!(shown_fingerprint(&error), Some(shown));
        assert_eq!(shown_fingerprint("lab did not answer: timed out"), None);
    }
}
