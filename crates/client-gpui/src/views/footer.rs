//! The sidebar's foot, as buun-mail's: the Buun Group logo, which opens the group site, and the client's version. On
//! the rail, the logo alone.

use gpui::{IntoElement, ParentElement, Styled, div, img, prelude::*, px};

use crate::assets::BUUN_LOGO;
use crate::copy;
use crate::theme::Theme;
use crate::views::kit::{mono, tip};

/// The group site the logo opens.
const BUUN_GROUP_URL: &str = "https://buungroup.com";
/// The client's version, as Cargo knows it.
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
/// The logo's button and the logo inside it.
const LOGO_BUTTON: f32 = 30.0;
/// The logo inside its button.
const LOGO_SIZE: f32 = 20.0;

/// The footer.
pub fn render(theme: &Theme, rail: bool) -> impl IntoElement {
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
        .when(!rail, |footer| footer.child(mono(VERSION).text_xs().text_color(theme.text_muted)))
}
