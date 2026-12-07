//! The terminal lock's prompt and quick commands. A locked terminal waits for the reveal code, sends it once with the
//! open, and empties the field. Quick commands come from the daemon; picking one types its line into the terminal
//! without Enter, so the person reads it before it runs. Part of `terminal.rs`.

use gpui::{AppContext, Context, Window};
use hestia_proto::{QuickRequest, TerminalLockRequest};

use super::{QuickForm, Stage};
use crate::copy;
use crate::input::TextInput;
use crate::workspace::Workspace;

impl Workspace {
    /// Sends the code typed into locked terminal `id`, and opens it with that code.
    pub fn unlock_terminal(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(field) = self.terminal(id).and_then(|session| session.code.clone()) else { return };
        let code = field.read(cx).text().to_owned();
        field.update(cx, TextInput::clear);
        if code.is_empty() {
            return;
        }
        if let Some(session) = self.terminal_mut(id) {
            session.stage = Stage::Waiting;
        }
        self.connect_terminal(id, Some(code), cx);
    }

    /// Opens or closes terminal `id`'s quick command menu, loading the commands the first time.
    pub fn toggle_quick_menu(&mut self, id: u64, cx: &mut Context<Self>) {
        let open = self.terminals.menu == Some(id);
        self.terminals.menu = if open { None } else { Some(id) };
        self.terminals.quick_error = None;
        if !open {
            self.load_quick(cx);
        }
        cx.notify();
    }

    /// Asks the daemon for the quick commands.
    pub fn load_quick(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { api.quick_commands() }).await;
            let _ = this.update(cx, |this, cx| {
                match found {
                    Ok(commands) => this.terminals.quick = commands,
                    Err(error) => this.terminals.quick_error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Types quick command `command` into terminal `id`, without Enter, and gives the terminal the keyboard.
    pub fn insert_quick(&mut self, id: u64, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_paste(id, command, cx);
        self.terminals.menu = None;
        if let Some(session) = self.terminal(id) {
            window.focus(&session.focus, cx);
        }
        cx.notify();
    }

    /// Shows the menu's tab `group`: none for the owner's own commands, else a built-in set.
    pub fn choose_quick_group(&mut self, group: Option<usize>, cx: &mut Context<Self>) {
        self.terminals.group = group;
        cx.notify();
    }

    /// Opens the new quick command form, or closes it.
    pub fn toggle_quick_form(&mut self, cx: &mut Context<Self>) {
        self.terminals.form = match self.terminals.form {
            Some(_) => None,
            None => Some(QuickForm {
                label: cx.new(|cx| TextInput::new(copy::QUICK_NAME, false, cx)),
                command: cx.new(|cx| TextInput::new(copy::QUICK_COMMAND, false, cx)),
                icon: None,
            }),
        };
        self.terminals.quick_error = None;
        cx.notify();
    }

    /// Chooses the new quick command's icon.
    pub fn choose_quick_icon(&mut self, icon: Option<String>, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.terminals.form {
            form.icon = icon;
        }
        cx.notify();
    }

    /// Keeps the new quick command.
    pub fn save_quick(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &self.terminals.form else { return };
        let Some(api) = self.api.clone() else { return };
        let request = QuickRequest { label: form.label.read(cx).text().to_owned(), command: form.command.read(cx).text().to_owned(), icon: form.icon.clone() };
        cx.spawn(async move |this, cx| {
            let kept = cx.background_executor().spawn(async move { api.add_quick(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                match kept {
                    Ok(command) => {
                        this.terminals.quick.push(command);
                        this.terminals.form = None;
                        this.terminals.quick_error = None;
                    }
                    Err(error) => this.terminals.quick_error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Forgets quick command `id`.
    pub fn forget_quick(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let gone_id = id.clone();
            let gone = cx.background_executor().spawn(async move { api.remove_quick(&gone_id) }).await;
            let _ = this.update(cx, |this, cx| {
                match gone {
                    Ok(()) => this.terminals.quick.retain(|command| command.id != id),
                    Err(error) => this.terminals.quick_error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Settings: asks the daemon whether terminals are locked.
    pub fn load_terminal_lock(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        if self.reveal.lock_field.is_none() {
            self.reveal.lock_field = Some(cx.new(|cx| TextInput::new(copy::ENTER_CODE, true, cx)));
        }
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { api.terminal_lock() }).await;
            let _ = this.update(cx, |this, cx| {
                this.reveal.terminal_locked = found.ok().map(|lock| lock.locked);
                cx.notify();
            });
        })
        .detach();
    }

    /// Settings: turns the terminal lock over, with the code typed. The field is emptied either way.
    pub fn flip_terminal_lock(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.reveal.lock_field.clone() else { return };
        let Some(api) = self.api.clone() else { return };
        let code = field.read(cx).text().to_owned();
        field.update(cx, TextInput::clear);
        let request = TerminalLockRequest { locked: !self.reveal.terminal_locked.unwrap_or(false), code };
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { api.set_terminal_lock(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(lock) => {
                        this.reveal.terminal_locked = Some(lock.locked);
                        this.reveal.lock_error = None;
                    }
                    Err(error) => this.reveal.lock_error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
