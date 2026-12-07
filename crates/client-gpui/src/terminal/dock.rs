//! Where a terminal sits: a page of its own, the whole screen, or a panel at the foot of the window that stays open
//! while the person moves between pages. The panel folds down to a bar, and its top edge drags it taller or shorter.
//! Part of `terminal.rs`.

use gpui::{Context, Window};

use super::Terminals;
use crate::workspace::{Selection, Workspace};

/// The panel's height before the person drags it.
pub const PANEL_HEIGHT: f32 = 320.0;
/// The shortest the panel drags to.
const PANEL_MIN: f32 = 140.0;
/// The room the panel always leaves above it, for the page.
const PAGE_ROOM: f32 = 180.0;

impl Default for Terminals {
    fn default() -> Self {
        Self {
            sessions: Vec::new(),
            full: false,
            docked: None,
            collapsed: false,
            height: PANEL_HEIGHT,
            resizing: false,
            back: None,
            quick: Vec::new(),
            menu: None,
            group: None,
            form: None,
            quick_error: None,
            install: None,
            next: 0,
        }
    }
}

impl Workspace {
    /// Moves terminal `id` to the panel at the foot of the window, and gives the main pane back to the page before.
    pub fn dock_terminal(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal(id).is_none() {
            return;
        }
        if self.terminals.full {
            self.toggle_terminal_full(window, cx);
        }
        self.terminals.docked = Some(id);
        self.terminals.collapsed = false;
        if self.selection == Selection::Terminal(id) {
            self.selection = self.terminals.back.take().unwrap_or(Selection::Overview);
        }
        if let Some(session) = self.terminal(id) {
            window.focus(&session.focus, cx);
        }
        cx.notify();
    }

    /// Folds the panel down to its bar, or opens it again.
    pub fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.terminals.collapsed = !self.terminals.collapsed;
        if !self.terminals.collapsed
            && let Some(session) = self.terminals.docked.and_then(|id| self.terminal(id))
        {
            window.focus(&session.focus, cx);
        }
        cx.notify();
    }

    /// Starts dragging the panel's top edge.
    pub fn start_panel_resize(&mut self, cx: &mut Context<Self>) {
        self.terminals.resizing = true;
        cx.notify();
    }

    /// Follows the pointer at height `y` in a window `window_height` tall.
    pub fn panel_resize_to(&mut self, y: f32, window_height: f32, cx: &mut Context<Self>) {
        let most = (window_height - PAGE_ROOM).max(PANEL_MIN);
        self.terminals.height = (window_height - y).clamp(PANEL_MIN, most);
        cx.notify();
    }

    /// Puts the panel back to its default height, for a double click on its edge.
    pub fn reset_panel_height(&mut self, cx: &mut Context<Self>) {
        self.terminals.height = PANEL_HEIGHT;
        cx.notify();
    }

    /// Ends the drag.
    pub fn end_panel_resize(&mut self, cx: &mut Context<Self>) {
        self.terminals.resizing = false;
        cx.notify();
    }
}
