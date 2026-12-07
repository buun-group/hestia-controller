//! Renaming a connection from the sidebar: a double click on its name turns the name into a field, Enter saves it on
//! the daemon, Escape or clicking away keeps the old one. Only connections added in the app can be renamed; the
//! daemon says so for one from `config.toml`.

use gpui::{AppContext, Context, Entity, Window};

use crate::input::TextInput;
use crate::updater::Toast;
use crate::workspace::Workspace;

/// A name being edited.
pub struct Renaming {
    /// The connection's id.
    pub id: String,
    /// The field, holding the name so far.
    pub input: Entity<TextInput>,
}

impl Workspace {
    /// Turns connection `id`'s name, now `label`, into a field with the name selected.
    pub fn start_rename(&mut self, id: String, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| TextInput::new(crate::copy::RENAME_PLACEHOLDER, false, cx).with_text(label).compact());
        input.update(cx, TextInput::select_all);
        let focus = input.read(cx).focus.clone();
        window.focus(&focus, cx);
        self.renaming = Some(Renaming { id, input });
        cx.notify();
    }

    /// Leaves the name as it was.
    pub fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            cx.notify();
        }
    }

    /// Saves the name typed, when it changed.
    pub fn finish_rename(&mut self, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.take() else { return };
        cx.notify();
        let label = renaming.input.read(cx).text().trim().to_owned();
        let unchanged = self.snapshot.providers.iter().any(|provider| provider.info.id == renaming.id && provider.info.label == label);
        let Some(api) = self.api.clone() else { return };
        if label.is_empty() || unchanged {
            return;
        }
        let id = renaming.id;
        cx.spawn(async move |this, cx| {
            let renamed = cx.background_executor().spawn(async move { api.rename_connection(&id, &label) }).await;
            let _ = this.update(cx, |this, cx| match renamed {
                Ok(info) => {
                    // Show the new name now; the next snapshot carries it too.
                    for provider in this.snapshot.providers.iter_mut().filter(|provider| provider.info.id == info.id) {
                        provider.info.label.clone_from(&info.label);
                    }
                    cx.notify();
                }
                Err(error) => this.toast(Toast { text: crate::copy::RENAME_FAILED.to_owned(), detail: Some(error.to_string()), ok: false }, cx),
            });
        })
        .detach();
    }
}
