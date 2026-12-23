//! The window's drawing. The workspace holds the state; these modules turn it into elements.

mod agents;
mod alerts;
mod approvals;
mod bell;
mod chart;
mod confirm;
mod connections;
mod contents;
mod credentials;
mod dashboard;
mod detail;
mod devices;
mod effects;
mod enroll;
mod environments;
mod fleet;
mod footer;
mod frame;
mod gateway;
mod glyphs;
mod guide;
mod import;
mod jobs;
pub(crate) mod kit;
mod link;
mod mark;
mod notify;
mod offline;
mod overview;
pub mod palette;
mod ports;
mod saved;
mod security;
mod sessions;
mod settings;
mod shells;
pub(crate) mod sidebar;
mod terminal;
mod through;
mod titlebar;
mod tree;
mod update;

use gpui::{Context, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Render, Styled, Window, actions, deferred, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::{FONT_SANS, Theme};
use crate::workspace::{Link, Selection, Workspace, theme};
use frame::Corners;
use kit::{ICON_SM, icon};

actions!(
    hestia,
    [
        /// Collapses the sidebar to its rail, or opens it.
        ToggleSidebar,
        /// Opens or closes the settings dialog.
        ToggleSettings,
        /// Closes whatever floats over the window: the settings dialog, then a confirmation.
        Dismiss,
        /// Asks the daemon for a fresh snapshot now.
        Refresh,
        /// Opens or closes the command palette.
        TogglePalette
    ]
);

/// The main pane's widest content, so lines stay readable on a wide window.
const CONTENT_MAX_WIDTH: f32 = 1120.0;
/// The startup loader's mark size.
const SPLASH_MARK: f32 = 112.0;
/// Lifts the startup loader above centre, where the eye lands first.
const SPLASH_LIFT: f32 = 44.0;
/// Paints the settings dialog over the peeking sidebar.
const SETTINGS_PRIORITY: usize = 2;
/// Paints the confirmation over everything, the peeking sidebar and the settings dialog included.
const CONFIRM_PRIORITY: usize = 3;
/// Paints the update pop-up and toasts over everything, so a toast from the settings dialog shows above it.
const TOAST_PRIORITY: usize = 4;

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let corners = Corners::of(window);
        let shown_terminal = match self.selection {
            Selection::Terminal(id) if self.terminal(id).is_some() => Some(id),
            _ => None,
        };
        let full = shown_terminal.is_some() && self.terminals.full;
        let place = if full { terminal::Place::Full } else { terminal::Place::Page };
        let main = if let Some(id) = shown_terminal {
            corners
                .round(div(), Corners::BOTTOM_RIGHT)
                .flex_1()
                .min_w_0()
                .h_full()
                .child(terminal::render(self, &theme, id, place, window, cx))
                .into_any_element()
        } else {
            self.page(&theme, corners, cx)
        };
        // A terminal in the panel sits under whatever page is shown, and stays while the person moves between pages.
        let docked = self.terminals.docked.filter(|id| shown_terminal != Some(*id)).and_then(|id| terminal::panel(self, &theme, id, window, cx));
        let main = match docked {
            Some(panel) if !full => {
                div().flex().flex_col().flex_1().min_w_0().h_full().child(div().flex().flex_1().min_h_0().child(main)).child(panel).into_any_element()
            }
            _ => main,
        };
        let window_height = f32::from(window.viewport_size().height);

        let app = corners
            .round(div(), Corners::ALL)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .key_context("Workspace")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| this.toggle_settings(cx)))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(cx.listener(|this, _: &TogglePalette, window, cx| this.toggle_palette(window, cx)))
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                if this.guide.is_some() {
                    this.close_guide(cx);
                } else if this.palette.is_some() {
                    this.close_palette(window, cx);
                } else if this.alerts.bell_open {
                    this.close_bell(cx);
                } else if this.chrome.settings_open {
                    this.dismiss_settings(cx);
                } else {
                    this.cancel(cx);
                }
            }))
            // The sidebar's edge is grabbed there, but the pointer may leave it while dragging: follow it from here.
            .when(self.chrome.resizing.is_some(), |app| {
                app.cursor_col_resize()
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.resize_to(f32::from(event.position.x), cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_resize(cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_resize(cx)))
            })
            // The panel's edge is grabbed there; follow the pointer from here too.
            .when(self.terminals.resizing, |app| {
                app.cursor_row_resize()
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| this.panel_resize_to(f32::from(event.position.y), window_height, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_panel_resize(cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_panel_resize(cx)))
            })
            .font_family(FONT_SANS)
            .text_sm()
            .text_color(theme.text_primary)
            .bg(theme.surface_body)
            .when(!full, |app| app.child(titlebar::render(self, &theme, window, cx)))
            .child(if self.splash() {
                splash(&theme, self.chrome.prefs.reduce_motion).into_any_element()
            } else if full {
                div().flex().flex_1().min_h_0().child(main).into_any_element()
            } else {
                div().flex().flex_1().min_h_0().child(sidebar::render(self, &theme, window, cx)).child(main).into_any_element()
            })
            .children(bell::render(self, window, cx).map(|backdrop| deferred(backdrop).with_priority(SETTINGS_PRIORITY)))
            .children(settings::render(self, &theme, window, cx).map(|dialog| deferred(dialog).with_priority(SETTINGS_PRIORITY)))
            .children(palette::render(self, &theme, window, cx).map(|dialog| deferred(dialog).with_priority(SETTINGS_PRIORITY)))
            .children(confirm::render(self, &theme, corners, cx).map(|dialog| deferred(dialog).with_priority(CONFIRM_PRIORITY)))
            .children(guide::render(self, &theme, corners, cx).map(|dialog| deferred(dialog).with_priority(CONFIRM_PRIORITY)))
            .children(update::render(self, &theme, cx).map(|stack| deferred(stack).with_priority(TOAST_PRIORITY)));
        frame::render(app, &theme, window)
    }
}

impl Workspace {
    /// The scrolling page every view but a terminal draws into.
    fn page(&self, theme: &Theme, corners: Corners, cx: &mut Context<Self>) -> gpui::AnyElement {
        corners
            .round(div(), Corners::BOTTOM_RIGHT)
            .id("main")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .bg(theme.surface_body)
            .child(
                div()
                    .w_full()
                    .max_w(px(CONTENT_MAX_WIDTH))
                    .mx_auto()
                    .p(px(32.0))
                    .children(self.stale(theme))
                    .children(approvals::render(self, theme, cx))
                    .child(self.main_pane(theme, cx)),
            )
            .into_any_element()
    }

    fn main_pane(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        if let Link::Offline(error) = &self.link
            && self.snapshot.providers.is_empty()
        {
            let error = error.clone();
            return offline::render(theme, self.daemon_url(), &error, &self.gateway, cx).into_any_element();
        }
        match &self.selection {
            Selection::Overview | Selection::Terminal(_) => overview::render(self, theme, cx).into_any_element(),
            Selection::Resource(id) => detail::render(self, theme, &id.clone(), cx).into_any_element(),
            Selection::Agents => agents::render(self, theme, cx).into_any_element(),
            Selection::Connections => connections::render(self, theme, cx).into_any_element(),
            Selection::Credentials => credentials::page(self, theme, cx).into_any_element(),
            Selection::Alerts => alerts::render(self, theme, cx).into_any_element(),
            Selection::Jobs => jobs::render(self, theme, cx).into_any_element(),
            Selection::Dashboards => dashboard::render(self, theme, cx).into_any_element(),
            Selection::Sessions => sessions::render(self, theme, cx).into_any_element(),
        }
    }

    /// A quiet banner while the daemon is away but its last snapshot still shows, so old numbers never pass as live.
    fn stale(&self, theme: &Theme) -> Option<impl IntoElement> {
        let Link::Offline(_) = &self.link else { return None };
        if self.snapshot.providers.is_empty() {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .mb(px(24.0))
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(10.0))
                .bg(theme.warning_bg)
                .text_color(theme.text_primary)
                .child(icon(Icon::Warning, ICON_SM, theme.warning))
                .child(div().flex_1().child(copy::STALE)),
        )
    }
}

/// The startup loader: the Hestia mark arriving and breathing, over the window's body until the daemon first answers.
fn splash(theme: &Theme, reduce_motion: bool) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(20.0))
        .pb(px(SPLASH_LIFT))
        .bg(theme.surface_body)
        .child(mark::intro("splash-mark", SPLASH_MARK, reduce_motion))
        .child(div().text_sm().text_color(theme.text_muted).child(copy::CONNECTING))
}
