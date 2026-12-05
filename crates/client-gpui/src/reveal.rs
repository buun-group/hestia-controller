//! Showing a kept secret: the eye on a connection or SSH login asks for the reveal code, the daemon checks it, and
//! the secret shows for a short while, then is dropped from memory. Settings sets or changes the code. The daemon
//! keeps only an HMAC of the code, counts wrong tries and audits every reveal; this file holds nothing between them.

use std::time::Duration;

use gpui::{AppContext, ClipboardItem, Context, Entity};
use hestia_proto::{REVEAL_CODE_MIN, RevealCodeRequest, RevealRequest, RevealStatus, Saved};

use crate::copy;
use crate::input::TextInput;
use crate::workspace::Workspace;

/// How long a revealed secret stays on screen.
pub const SHOWN_FOR: Duration = Duration::from_secs(30);

/// Reveal state: the code prompt, the secret on screen, and the settings form.
#[derive(Default)]
pub struct Reveal {
    /// The daemon's answer to whether a code is set, once asked.
    pub status: Option<RevealStatus>,
    /// The saved thing whose code prompt is open, with its field.
    pub asking: Option<(Saved, Entity<TextInput>)>,
    /// The secret on screen, and whose it is.
    pub shown: Option<(Saved, String)>,
    /// True while the daemon checks a code.
    pub busy: bool,
    /// Why the last reveal or code change failed.
    pub error: Option<String>,
    /// Settings: the current code (when one is set) and the new one.
    pub form: Option<(Entity<TextInput>, Entity<TextInput>)>,
    /// Settings: what the last save did.
    pub saved: Option<Result<(), String>>,
    /// Settings: whether terminals ask for the code, once asked.
    pub terminal_locked: Option<bool>,
    /// Settings: the code field that turns the terminal lock over.
    pub lock_field: Option<Entity<TextInput>>,
    /// Settings: why the last lock change failed.
    pub lock_error: Option<String>,
    /// Counts reveals, so a late auto-hide never hides a newer one.
    generation: u64,
}

impl Workspace {
    /// Asks the daemon whether a code is set; opens the settings form.
    pub fn load_reveal(&mut self, cx: &mut Context<Self>) {
        if self.reveal.form.is_none() {
            let current = cx.new(|cx| TextInput::new(copy::CURRENT_CODE, true, cx));
            let new = cx.new(|cx| TextInput::new(copy::CODE_PLACEHOLDER, true, cx));
            self.reveal.form = Some((current, new));
        }
        self.reveal.saved = None;
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let status = cx.background_executor().spawn(async move { api.reveal_status() }).await;
            let _ = this.update(cx, |this, cx| {
                this.reveal.status = status.ok();
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the code prompt for `target`, or closes it (and hides its secret) when it is open.
    pub fn toggle_reveal(&mut self, target: Saved, cx: &mut Context<Self>) {
        let open =
            self.reveal.asking.as_ref().is_some_and(|(asking, _)| *asking == target) || self.reveal.shown.as_ref().is_some_and(|(shown, _)| *shown == target);
        self.reveal.shown = None;
        self.reveal.error = None;
        self.reveal.asking = if open { None } else { Some((target, cx.new(|cx| TextInput::new(copy::ENTER_CODE, true, cx)))) };
        if !open && self.reveal.status.is_none() {
            self.load_reveal(cx);
        }
        cx.notify();
    }

    /// Sends the typed code; on success shows the secret and starts its timer. The field is emptied either way.
    pub fn submit_reveal(&mut self, cx: &mut Context<Self>) {
        let Some((target, field)) = self.reveal.asking.clone() else { return };
        let Some(api) = self.api.clone() else { return };
        let code = field.read(cx).text().to_owned();
        field.update(cx, TextInput::clear);
        if code.is_empty() {
            return;
        }
        self.reveal.busy = true;
        self.reveal.error = None;
        cx.notify();
        let request = RevealRequest { code, target: target.clone() };
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { api.reveal_secret(&request) }).await;
            let generation = this
                .update(cx, |this, cx| {
                    this.reveal.busy = false;
                    let shown = match answer {
                        Ok(secret) => {
                            this.reveal.asking = None;
                            this.reveal.shown = Some((target, secret));
                            this.reveal.generation += 1;
                            Some(this.reveal.generation)
                        }
                        Err(error) => {
                            this.reveal.error = Some(error.to_string());
                            None
                        }
                    };
                    cx.notify();
                    shown
                })
                .ok()
                .flatten();
            let Some(generation) = generation else { return };
            cx.background_executor().timer(SHOWN_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this.reveal.generation == generation {
                    this.reveal.shown = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Hides the secret on screen and drops it.
    pub fn hide_secret(&mut self, cx: &mut Context<Self>) {
        self.reveal.shown = None;
        cx.notify();
    }

    /// Copies the secret on screen to the clipboard.
    pub fn copy_secret(&mut self, cx: &mut Context<Self>) {
        if let Some((_, secret)) = &self.reveal.shown {
            cx.write_to_clipboard(ClipboardItem::new_string(secret.clone()));
        }
    }

    /// Sets the code, or changes it with the current one. Both fields are emptied.
    pub fn save_reveal_code(&mut self, cx: &mut Context<Self>) {
        let (Some(api), Some((current, new))) = (self.api.clone(), self.reveal.form.clone()) else { return };
        let code = new.read(cx).text().to_owned();
        let current_code = current.read(cx).text().to_owned();
        if code.chars().count() < REVEAL_CODE_MIN {
            self.reveal.saved = Some(Err(copy::CODE_TOO_SHORT.to_owned()));
            cx.notify();
            return;
        }
        new.update(cx, TextInput::clear);
        current.update(cx, TextInput::clear);
        let set = self.reveal.status.as_ref().is_some_and(|status| status.set);
        let request = RevealCodeRequest { code, current: set.then_some(current_code) };
        cx.spawn(async move |this, cx| {
            let saved = cx.background_executor().spawn(async move { api.set_reveal_code(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                this.reveal.saved = Some(saved.map_err(|error| error.to_string()));
                if matches!(this.reveal.saved, Some(Ok(()))) {
                    this.reveal.status = Some(RevealStatus { set: true, locked_seconds: None });
                }
                cx.notify();
            });
        })
        .detach();
    }
}
