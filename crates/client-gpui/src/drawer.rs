//! The sidebar as a drawer the person shapes: its width, dragged from its edge and kept; pinning it open or folding
//! it to the rail; and folding every group shut or open at once. The sidebar view draws these; `chrome.rs` keeps them.

use gpui::{Context, Window};

use crate::workspace::Workspace;

/// The open sidebar's width when the person never dragged it, as `--sidebar-width`.
pub const DEFAULT_WIDTH: f32 = 256.0;
/// The narrowest and widest the sidebar can be dragged to.
const MIN_WIDTH: f32 = 200.0;
const MAX_WIDTH: f32 = 440.0;

/// A dragged width, kept between the bounds.
#[must_use]
pub fn clamp(width: f32) -> f32 {
    width.clamp(MIN_WIDTH, MAX_WIDTH)
}

/// How the sidebar's pin button reads now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    /// Collapsed and peeking: pinning keeps it open.
    Keep,
    /// Open: folding sends it to the rail.
    Fold,
}

impl Workspace {
    /// The open sidebar's width: the dragged one, or the default.
    #[must_use]
    pub fn sidebar_width(&self) -> f32 {
        self.chrome.prefs.sidebar_width.map_or(DEFAULT_WIDTH, |width| clamp(f32::from(width)))
    }

    /// The pin button's meaning now, or none while the sidebar is a rail or a narrow window forces it shut.
    #[must_use]
    pub fn pin(&self, window: &Window) -> Option<Pin> {
        if crate::chrome::forced_shut(window) {
            return None;
        }
        match (self.chrome.prefs.sidebar_collapsed, self.chrome.peek) {
            (true, true) => Some(Pin::Keep),
            (true, false) => None,
            (false, _) => Some(Pin::Fold),
        }
    }

    /// Starts dragging the sidebar's edge from pointer position `x`.
    pub fn start_resize(&mut self, x: f32, cx: &mut Context<Self>) {
        self.chrome.resizing = Some((x, self.sidebar_width()));
        cx.notify();
    }

    /// Follows the drag to pointer position `x`.
    pub fn resize_to(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some((from, width)) = self.chrome.resizing else { return };
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "the width is clamped to a few hundred pixels")]
        let next = clamp(width + x - from).round() as u16;
        if self.chrome.prefs.sidebar_width != Some(next) {
            self.chrome.prefs.sidebar_width = Some(next);
            cx.notify();
        }
    }

    /// Ends the drag and keeps the width.
    pub fn end_resize(&mut self, cx: &mut Context<Self>) {
        if self.chrome.resizing.take().is_some() {
            self.save_prefs(cx);
        }
    }

    /// Puts the sidebar back to its default width, as a double click on its edge does.
    pub fn reset_sidebar_width(&mut self, cx: &mut Context<Self>) {
        self.chrome.prefs.sidebar_width = None;
        self.save_prefs(cx);
    }

    /// True when any provider or resource is folded shut, so the sidebar offers to unfold them all.
    #[must_use]
    pub fn any_folded(&self) -> bool {
        !self.chrome.prefs.folded.is_empty()
    }

    /// Folds every provider and every resource with children shut.
    pub fn fold_all(&mut self, cx: &mut Context<Self>) {
        let mut folded = std::mem::take(&mut self.chrome.prefs.folded);
        for provider in &self.snapshot.providers {
            folded.insert(provider.info.id.clone());
            for resource in &provider.resources {
                if let Some(parent) = &resource.parent {
                    folded.insert(parent.to_string());
                }
            }
        }
        self.chrome.prefs.folded = folded;
        self.save_prefs(cx);
    }

    /// Unfolds every provider and resource.
    pub fn unfold_all(&mut self, cx: &mut Context<Self>) {
        self.chrome.prefs.folded.clear();
        self.save_prefs(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_width_stays_in_bounds() {
        assert!((clamp(50.0) - MIN_WIDTH).abs() < f32::EPSILON);
        assert!((clamp(900.0) - MAX_WIDTH).abs() < f32::EPSILON);
        assert!((clamp(300.0) - 300.0).abs() < f32::EPSILON);
    }
}
