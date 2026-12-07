//! The terminal's Install monitoring card: it asks first, then has the daemon install `hestia-reporter` on the
//! terminal's machine over the same login. The window never sees the reporter's key; the reveal code, when terminals
//! are locked, is sent once and the field emptied. Part of `terminal.rs`.

use gpui::{AppContext, Context, Entity};

use crate::api::ClientError;
use crate::copy;
use crate::input::TextInput;
use crate::workspace::Workspace;

/// The Install monitoring card over one terminal.
pub struct Install {
    /// The terminal it is open over.
    pub terminal: u64,
    /// Where it stands.
    pub stage: InstallStage,
    /// The reveal code field, once the daemon asked for it.
    pub code: Option<Entity<TextInput>>,
}

/// Where an install stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStage {
    /// Saying what it will do, waiting for Install.
    Asking,
    /// Terminals are locked: waiting for the code, with why the last one failed.
    Locked(Option<String>),
    /// The daemon is installing.
    Installing,
    /// It worked: the new connection's name and the install's last line.
    Done(String),
    /// It failed, and why.
    Failed(String),
}

impl Workspace {
    /// Opens the Install monitoring card over terminal `id`, or closes it.
    pub fn toggle_install(&mut self, id: u64, cx: &mut Context<Self>) {
        let open = self.terminals.install.as_ref().is_some_and(|install| install.terminal == id);
        if open && self.terminals.install.as_ref().is_some_and(|install| install.stage == InstallStage::Installing) {
            return;
        }
        self.terminals.install = (!open).then_some(Install { terminal: id, stage: InstallStage::Asking, code: None });
        self.terminals.menu = None;
        cx.notify();
    }

    /// Has the daemon install the reporter on the card's terminal's machine, with the code typed, if any.
    pub fn run_install(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let Some(install) = &mut self.terminals.install else { return };
        let terminal = install.terminal;
        let Some(login) = self.terminals.sessions.iter().find(|session| session.id == terminal).map(|session| session.shell.id.clone()) else { return };
        let code = install.code.as_ref().map(|field| field.read(cx).text().to_owned()).filter(|code| !code.is_empty());
        if let Some(field) = &install.code {
            field.update(cx, TextInput::clear);
        }
        let asked = code.is_some();
        install.stage = InstallStage::Installing;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { api.install_monitor(&login, code.as_deref()) }).await;
            let _ = this.update(cx, |this, cx| {
                let worked = answer.is_ok();
                let Some(install) = this.terminals.install.as_mut().filter(|install| install.terminal == terminal) else { return };
                install.stage = match answer {
                    Ok(done) => {
                        let last = done.output.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default().trim().to_owned();
                        InstallStage::Done(copy::monitoring_installed(&done.connection.label, &last))
                    }
                    Err(ClientError::Locked(why)) => {
                        if install.code.is_none() {
                            install.code = Some(cx.new(|cx| TextInput::new(copy::ENTER_CODE, true, cx)));
                        }
                        InstallStage::Locked(asked.then_some(why))
                    }
                    Err(error) => InstallStage::Failed(error.to_string()),
                };
                if worked {
                    this.refresh_connections(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
