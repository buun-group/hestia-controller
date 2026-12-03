//! The sidebar's foot, as buun-mail's: the Buun Group logo, which opens the group site, the client's version, and the
//! sidebar's own tools (fold or unfold every device, and the pin). On the rail, the logo alone.

use gpui::{AnyElement, Context, Div, Hsla, IntoElement, ParentElement, Stateful, Styled, Window, div, img, prelude::*, px};

use crate::assets::{BUUN_LOGO, Icon};
use crate::copy;
use crate::drawer::Pin;
use crate::theme::Theme;
use crate::views::kit::{ICON_SM, icon, mono, tip};
use crate::workspace::Workspace;

/// The group site the logo opens.
const BUUN_GROUP_URL: &str = "https://buungroup.com";
/// The client's version, as Cargo knows it.
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
/// The logo's button and the logo inside it.
const LOGO_BUTTON: f32 = 30.0;
/// The logo inside its button.
const LOGO_SIZE: f32 = 20.0;
/// The small buttons beside the version.
const TOOL_SIZE: f32 = 26.0;

/// The footer, with the sidebar's tools at its end when it is open.
pub fn render(theme: &Theme, rail: bool, tools: Option<AnyElement>) -> impl IntoElement {
    let hover = theme.alpha_6;
    let logo = if theme.dark { BUUN_LOGO.1 } else { BUUN_LOGO.0 };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .when(rail, |footer| footer.justify_center().px(px(8.0)))
        .child(
            div()
                .id("buun-group")
                .flex()
                .items_center()
                .justify_center()
                .size(px(LOGO_BUTTON))
                .flex_none()
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .tooltip(tip(copy::BUUN_GROUP))
                .on_click(|_, _, cx| cx.open_url(BUUN_GROUP_URL))
                .child(img(logo).size(px(LOGO_SIZE))),
        )
        .when(!rail, |footer| footer.child(div().flex_1().child(mono(VERSION).text_xs().text_color(theme.text_muted))))
        .children(tools)
}

/// The sidebar's tools: fold or unfold every device, and the pin, which keeps a peeking sidebar open or folds an
/// open one to its rail.
pub fn tools(workspace: &Workspace, theme: &Theme, window: &Window, cx: &mut Context<Workspace>) -> AnyElement {
    let any_folded = workspace.any_folded();
    let (fold_glyph, fold_words) = if any_folded { (Icon::UnfoldAll, copy::UNFOLD_ALL) } else { (Icon::FoldAll, copy::FOLD_ALL) };
    let fold = tool(theme, "fold-all", fold_glyph, theme.text_muted).tooltip(tip(fold_words)).on_click(cx.listener(move |this, _, _, cx| {
        if any_folded {
            this.unfold_all(cx);
        } else {
            this.fold_all(cx);
        }
    }));
    let pin = workspace.pin(window).map(|pin| {
        let (ink, words) = match pin {
            Pin::Keep => (theme.text_muted, copy::PIN_SIDEBAR),
            Pin::Fold => (theme.text_primary, copy::UNPIN_SIDEBAR),
        };
        tool(theme, "pin-sidebar", Icon::Pin, ink).tooltip(tip(words)).on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
    });
    div().flex().items_center().gap(px(2.0)).child(fold).children(pin).into_any_element()
}

/// A small square button in the sidebar's foot.
fn tool(theme: &Theme, id: &'static str, glyph: Icon, ink: Hsla) -> Stateful<Div> {
    let hover = theme.alpha_6;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(TOOL_SIZE))
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(icon(glyph, ICON_SM, ink))
}
