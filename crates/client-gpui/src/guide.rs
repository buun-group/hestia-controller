//! The setup guide dialog's state: which device's guide is open and at which step. The words are in `copy/guides.rs`;
//! `views/guide.rs` draws it.

use gpui::Context;

use crate::workspace::Workspace;

/// An open guide.
pub struct Open {
    /// The adapter whose guide it is.
    pub adapter: String,
    /// The step shown, from zero.
    pub step: usize,
}

impl Workspace {
    /// Opens the setup guide for `adapter`, at its first step.
    pub fn open_guide(&mut self, adapter: String, cx: &mut Context<Self>) {
        self.guide = Some(Open { adapter, step: 0 });
        cx.notify();
    }

    /// Moves the open guide `by` steps, staying within it; past the last step closes it.
    pub fn move_guide(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(open) = self.guide.as_mut() else { return };
        let steps = crate::copy::guide(&open.adapter).map_or(0, |guide| guide.steps.len());
        if forward {
            if open.step + 1 >= steps {
                self.guide = None;
            } else {
                open.step += 1;
            }
        } else {
            open.step = open.step.saturating_sub(1);
        }
        cx.notify();
    }

    /// Closes the guide.
    pub fn close_guide(&mut self, cx: &mut Context<Self>) {
        self.guide = None;
        cx.notify();
    }
}
