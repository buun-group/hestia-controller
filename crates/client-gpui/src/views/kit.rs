//! The small parts every view is built from: icons, pills, cards, buttons and gauges, drawn from the theme so the
//! whole window reads as one Buun Group surface.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyView, App, AppContext, Context, Div, ElementId, FontWeight, Hsla, IntoElement, ParentElement, Render, SharedString, Stateful,
    Styled, Svg, Transformation, Window, div, ease_out_quint, prelude::*, px, radians, relative, svg,
};
use hestia_core::Health;

use crate::assets::Icon;
use crate::theme::{FONT_MONO, FONT_SANS, Theme};
use crate::workspace::theme;

mod icons;
mod motion;
mod skeleton;

pub use super::glyphs::{adapter_glyph, brand_mark, fact_icon, kind_icon, metric_label};
pub use icons::{card_title, empty_state, refresh_button, tile, with_icon};
pub use motion::appear;
pub use skeleton::{skeleton, skeleton_lines, skeleton_rows};

/// A glyph beside small text, such as a reading's label.
pub const ICON_XS: f32 = 13.0;
/// Icon sizes.
pub const ICON_SM: f32 = 15.0;
/// The title bar's icon size.
pub const ICON_MD: f32 = 18.0;
/// How long a small motion takes, as `--duration-fast`.
pub const DURATION_FAST: Duration = Duration::from_millis(140);
/// A switch's knob, track width and the gap around the knob.
const SWITCH_KNOB: f32 = 14.0;
const SWITCH_WIDTH: f32 = 30.0;
const SWITCH_PAD: f32 = 2.0;
/// How long a pane's motion takes, as `--duration-normal`.
pub const DURATION_NORMAL: Duration = Duration::from_millis(200);
/// One turn of the busy arrow.
const SPIN: Duration = Duration::from_millis(900);
/// The busy arrow's size, beside a button's words.
const SPINNER_SIZE: f32 = 14.0;
/// How faded a busy button is.
const BUSY_OPACITY: f32 = 0.75;

/// A turning arrow, for while something runs.
pub fn spinner(id: impl Into<ElementId>, size: f32, color: Hsla) -> impl IntoElement {
    icon(Icon::Refresh, size, color).with_animation(id, Animation::new(SPIN).repeat(), |arrow, turn| {
        arrow.with_transformation(Transformation::rotate(radians(turn * std::f32::consts::TAU)))
    })
}

/// The primary button while its request runs: faded, not clickable, with a turning arrow before its words.
pub fn button_primary_busy(theme: &Theme, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    let id = id.into();
    button_shell(id.clone())
        .cursor_default()
        .opacity(BUSY_OPACITY)
        .bg(theme.action_primary)
        .text_color(theme.action_primary_text)
        .shadow(theme.shadow_plate())
        .child(spinner(ElementId::NamedChild(std::sync::Arc::new(id), "spin".into()), SPINNER_SIZE, theme.action_primary_text))
        .child(label.into())
}

/// An icon, tinted.
pub fn icon(icon: Icon, size: f32, color: Hsla) -> Svg {
    svg().path(icon.path()).size(px(size)).flex_none().text_color(color)
}

/// A health state's ink and wash.
pub fn health_colors(theme: &Theme, health: Health) -> (Hsla, Hsla) {
    match health {
        Health::Healthy => (theme.success, theme.success_bg),
        Health::Degraded => (theme.warning, theme.warning_bg),
        Health::Down => (theme.danger, theme.danger_bg),
        Health::Stopped | Health::Unknown => (theme.text_muted, theme.alpha_6),
    }
}

/// A small round status dot.
pub fn dot(color: Hsla) -> Div {
    div().size(px(7.0)).flex_none().rounded_full().bg(color)
}

/// A pill: short words on a soft wash.
pub fn pill(text: impl Into<SharedString>, ink: Hsla, wash: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(22.0))
        .px(px(8.0))
        .rounded_full()
        .bg(wash)
        .text_color(ink)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

/// A health pill: the state in its own ink on its wash.
pub fn health_pill(theme: &Theme, health: Health, words: &'static str) -> Div {
    let (ink, wash) = health_colors(theme, health);
    pill(words, ink, wash)
}

/// A card: a pressed sheet on the ground.
pub fn card(theme: &Theme) -> Div {
    div().flex().flex_col().gap(px(12.0)).p(px(16.0)).rounded(px(12.0)).bg(theme.surface_card).shadow(theme.shadow_card())
}

/// A card's heading.
pub fn card_heading(theme: &Theme, title: &'static str) -> Div {
    div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_muted).child(title.to_uppercase())
}

/// A number in Geist Mono, tabular.
pub fn mono(text: impl Into<SharedString>) -> Div {
    div().font_family(FONT_MONO).child(text.into())
}

/// The primary button: dark plate, light text. Buun orange is never the primary action.
pub fn button_primary(theme: &Theme, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    button_base(id, label).bg(theme.action_primary).text_color(theme.action_primary_text).shadow(theme.shadow_plate()).hover(|style| style.opacity(0.9))
}

/// A destructive button: quiet until hovered, then the danger wash.
pub fn button_danger(theme: &Theme, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    let wash = theme.danger_bg;
    button_base(id, label).text_color(theme.danger).bg(theme.surface_card).shadow(theme.shadow_card()).hover(move |style| style.bg(wash))
}

/// A quiet button, such as Cancel.
pub fn button_quiet(theme: &Theme, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    let hover = theme.alpha_6;
    button_base(id, label).text_color(theme.text_secondary).hover(move |style| style.bg(hover))
}

fn button_base(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    button_shell(id).child(label.into())
}

/// A button's shape and type, without its contents.
fn button_shell(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(8.0))
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
}

/// A tooltip: short words on the dark plate, as buun-mail's, and the shortcut as key chips when there is one. It
/// fades in and rises a little, so it arrives instead of blinking on.
pub struct Tip {
    words: SharedString,
    keys: Option<&'static str>,
}

/// How far a tooltip rises as it fades in.
const TIP_RISE: f32 = 3.0;
/// A tooltip's gap below the pointer, so it never sits under it.
const TIP_GAP: f32 = 6.0;

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let chips = self.keys.map(|keys| {
            div().flex().items_center().gap(px(3.0)).children(keys.split('-').map(|key| {
                div()
                    .min_w(px(18.0))
                    .h(px(18.0))
                    .px(px(5.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .bg(theme.plate_chip())
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(theme.plate_muted())
                    .child(crate::copy::key_name(key))
            }))
        });
        div().pt(px(TIP_GAP)).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .font_family(FONT_SANS)
                .pl(px(10.0))
                .pr(px(if chips.is_some() { 5.0 } else { 10.0 }))
                .py(px(5.0))
                .rounded(px(7.0))
                .bg(theme.action_primary)
                .text_color(theme.action_primary_text)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .shadow(theme.shadow_tip())
                .child(self.words.clone())
                .children(chips)
                .with_animation("tip", Animation::new(DURATION_FAST).with_easing(ease_out_quint()), |plate, delta| {
                    plate.opacity(delta).mt(px(TIP_RISE * (1.0 - delta)))
                }),
        )
    }
}

/// Builds a tooltip for `.tooltip(...)`.
pub fn tip(words: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let words = words.into();
    move |_, cx| cx.new(|_| Tip { words: words.clone(), keys: None }).into()
}

/// A tooltip that also shows its shortcut, such as `ctrl-,`, as key chips.
pub fn tip_keys(words: impl Into<SharedString>, keys: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let words = words.into();
    move |_, cx| cx.new(|_| Tip { words: words.clone(), keys: Some(keys) }).into()
}

/// A fold caret: points down when open and turns to point right when folded, in a short motion.
pub fn caret(id: impl Into<ElementId>, folded: bool, color: Hsla) -> impl IntoElement {
    let turned = -std::f32::consts::FRAC_PI_2;
    let (from, to) = if folded { (0.0, turned) } else { (turned, 0.0) };
    icon(Icon::CaretDown, 12.0, color).with_animation(id, Animation::new(DURATION_FAST).with_easing(ease_out_quint()), move |caret, delta| {
        caret.with_transformation(Transformation::rotate(radians(from + (to - from) * delta)))
    })
}

/// A square icon button, as in the title bar.
pub fn icon_button(theme: &Theme, id: impl Into<ElementId>, glyph: Icon) -> Stateful<Div> {
    tinted_button(theme, id, glyph, theme.text_muted)
}

/// An icon button whose glyph keeps `ink`, such as the green update button.
pub fn tinted_button(theme: &Theme, id: impl Into<ElementId>, glyph: Icon, glyph_ink: Hsla) -> Stateful<Div> {
    let (hover, ink) = (theme.alpha_6, theme.text_primary);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded(px(8.0))
        .cursor_pointer()
        .text_color(theme.text_muted)
        .hover(move |style| style.bg(hover).text_color(ink))
        .child(icon(glyph, ICON_MD, glyph_ink))
}

/// A switch: a sunken track, the knob raised on it, the track in the dark plate when on.
pub fn switch(on: bool, theme: &Theme) -> Div {
    let knob = div().size(px(SWITCH_KNOB)).rounded_full().bg(theme.surface_card).shadow(theme.shadow_card());
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(SWITCH_WIDTH))
        .h(px(SWITCH_KNOB + SWITCH_PAD * 2.0))
        .px(px(SWITCH_PAD))
        .rounded_full()
        .when(on, |track| track.justify_end().bg(theme.action_primary))
        .when(!on, |track| track.bg(theme.alpha_8).shadow(theme.shadow_well()))
        .child(knob)
}

/// A gauge: a pressed well with the filled part in the given ink.
pub fn gauge(theme: &Theme, fraction: f32, ink: Hsla) -> Div {
    div().h(px(6.0)).w_full().rounded_full().bg(theme.alpha_6).shadow(theme.shadow_well()).child(div().h_full().w(relative(fraction)).rounded_full().bg(ink))
}

/// The ink for a gauge by how full it is: calm, then warning, then danger.
pub fn gauge_ink(theme: &Theme, fraction: f32) -> Hsla {
    if fraction >= 0.9 {
        theme.danger
    } else if fraction >= 0.75 {
        theme.warning
    } else {
        theme.text_primary
    }
}
