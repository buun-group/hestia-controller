//! Settings, as buun-mail shows them: a dialog over the dimmed window, its sections down the left (General,
//! Notifications, Updates, Security) and the chosen one on the right under its title and a close button. The cog in the title bar (or Ctrl+, /
//! Cmd+,) opens it; the close button, a click on the dimmed window or Escape closes it.

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::assets::Icon;
use crate::chrome::Section;
use crate::copy;
use crate::theme::{Theme, ThemePreference};
use crate::updater::Channel;
use crate::views::connections::{field, problem};
use crate::views::frame::Corners;
use crate::views::kit::{ICON_SM, button_primary, button_quiet, icon, icon_button, pill, switch, tip};
use crate::workspace::Workspace;

/// The dialog's size, shrunk to fit a small window.
const WIDTH: f32 = 760.0;
const HEIGHT: f32 = 520.0;
/// The side list's width.
const NAV_WIDTH: f32 = 200.0;
/// Room kept between the dialog and the window's edge.
const MARGIN: f32 = 48.0;
/// The dialog's corner radius.
const RADIUS: f32 = 14.0;
/// A segmented choice's width.
const SEGMENTED_WIDTH: f32 = 220.0;

/// The dialog over the window, when open.
pub fn render(workspace: &Workspace, theme: &Theme, window: &Window, cx: &mut Context<Workspace>) -> Option<impl IntoElement> {
    if !workspace.chrome.settings_open {
        return None;
    }
    let viewport = window.viewport_size();
    let width = px(WIDTH).min(viewport.width - px(MARGIN));
    let height = px(HEIGHT).min(viewport.height - px(MARGIN));
    let section = workspace.chrome.section;
    let body = match section {
        Section::General => general(workspace, theme, cx).into_any_element(),
        Section::Notifications => super::notify::render(workspace, theme, cx).into_any_element(),
        Section::Updates => updates(workspace, theme, cx).into_any_element(),
        Section::Security => div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(reveal_code(workspace, theme, cx))
            .child(divider(theme))
            .child(terminal_lock(workspace, theme, cx))
            .into_any_element(),
        Section::Agents => super::fleet::render(workspace, theme, cx).into_any_element(),
        Section::Remote => super::gateway::render(workspace, theme, cx).into_any_element(),
    };
    let dialog = div()
        .id("settings")
        .occlude()
        .w(width)
        .h(height)
        .flex()
        .overflow_hidden()
        .rounded(px(RADIUS))
        .bg(theme.surface_card)
        .border_1()
        .border_color(theme.border_faint)
        .shadow(theme.shadow_dialog())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(nav(section, theme, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(56.0))
                        .px(px(24.0))
                        .border_b_1()
                        .border_color(theme.border_faint)
                        .child(div().flex_1().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(section_name(section)))
                        .child(
                            icon_button(theme, "settings-close", Icon::Close)
                                .tooltip(tip(copy::CLOSE))
                                .on_click(cx.listener(|this, _, _, cx| this.dismiss_settings(cx))),
                        ),
                )
                .child(div().id("settings-body").flex_1().min_h_0().overflow_y_scroll().p(px(24.0)).child(body)),
        );
    Some(
        Corners::of(window)
            .round(div(), Corners::ALL)
            .id("settings-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.surface_overlay)
            .on_click(cx.listener(|this, _, _, cx| this.dismiss_settings(cx)))
            .child(dialog),
    )
}

/// The sections down the left.
fn nav(chosen: Section, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let hover = theme.alpha_6;
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(NAV_WIDTH))
        .gap(px(2.0))
        .p(px(12.0))
        // GPUI clips no child to its parent's rounding, so the list rounds its own outer corners.
        .rounded_tl(px(RADIUS))
        .rounded_bl(px(RADIUS))
        .bg(theme.surface_sunken)
        .border_r_1()
        .border_color(theme.border_faint)
        .child(div().px(px(10.0)).pt(px(6.0)).pb(px(14.0)).text_lg().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::SETTINGS))
        .children(Section::ALL.map(|section| {
            let on = section == chosen;
            let ink = if on { theme.text_primary } else { theme.text_secondary };
            div()
                .id(SharedString::from(format!("section-{}", section_name(section))))
                .flex()
                .items_center()
                .gap(px(10.0))
                .h(px(34.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .text_color(ink)
                .when(on, |row| row.bg(theme.alpha_8).font_weight(FontWeight::MEDIUM))
                .when(!on, |row| row.hover(move |style| style.bg(hover)))
                .child(icon(section_icon(section), ICON_SM, ink))
                .child(section_name(section))
                .on_click(cx.listener(move |this, _, _, cx| this.show_section(section, cx)))
        }))
}

/// Theme and motion.
fn general(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let prefs = &workspace.chrome.prefs;
    let themes = ThemePreference::ALL.map(|preference| (preference, copy::theme_preference(preference), Some(theme_icon(preference))));
    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(row(theme, copy::THEME, copy::THEME_HINT).child(segmented("theme", SEGMENTED_WIDTH, &themes, prefs.theme, theme, cx, Workspace::set_theme)))
        .child(divider(theme))
        .child(
            row(theme, copy::REDUCE_MOTION, copy::REDUCE_MOTION_HINT)
                .id("reduce-motion")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_reduce_motion(cx)))
                .child(switch(prefs.reduce_motion, theme)),
        )
}

/// The version, whether a newer one is out, the channel, and the buttons to check and install.
fn updates(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let state = &workspace.updates;
    let newer = workspace.newer_release();
    let current = workspace.running_version();
    let (status, ink) = match (&state.problem, &state.status, &newer) {
        (Some(problem), _, _) => (problem.clone(), theme.danger),
        (None, _, Some(release)) => (copy::update_newer(&release.version, &current), theme.text_primary),
        (None, Some(status), None) => (copy::update_current(&status.current), theme.success),
        (None, None, None) => (copy::UPDATE_UNCHECKED.to_owned(), theme.text_muted),
    };
    let channel = workspace.chrome.prefs.update_channel;
    let channels = Channel::ALL.map(|option| (option, channel_name(option), None));
    let channel_hint = if channel == Channel::Beta { copy::CHANNEL_BETA_HINT } else { copy::CHANNEL_STABLE_HINT };
    let mut buttons = div().flex().gap(px(8.0)).child(
        button_quiet(theme, "update-check", if state.checking { copy::CHECKING } else { copy::CHECK_NOW })
            .when(state.checking, |button| button.opacity(0.6))
            .on_click(cx.listener(|this, _, _, cx| this.check_updates(true, cx))),
    );
    if let Some(release) = newer {
        let label = if state.installing { copy::DOWNLOADING.to_owned() } else { copy::install_version(&release.version) };
        buttons = buttons
            .child(
                button_primary(theme, "update-install", label)
                    .when(state.installing, |button| button.opacity(0.6))
                    .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
            )
            .child(button_quiet(theme, "update-notes", copy::WHATS_NEW).on_click(move |_, _, cx| cx.open_url(&release.url)));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(row(theme, copy::UPDATE_STATUS, copy::UPDATE_STATUS_HINT))
                .child(div().text_color(ink).child(status))
                .child(buttons),
        )
        .child(divider(theme))
        .child(row(theme, copy::UPDATE_CHANNEL, channel_hint).child(segmented(
            "channel",
            SEGMENTED_WIDTH,
            &channels,
            channel,
            theme,
            cx,
            Workspace::set_channel,
        )))
}

/// The reveal code: whether one is set, and the fields to set or change it.
fn reveal_code(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let reveal = &workspace.reveal;
    let set = reveal.status.as_ref().is_some_and(|status| status.set);
    let (state, ink, wash) = if set { (copy::REVEAL_SET, theme.success, theme.success_bg) } else { (copy::REVEAL_NOT_SET, theme.text_muted, theme.alpha_6) };
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .max_w(px(420.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::REVEAL_CODE))
                .child(pill(state, ink, wash)),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::REVEAL_CODE_HINT));
    if let Some((current, new)) = &reveal.form {
        if set {
            section = section.child(field(theme, copy::CURRENT_CODE, current.clone()));
        }
        section = section
            .child(field(theme, copy::NEW_CODE, new.clone()))
            .child(div().flex().child(button_primary(theme, "reveal-save", copy::SAVE_CODE).on_click(cx.listener(|this, _, _, cx| this.save_reveal_code(cx)))));
    }
    section.children(reveal.saved.clone().map(|saved| match saved {
        Ok(()) => div().text_xs().text_color(theme.success).child(copy::CODE_SAVED),
        Err(error) => problem(theme, error),
    }))
}

/// The terminal lock: on or off, and the code field that turns it over. It needs a reveal code set first.
fn terminal_lock(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let reveal = &workspace.reveal;
    let set = reveal.status.as_ref().is_some_and(|status| status.set);
    let on = reveal.terminal_locked.unwrap_or(false);
    let (state, ink, wash) =
        if on { (copy::TERMINAL_LOCK_ON, theme.success, theme.success_bg) } else { (copy::TERMINAL_LOCK_OFF, theme.text_muted, theme.alpha_6) };
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .max_w(px(420.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon(Icon::Lock, ICON_SM, theme.text_secondary))
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::TERMINAL_LOCK))
                .child(pill(state, ink, wash)),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::TERMINAL_LOCK_LEAD));
    if !set {
        return section.child(div().text_sm().text_color(theme.text_secondary).child(copy::SET_CODE_FIRST));
    }
    if let Some(code) = &reveal.lock_field {
        section = section.child(
            div().flex().items_end().gap(px(8.0)).child(div().flex_1().child(field(theme, copy::ENTER_CODE, code.clone()))).child(
                button_primary(theme, "terminal-lock", if on { copy::UNLOCK_TERMINALS } else { copy::LOCK_TERMINALS })
                    .on_click(cx.listener(|this, _, _, cx| this.flip_terminal_lock(cx))),
            ),
        );
    }
    section.children(reveal.lock_error.clone().map(|error| problem(theme, error)))
}

/// A setting's row: its name and hint on the left; the caller adds the control on the right.
pub(super) fn row(theme: &Theme, label: &'static str, hint: &'static str) -> gpui::Div {
    div().flex().items_center().gap(px(24.0)).child(
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.0))
            .child(div().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(label))
            .child(div().text_xs().text_color(theme.text_muted).child(hint)),
    )
}

pub(super) fn divider(theme: &Theme) -> impl IntoElement {
    div().h(px(1.0)).bg(theme.border_faint)
}

/// A segmented choice: a sunken track, the chosen option raised on it.
pub(super) fn segmented<T: Copy + PartialEq + 'static>(
    name: &'static str,
    width: f32,
    options: &[(T, &'static str, Option<Icon>)],
    chosen: T,
    theme: &Theme,
    cx: &mut Context<Workspace>,
    choose: fn(&mut Workspace, T, &mut Context<Workspace>),
) -> impl IntoElement {
    let hover_ink = theme.text_primary;
    div().flex().flex_none().w(px(width)).p(px(2.0)).rounded(px(8.0)).bg(theme.alpha_6).children(options.iter().map(|&(value, label, glyph)| {
        let on = value == chosen;
        div()
            .id(SharedString::from(format!("{name}-{label}")))
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .h(px(28.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .text_sm()
            .text_color(if on { theme.text_primary } else { theme.text_secondary })
            .when(on, |option| option.bg(theme.surface_card).shadow(theme.shadow_card()))
            .when(!on, |option| option.hover(move |style| style.text_color(hover_ink)))
            .children(glyph.map(|glyph| icon(glyph, ICON_SM, if on { theme.text_primary } else { theme.text_muted })))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| choose(this, value, cx)))
    }))
}

fn section_name(section: Section) -> &'static str {
    match section {
        Section::General => copy::SECTION_GENERAL,
        Section::Notifications => copy::SECTION_NOTIFICATIONS,
        Section::Updates => copy::SECTION_UPDATES,
        Section::Security => copy::SECTION_SECURITY,
        Section::Agents => copy::SECTION_AGENTS,
        Section::Remote => copy::SECTION_REMOTE,
    }
}

fn section_icon(section: Section) -> Icon {
    match section {
        Section::General => Icon::Settings,
        Section::Notifications => Icon::Bell,
        Section::Updates => Icon::Update,
        Section::Security => Icon::Approval,
        Section::Agents => Icon::Cpu,
        Section::Remote => Icon::Cloud,
    }
}

fn channel_name(channel: Channel) -> &'static str {
    match channel {
        Channel::Stable => copy::CHANNEL_STABLE,
        Channel::Beta => copy::CHANNEL_BETA,
    }
}

/// The glyph for a theme preference, as buun-mail's.
fn theme_icon(preference: ThemePreference) -> Icon {
    match preference {
        ThemePreference::Light => Icon::Sun,
        ThemePreference::Dark => Icon::Moon,
    }
}
