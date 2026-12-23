//! The connections page: add a device (pick its kind, fill in its address and key, test, trust its certificate), see
//! every connection with its health, remove one added here, and trust a renewed certificate.

use gpui::{Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_core::Health;
use hestia_proto::{ConnectionInfo, ConnectionSource, ReporterEndpoint, Saved};

use crate::assets::Icon;
use crate::connections::{Form, Stage, shown_fingerprint};
use crate::copy;
use crate::theme::Theme;
use crate::views::kit::{
    ICON_SM, adapter_glyph, brand_mark, button_danger, button_primary, button_primary_busy, button_quiet, card, card_title, empty_state, health_pill, icon,
    mono, pill, skeleton_rows,
};

use crate::views::guide::code_block;
use crate::views::saved;
use crate::workspace::Workspace;

/// A product logo beside its name, a little larger than an icon so its detail reads.
const ICON_LOGO: f32 = 18.0;
/// The narrowest an adapter tile gets before the row wraps.
const TILE_MIN: f32 = 200.0;
/// The adapter of a Windows machine, whose row offers Remote Desktop.
const WINDOWS_ADAPTER: &str = "windows";
/// The adapter of a machine that sends its own readings, whose row shows how to install the reporter.
const REPORTER_ADAPTER: &str = "reporter";

/// The page.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let page = &workspace.connections;
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(px(24.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::CONNECTIONS))
                .child(div().text_color(theme.text_muted).child(copy::CONNECTIONS_LEAD)),
        )
        .children(page.error.clone().map(|error| problem(theme, error)))
        .child(match &page.form {
            Some(form) => form_card(workspace, theme, form, cx).into_any_element(),
            None => choices(workspace, theme, cx).into_any_element(),
        })
        .child(crate::views::enroll::render(workspace, theme, cx))
        .child(crate::views::import::render(workspace, theme, cx))
        .child(list(workspace, theme, cx))
        .child(crate::views::shells::render(workspace, theme, cx))
}

pub(super) fn problem(theme: &Theme, error: String) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(8.0))
        .w_full()
        .min_w_0()
        .text_color(theme.danger)
        .child(div().flex_none().pt(px(2.0)).child(icon(Icon::Warning, ICON_SM, theme.danger)))
        .child(div().flex_1().min_w_0().child(error))
}

/// One tile per adapter the daemon can connect.
fn choices(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let mut tiles = div().flex().flex_wrap().gap(px(12.0));
    for adapter in &workspace.connections.adapters {
        let hover = theme.alpha_4;
        let chosen = adapter.clone();
        tiles = tiles.child(
            div()
                .id(SharedString::from(format!("adapter-{}", adapter.id)))
                .flex_1()
                .min_w(px(TILE_MIN))
                .flex()
                .items_center()
                .gap(px(8.0))
                .p(px(14.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(theme.border_faint)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .child(brand_mark(theme, adapter.brand.as_deref(), adapter_glyph(&adapter.id), ICON_LOGO, theme.text_secondary))
                .child(adapter.label.clone())
                .on_click(cx.listener(move |this, _, _, cx| this.open_form(chosen.clone(), cx))),
        );
    }
    card(theme).child(card_title(theme, Icon::Add, copy::ADD_DEVICE)).child(tiles)
}

pub(super) fn field(theme: &Theme, label: impl Into<SharedString>, input: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.text_secondary).child(label.into()))
        .child(input)
}

/// The add form, then what the test found and the certificate to trust.
fn form_card(workspace: &Workspace, theme: &Theme, form: &Form, cx: &mut Context<Workspace>) -> Div {
    let busy = matches!(form.stage, Stage::Testing | Stage::Adding);
    let mut body = card(theme)
        .child(card_title(theme, Icon::Add, copy::ADD_DEVICE))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .child(brand_mark(theme, form.adapter.brand.as_deref(), adapter_glyph(&form.adapter.id), ICON_LOGO, theme.text_secondary))
                .child(div().flex_1().child(form.adapter.label.clone()))
                .when(copy::guide(&form.adapter.id).is_some(), |row| {
                    let adapter = form.adapter.id.clone();
                    row.child(
                        button_quiet(theme, "form-guide", copy::GUIDE_OPEN)
                            .child(icon(Icon::Help, ICON_SM, theme.text_secondary))
                            .flex_row_reverse()
                            .on_click(cx.listener(move |this, _, _, cx| this.open_guide(adapter.clone(), cx))),
                    )
                }),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(form.adapter.help.clone()))
        .child(field(theme, copy::FIELD_NAME, form.name.clone()))
        .child(field(theme, copy::FIELD_URL, form.url.clone()));
    body = body.children(super::credentials::picker(workspace, theme, form, cx));
    if let Some(account) = &form.adapter.account {
        body = body.child(field(theme, account.clone(), form.account.clone()));
    }
    body = body.children(super::through::field(workspace, theme, form, cx));
    body = match super::credentials::uses(workspace, theme, form) {
        Some(line) => body.child(field(theme, form.adapter.secret.clone(), line)),
        None => body.child(field(theme, form.adapter.secret.clone(), form.secret.clone())),
    };
    body = body.children(form.code.clone().map(|code| field(theme, copy::ENTER_CODE, code)));
    body = body.children(form.error.clone().map(|error| problem(theme, error)));

    if let Stage::Tested(found) = &form.stage {
        let mut result = div().flex().flex_col().gap(px(8.0)).p(px(12.0)).rounded(px(8.0)).bg(theme.alpha_4).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_color(theme.success)
                .child(icon(Icon::Check, ICON_SM, theme.success))
                .child(if found.fingerprint.is_some() { copy::ANSWERED.to_owned() } else { copy::found(found.resources, &found.sample) }),
        );
        result = match &found.fingerprint {
            Some(fingerprint) => result
                .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.text_secondary).child(copy::CERTIFICATE))
                .child(mono(fingerprint.clone()).text_xs().text_color(theme.text_primary))
                .child(div().text_xs().text_color(theme.text_muted).child(copy::CERTIFICATE_HINT)),
            None => result.child(div().text_xs().text_color(theme.text_muted).child(copy::NO_CERTIFICATE)),
        };
        body = body.child(result);
    }

    let primary = match &form.stage {
        Stage::Editing => button_primary(theme, "form-test", copy::TEST_CONNECTION).on_click(cx.listener(|this, _, _, cx| this.test_form(cx))),
        Stage::Testing => button_primary_busy(theme, "form-test", copy::TESTING),
        Stage::Tested(_) => button_primary(theme, "form-add", copy::TRUST_AND_ADD).on_click(cx.listener(|this, _, _, cx| this.add_form(cx))),
        Stage::Adding => button_primary_busy(theme, "form-add", copy::ADDING),
    };
    body.child(
        div()
            .flex()
            .justify_end()
            .gap(px(8.0))
            .when(matches!(form.stage, Stage::Tested(_)), |row| {
                row.child(button_quiet(theme, "form-retest", copy::TEST_CONNECTION).on_click(cx.listener(|this, _, _, cx| this.test_form(cx))))
            })
            .when(!busy, |row| row.child(button_quiet(theme, "form-cancel", copy::CANCEL).on_click(cx.listener(|this, _, _, cx| this.close_form(cx)))))
            .child(primary),
    )
}

/// Every connection, with its health from the latest poll.
fn list(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let page = &workspace.connections;
    let mut list = card(theme).child(card_title(theme, Icon::Connection, copy::YOUR_CONNECTIONS));
    if !page.loaded {
        return list.child(skeleton_rows(theme, "connections-wait", 3, workspace.chrome.prefs.reduce_motion));
    }
    if page.list.is_empty() {
        return list.child(empty_state(theme, Icon::Connection, copy::CONNECTIONS_EMPTY));
    }
    for info in &page.list {
        let polled = workspace.snapshot.providers.iter().find(|provider| provider.info.id == info.id);
        let health = polled.map_or(Health::Unknown, |provider| provider.health);
        let error = polled.and_then(|provider| provider.error.clone());
        list = list.child(row(workspace, theme, info, health, error, cx));
    }
    list
}

fn row(workspace: &Workspace, theme: &Theme, info: &ConnectionInfo, health: Health, error: Option<String>, cx: &mut Context<Workspace>) -> Div {
    let page = &workspace.connections;
    let id = info.id.clone();
    let target = Saved::Connection(id.clone());
    let mut actions = div().flex().items_center().gap(px(8.0));
    if info.adapter == WINDOWS_ADAPTER
        && let Some(url) = info.url.clone()
    {
        actions = actions.child(
            button_quiet(theme, SharedString::from(format!("rdp-{id}")), copy::REMOTE_DESKTOP)
                .on_click(cx.listener(move |this, _, _, cx| this.open_remote_desktop(&url, cx))),
        );
    }
    if info.source == ConnectionSource::Config {
        actions = actions.child(pill(copy::FROM_CONFIG, theme.text_muted, theme.alpha_6));
    } else {
        actions = actions.child(saved::eye_button(workspace, theme, &target, cx));
        if let Some(fingerprint) = error.as_deref().and_then(shown_fingerprint) {
            let armed = page.trusting.as_ref() == Some(&id);
            let target = id.clone();
            actions = actions.child(
                button_quiet(theme, SharedString::from(format!("trust-{id}")), if armed { copy::TRUST_NEW_CONFIRM } else { copy::TRUST_NEW })
                    .on_click(cx.listener(move |this, _, _, cx| this.trust_new(target.clone(), fingerprint.clone(), cx))),
            );
        }
        let armed = page.arming.as_ref() == Some(&id);
        let forget = id.clone();
        actions = actions.child(
            button_danger(theme, SharedString::from(format!("remove-{id}")), if armed { copy::REMOVE_CONFIRM } else { copy::REMOVE })
                .on_click(cx.listener(move |this, _, _, cx| this.remove_connection(forget.clone(), cx))),
        );
    }
    let through = info.via.as_deref().map(|via| {
        let login = workspace.shells.list.iter().find(|login| login.id == via).map_or(via, |login| login.label.as_str());
        copy::through_login(login)
    });
    let detail = [info.url.clone(), info.account.clone(), through].into_iter().flatten().collect::<Vec<_>>().join("  ");
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .pt(px(10.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(saved::mark_button(
                    theme,
                    &target,
                    saved::chosen_mark(theme, info.icon.as_deref(), Some(&info.adapter), Icon::Connection, ICON_SM, theme.text_muted),
                    cx,
                ))
                .child(div().flex_1().min_w_0().truncate().text_color(theme.text_primary).child(info.label.clone()))
                .child(health_pill(theme, health, copy::health(health)))
                .child(actions),
        )
        .when(!detail.is_empty(), |row| row.child(mono(detail).text_xs().text_color(theme.text_muted).truncate()))
        .children(info.fingerprint.clone().map(|fingerprint| mono(fingerprint).text_xs().text_color(theme.text_muted).truncate()))
        .children(error.map(|error| div().text_xs().text_color(theme.danger).child(error)))
        .children((info.adapter == REPORTER_ADAPTER).then(|| reporter_hint(theme, page.reporter.as_ref(), page.through_gateway, &info.id, cx)))
        .children(saved::under_row(workspace, theme, &target, cx))
}

/// Under a reporter connection: the one line to run on the machine, for each system; a note that it reports through
/// the gateway; or, with neither route, how to turn on the daemon's reporter port.
fn reporter_hint(theme: &Theme, endpoint: Option<&ReporterEndpoint>, through_gateway: bool, id: &str, cx: &mut Context<Workspace>) -> Div {
    let hint = div().flex().flex_col().gap(px(8.0)).text_xs();
    match endpoint {
        Some(endpoint) => {
            let (port, fingerprint) = (endpoint.port, endpoint.fingerprint.as_str());
            hint.child(div().text_color(theme.text_muted).child(copy::REPORTER_INSTALL))
                .child(code_block(theme, "reporter-unix", copy::REPORTER_UNIX_SHELL, copy::reporter_unix(port, fingerprint, id), cx))
                .child(code_block(theme, "reporter-windows", copy::REPORTER_WINDOWS_SHELL, copy::reporter_windows(port, fingerprint, id), cx))
        }
        None if through_gateway => hint.child(div().text_color(theme.text_muted).child(copy::REPORTER_THROUGH_GATEWAY)),
        None => hint.child(div().text_color(theme.warning).child(copy::REPORTER_OFF)),
    }
}
