//! The overview: the whole lab at a glance. Summary tiles, one card per provider with its headline readings, and the
//! latest actions from the audit log. With nothing connected yet, a card that leads to Connections instead.

use gpui::{Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};
use hestia_core::{Health, Metric, ResourceKind, Unit};
use hestia_proto::ProviderSnapshot;

use crate::assets::Icon;
use crate::copy;
use crate::format;
use crate::theme::Theme;
use crate::views::kit::{
    ICON_SM, appear, button_primary, card, card_heading, card_title, empty_state, gauge, gauge_ink, health_pill, icon, metric_label, mono, skeleton,
    skeleton_lines,
};
use crate::views::sidebar::family_rank;
use crate::workspace::Workspace;

/// Readings shown per provider card.
const HEADLINE_READINGS: usize = 3;
/// The skeleton lines a provider card shows before its first poll answers.
const WAITING_LINES: usize = 3;
/// The outline cards the overview shows before the daemon's first poll.
const WAITING_CARDS: usize = 3;

/// The overview pane.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let providers = &workspace.snapshot.providers;
    let resources: usize = providers.iter().map(|provider| provider.resources.len()).sum();
    let attention =
        providers.iter().flat_map(|provider| &provider.resources).filter(|resource| matches!(resource.health, Health::Degraded | Health::Down)).count();
    let vms = providers
        .iter()
        .flat_map(|provider| &provider.resources)
        .filter(|resource| resource.kind == ResourceKind::Vm && resource.health == Health::Healthy)
        .count();

    let waiting = (workspace.snapshot.polled_at == 0).then_some(workspace.chrome.prefs.reduce_motion);
    let mut ordered: Vec<&ProviderSnapshot> = providers.iter().collect();
    ordered.sort_by_key(|provider| family_rank(provider.info.kind));
    let mut cards = div().flex().flex_wrap().gap(px(16.0));
    for provider in ordered {
        let still = workspace.chrome.prefs.reduce_motion;
        let card = provider_card(theme, provider, still, cx);
        // Each card fades in once, as it takes over from the skeletons.
        cards = cards.child(appear(card, gpui::ElementId::Name(format!("provider-in-{}", provider.info.id).into()), still));
    }

    div()
        .flex()
        .flex_col()
        .gap(px(24.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::OVERVIEW_TITLE))
                .child(div().text_color(theme.text_muted).child(copy::OVERVIEW_LEAD)),
        )
        .child(
            div()
                .flex()
                .gap(px(16.0))
                .child(tile(theme, waiting, copy::TILE_PROVIDERS, providers.len(), theme.text_primary))
                .child(tile(theme, waiting, copy::TILE_RESOURCES, resources, theme.text_primary))
                .child(tile(theme, waiting, copy::TILE_ATTENTION, attention, if attention > 0 { theme.warning } else { theme.text_primary }))
                .child(tile(theme, waiting, copy::TILE_VMS, vms, theme.text_primary)),
        )
        // Before the daemon's first poll there is nothing to count yet: show the shape of the cards, not the welcome.
        .when(workspace.snapshot.polled_at == 0, |pane| pane.child(waiting_cards(theme, workspace.chrome.prefs.reduce_motion)))
        .when(providers.is_empty() && workspace.snapshot.polled_at > 0, |pane| pane.child(empty(theme, cx)))
        .child(cards)
        .child(activity(workspace, theme))
}

/// Provider cards in outline, while the daemon's first poll runs.
fn waiting_cards(theme: &Theme, still: bool) -> Div {
    div().flex().flex_wrap().gap(px(16.0)).children((0..WAITING_CARDS).map(|nth| {
        card(theme)
            .w(px(300.0))
            .flex_grow(1.0)
            .gap(px(14.0))
            .child(div().w(gpui::relative(0.5)).child(skeleton(theme, ("card-wait-title", nth), None, 14.0, still)))
            .child(skeleton_lines(theme, &format!("card-wait-{nth}"), WAITING_LINES, still))
    }))
}

/// What shows before any device is connected: what to do first.
fn empty(theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    card(theme)
        .gap(px(12.0))
        .child(card_title(theme, Icon::Connection, copy::EMPTY_TITLE))
        .child(div().text_color(theme.text_secondary).child(copy::EMPTY_LEAD))
        .child(
            div().flex().child(button_primary(theme, "empty-add-device", copy::EMPTY_ADD).on_click(cx.listener(|this, _, _, cx| this.select_connections(cx)))),
        )
}

/// A summary tile: a label over a big number.
fn tile(theme: &Theme, waiting: Option<bool>, label: &'static str, value: usize, ink: gpui::Hsla) -> Div {
    let body = card(theme).flex_1().gap(px(6.0)).child(card_heading(theme, label));
    match waiting {
        // The number's place, pulsing, until the first poll answers; `still` under reduce motion.
        Some(still) => body.child(div().py(px(6.0)).child(skeleton(theme, gpui::ElementId::Name(label.into()), Some(56.0), 24.0, still))),
        None => body.child(mono(value.to_string()).text_3xl().font_weight(FontWeight::MEDIUM).text_color(ink)),
    }
}

/// One provider: its name and health, and the readings of its top-level resource.
fn provider_card(theme: &Theme, provider: &ProviderSnapshot, still: bool, cx: &mut Context<Workspace>) -> gpui::Stateful<Div> {
    let top = provider.resources.iter().find(|resource| resource.parent.is_none());
    let headline: Vec<&Metric> =
        top.map(|top| provider.metrics.iter().filter(|metric| metric.resource == top.id).take(HEADLINE_READINGS).collect()).unwrap_or_default();
    let target = top.map(|top| top.id.clone());

    let mut body = card(theme)
        .id(gpui::SharedString::from(format!("provider-card-{}", provider.info.id)))
        .w(px(300.0))
        .flex_grow(1.0)
        .cursor_pointer()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).truncate().child(provider.info.label.clone()))
                .child(health_pill(theme, provider.health, copy::health(provider.health))),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::provider_subtitle(provider.info.kind, provider.resources.len())));

    if let Some(error) = &provider.error {
        body = body.child(
            div()
                .flex()
                .gap(px(8.0))
                .text_color(theme.danger)
                .child(icon(Icon::Warning, ICON_SM, theme.danger))
                .child(format!("{}: {error}", copy::PROVIDER_DOWN)),
        );
    }
    // Not polled yet: the shape of its readings, until the first answer.
    if provider.resources.is_empty() && provider.error.is_none() {
        body = body.child(skeleton_lines(theme, &format!("provider-wait-{}", provider.info.id), WAITING_LINES, still));
    }
    for metric in headline {
        body = body.child(reading(theme, metric));
    }
    body.on_click(cx.listener(move |this, _, _, cx| {
        if let Some(target) = target.clone() {
            this.select(target, cx);
        }
    }))
}

/// One reading: label and value, with a gauge when it has a most.
pub fn reading(theme: &Theme, metric: &Metric) -> Div {
    let value = metric.max.map_or_else(|| format::metric(metric.value, metric.unit), |max| format::of(metric.value, max, metric.unit));
    let mut block = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(div().flex().justify_between().text_sm().child(metric_label(theme, metric)).child(mono(value).text_color(theme.text_primary)));
    if let Some(max) = metric.max {
        let fraction = format::fraction(metric.value, max);
        // A count of a whole, such as pods ready or runners online, is not usage: full is good, not a warning.
        let ink = if metric.unit == Unit::Count { theme.text_primary } else { gauge_ink(theme, fraction) };
        block = block.child(gauge(theme, fraction, ink));
    }
    block
}

/// The latest actions from the audit log.
fn activity(workspace: &Workspace, theme: &Theme) -> impl IntoElement {
    let mut list = card(theme)
        .child(div().flex().items_center().gap(px(8.0)).child(icon(Icon::History, ICON_SM, theme.text_muted)).child(card_heading(theme, copy::ACTIVITY)));
    if workspace.audit.is_empty() {
        return list.child(empty_state(theme, Icon::History, copy::ACTIVITY_EMPTY));
    }
    let now = workspace.snapshot.polled_at;
    for entry in &workspace.audit {
        let ink = if entry.ok { theme.success } else { theme.danger };
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .py(px(6.0))
                .border_t_1()
                .border_color(theme.border_faint)
                .child(icon(if entry.ok { Icon::CheckCircle } else { Icon::Warning }, ICON_SM, ink))
                .child(div().flex_1().truncate().text_color(theme.text_secondary).child(entry.message.clone()))
                .child(mono(entry.actor.clone()).text_xs().text_color(theme.text_muted))
                .child(mono(format::ago(entry.at, now.max(entry.at))).text_xs().text_color(theme.text_muted).w(px(72.0)).text_right()),
        );
    }
    list
}
