//! The port field of the SSH login form: a field to type in, and beside it a list of common ports with their icons.
//! A common port that is not SSH says so under the field, since the terminal speaks SSH only.

use gpui::{Context, Entity, IntoElement, ParentElement, SharedString, Styled, deferred, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::input::TextInput;
use crate::theme::Theme;
use crate::views::kit::{ICON_SM, icon, mono, tip};
use crate::workspace::Workspace;

/// One common port.
pub struct Preset {
    /// The port.
    pub port: u16,
    /// What usually listens there.
    pub name: &'static str,
    /// Its glyph.
    pub icon: Icon,
    /// True when Hestia's terminal can log in there.
    pub ssh: bool,
}

/// The common ports, SSH first.
pub const PRESETS: &[Preset] = &[
    Preset { port: 22, name: copy::PORT_SSH, icon: Icon::Terminal, ssh: true },
    Preset { port: 2222, name: copy::PORT_SSH_ALT, icon: Icon::Terminal, ssh: true },
    Preset { port: 3389, name: copy::PORT_RDP, icon: Icon::Desktop, ssh: false },
    Preset { port: 5900, name: copy::PORT_VNC, icon: Icon::Desktop, ssh: false },
    Preset { port: 5985, name: copy::PORT_WINRM, icon: Icon::Host, ssh: false },
    Preset { port: 23, name: copy::PORT_TELNET, icon: Icon::Terminal, ssh: false },
];

/// The list's width.
const MENU_WIDTH: f32 = 280.0;
/// The field and its button together.
const FIELD_WIDTH: f32 = 120.0;
/// Paints the list over the dialog around it.
const MENU_PRIORITY: usize = 4;

/// The common port `text` names, when it names one.
#[must_use]
pub fn preset(text: &str) -> Option<&'static Preset> {
    let port: u16 = text.trim().parse().ok()?;
    PRESETS.iter().find(|preset| preset.port == port)
}

/// The field, its button, and the list while open.
pub fn field(theme: &Theme, input: Entity<TextInput>, open: bool, cx: &mut Context<Workspace>) -> impl IntoElement {
    let hover = theme.alpha_6;
    let button = div()
        .id("port-presets")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(30.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .when(open, |button| button.bg(theme.alpha_8))
        .when(!open, |button| button.tooltip(tip(copy::PORT_PICK)))
        .child(icon(Icon::CaretDown, ICON_SM, theme.text_secondary))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_port_menu(cx)));
    div()
        .relative()
        .w(px(FIELD_WIDTH))
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(div().flex_1().min_w_0().child(input))
        .child(button)
        .when(open, |field| field.child(deferred(menu(theme, cx)).with_priority(MENU_PRIORITY)))
}

/// The list of common ports.
fn menu(theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut list = div()
        .id("port-menu")
        .occlude()
        .absolute()
        .top(px(40.0))
        .right(px(0.0))
        .w(px(MENU_WIDTH))
        .flex()
        .flex_col()
        .py(px(4.0))
        .rounded(px(10.0))
        .bg(theme.surface_card)
        .border_1()
        .border_color(theme.border_faint)
        .shadow(theme.shadow_dialog())
        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_port_menu(cx)));
    for preset in PRESETS {
        let hover = theme.alpha_6;
        let port = preset.port;
        let ink = if preset.ssh { theme.text_primary } else { theme.text_secondary };
        list = list.child(
            div()
                .id(SharedString::from(format!("port-{port}")))
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(12.0))
                .py(px(7.0))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(icon(preset.icon, ICON_SM, ink))
                .child(div().flex_1().text_sm().text_color(ink).child(preset.name))
                .child(mono(port.to_string()).text_xs().text_color(theme.text_muted))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_port(port, cx))),
        );
    }
    list
}
