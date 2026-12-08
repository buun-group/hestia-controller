//! A reporter machine's link, on its page: whether it is linked and online, a one-time link code made with the reveal
//! code (the field is emptied either way), unlinking with a second press, and the SSH login form that goes through the
//! link. The daemon keeps the link and every secret; the window only shows where it stands.

use gpui::{AppContext, Context, Entity};
use hestia_core::{Resource, ResourceId};
use hestia_proto::{LinkCode, LinkStatus};

use crate::input::TextInput;
use crate::workspace::{Selection, Workspace};

/// The adapter of a machine with the monitoring install, as its connection names it.
const REPORTER_ADAPTER: &str = "reporter";
/// The local part of a machine's own resource id.
const HOST_LOCAL: &str = "host";

/// The link on the open machine's page.
#[derive(Default)]
pub struct Links {
    /// The reporter connection the state below is for.
    pub connection: Option<String>,
    /// Where its link stands, once the daemon has answered.
    pub status: Option<LinkStatus>,
    /// The reveal code field.
    pub reveal: Option<Entity<TextInput>>,
    /// The link code made, to run on the machine.
    pub code: Option<LinkCode>,
    /// True while the daemon works on a code or an unlink.
    pub busy: bool,
    /// True once Unlink was pressed once; a second press unlinks.
    pub arming: bool,
    /// The last thing that went wrong.
    pub error: Option<String>,
}

impl Workspace {
    /// The reporter connection `resource` is the machine of, when it is one.
    pub fn reporter_of(&self, resource: &Resource) -> Option<String> {
        let (connection, local) = resource.id.as_str().split_once(ResourceId::SEPARATOR)?;
        let reporter = self.connections.list.iter().any(|info| info.id == connection && info.adapter == REPORTER_ADAPTER);
        (reporter && local == HOST_LOCAL).then(|| connection.to_owned())
    }

    /// Reads the open machine's link from the daemon, when the open page is a reporter's machine. Moving to another
    /// machine starts its link afresh.
    pub fn refresh_link(&mut self, cx: &mut Context<Self>) {
        let Selection::Resource(id) = &self.selection else { return };
        let Some(connection) = self.find(id).and_then(|(_, resource)| self.reporter_of(resource)) else { return };
        if self.links.connection.as_deref() != Some(connection.as_str()) {
            self.links = Links { connection: Some(connection.clone()), reveal: self.links.reveal.take(), ..Links::default() };
        }
        if self.links.reveal.is_none() {
            self.links.reveal = Some(cx.new(|cx| TextInput::new(crate::copy::ENTER_CODE, true, cx)));
        }
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let asked = connection.clone();
            let fetched = cx.background_executor().spawn(async move { api.link_status(&asked) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.links.connection.as_deref() == Some(connection.as_str())
                    && let Ok(status) = fetched
                {
                    if status.linked {
                        this.links.code = None;
                    }
                    this.links.status = Some(status);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Makes a link code for the open machine with the typed reveal code.
    pub fn make_link_code(&mut self, cx: &mut Context<Self>) {
        let (Some(api), Some(field), Some(connection)) = (self.api.clone(), self.links.reveal.clone(), self.links.connection.clone()) else { return };
        let code = field.read(cx).text().to_owned();
        field.update(cx, TextInput::clear);
        if code.is_empty() {
            return;
        }
        self.links.busy = true;
        self.links.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { api.link_code(&connection, &code) }).await;
            let _ = this.update(cx, |this, cx| {
                this.links.busy = false;
                match made {
                    Ok(made) => this.links.code = Some(made),
                    Err(error) => this.links.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Unlinks the open machine on the second press.
    pub fn unlink_machine(&mut self, cx: &mut Context<Self>) {
        if !self.links.arming {
            self.links.arming = true;
            cx.notify();
            return;
        }
        let (Some(api), Some(connection)) = (self.api.clone(), self.links.connection.clone()) else { return };
        self.links.arming = false;
        self.links.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { api.unlink(&connection) }).await;
            let _ = this.update(cx, |this, cx| {
                this.links.busy = false;
                match done {
                    Ok(()) => this.links.status = Some(LinkStatus::default()),
                    Err(error) => this.links.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the SSH login form for `resource`, going through its link.
    pub fn open_linked_shell_form(&mut self, resource: &Resource, cx: &mut Context<Self>) {
        let Some(connection) = self.reporter_of(resource) else { return };
        self.open_shell_form(Some(resource), cx);
        if let Some(form) = &mut self.shells.form {
            form.through = Some(connection);
        }
        cx.notify();
    }
}
