//! A group's overview on its page (a namespace, a cluster, a machine): tiles for how many it holds and how they are
//! doing, what in it is running a job now, the numbers they share added up, a chart of each shared reading added up
//! over the last day, and a card for each child with its own numbers, which opens it. Drawn from `rollup.rs`; nothing here is special to one adapter.

use gpui::{Context, Div, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_core::{Metric, Resource, ResourceId, ResourceKind};
use hestia_proto::Series;

use crate::assets::Icon;
use crate::copy;
use crate::dashboards::GROUP_HOURS;
use crate::format;
use crate::jobs::{self, Active};
use crate::rollup;
use crate::theme::Theme;
use crate::views::chart::chart;
use crate::views::kit::{ICON_SM, brand_mark, card, card_title, dot, health_colors, kind_icon, mono};
use crate::workspace::Workspace;

/// The narrowest a tile or a child's card gets before they wrap.
const TILE_MIN: f32 = 140.0;
const CHILD_MIN: f32 = 220.0;
/// The most numbers a child's card shows.
const CHILD_LINES: usize = 4;
/// The fewest samples worth a chart.
const MIN_SAMPLES: usize = 2;

/// The overview for group `id`, or nothing when it holds nothing.
pub fn render(workspace: &Workspace, theme: &Theme, id: &ResourceId, cx: &mut Context<Workspace>) -> Option<Div> {
    let (provider, _) = workspace.find(id)?;
    let children: Vec<&Resource> = provider.resources.iter().filter(|resource| resource.parent.as_ref() == Some(id)).collect();
    if children.is_empty() {
        return None;
    }
    let healths = rollup::healths(&children);
    let totals = rollup::totals(id, &children, &provider.metrics);
    let facts = rollup::facts(&children);

    let mut tiles = div().flex().flex_wrap().gap(px(12.0)).child(tile(theme, copy::INSIDE_COUNT, children.len().to_string(), theme.text_primary)).child(tile(
        theme,
        copy::health(hestia_core::Health::Healthy),
        healths.healthy.to_string(),
        theme.success,
    ));
    if healths.degraded > 0 {
        tiles = tiles.child(tile(theme, copy::health(hestia_core::Health::Degraded), healths.degraded.to_string(), theme.warning));
    }
    if healths.down > 0 {
        tiles = tiles.child(tile(theme, copy::health(hestia_core::Health::Down), healths.down.to_string(), theme.danger));
    }
    for (name, total) in &facts {
        tiles = tiles.child(tile(theme, name, total.clone(), theme.text_primary));
    }
    for total in &totals {
        tiles = tiles.child(tile(theme, &total.label, format::metric(total.value, total.unit), theme.text_primary));
    }

    let working: Vec<Active<'_>> = jobs::active(&workspace.snapshot).into_iter().filter(|job| rollup::within(job.resource, id, &provider.resources)).collect();
    let runs_jobs = !working.is_empty()
        || provider
            .resources
            .iter()
            .any(|resource| matches!(resource.kind, ResourceKind::Pool | ResourceKind::Runner) && rollup::within(resource, id, &provider.resources));
    if runs_jobs {
        tiles = tiles.child(tile(theme, copy::WORKING, working.len().to_string(), if working.is_empty() { theme.text_primary } else { theme.success }));
    }

    let mut overview = div().flex().flex_col().gap(px(16.0)).child(card(theme).child(card_title(theme, Icon::Dashboard, copy::INSIDE)).child(tiles));
    if runs_jobs {
        overview = overview.child(working_card(workspace, theme, &working, cx));
    }
    if let Some(charts) = charts(workspace, theme, &children, &totals) {
        overview = overview.child(charts);
    }
    let mut each = div().flex().flex_wrap().gap(px(12.0));
    for child in &children {
        each = each.child(child_card(theme, child, &provider.metrics, cx));
    }
    Some(
        overview.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_secondary).child(copy::EACH_ONE))
                .child(each),
        ),
    )
}

/// What in the group is running a job now, drawn as the Active jobs page draws it.
fn working_card(workspace: &Workspace, theme: &Theme, working: &[Active<'_>], cx: &mut Context<Workspace>) -> Div {
    let mut list = card(theme).gap(px(4.0)).child(card_title(theme, Icon::Runner, copy::WORKING));
    if working.is_empty() {
        return list.child(div().text_sm().text_color(theme.text_muted).child(copy::WORKING_NONE));
    }
    for job in working {
        list = list.child(crate::views::jobs::row(theme, job, workspace.snapshot.polled_at, cx));
    }
    list
}

/// One number with its name over it.
fn tile(theme: &Theme, name: &str, value: String, ink: Hsla) -> Div {
    div()
        .flex_1()
        .min_w(px(TILE_MIN))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .bg(theme.alpha_4)
        .child(div().text_xs().text_color(theme.text_muted).truncate().child(name.to_owned()))
        .child(mono(value).text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(ink))
}

/// A chart for each shared reading, its children's histories added up.
fn charts(workspace: &Workspace, theme: &Theme, children: &[&Resource], totals: &[Metric]) -> Option<Div> {
    let history = &workspace.dashboards.history;
    let mut grid = div().flex().flex_wrap().gap(px(20.0));
    let mut drawn = 0;
    for total in totals {
        let series: Vec<&Series> = children
            .iter()
            .filter_map(|child| history.get(&(child.id.clone(), GROUP_HOURS)))
            .filter_map(|(_, series)| series.iter().find(|series| series.key == total.key.0))
            .collect();
        let Some(sum) = rollup::summed(&total.key, &series).filter(|sum| sum.samples.len() >= MIN_SAMPLES) else { continue };
        drawn += 1;
        let label = div().text_color(theme.text_secondary).child(total.label.clone());
        grid = grid.child(chart(theme, SharedString::from(format!("group-chart-{}", total.key.0)), label, total, &sum, GROUP_HOURS));
    }
    (drawn > 0).then(|| card(theme).child(card_title(theme, Icon::History, copy::ALL_TOGETHER)).child(grid))
}

/// A child: its mark, name and health, then its own numbers. Opens it.
fn child_card(theme: &Theme, child: &Resource, metrics: &[Metric], cx: &mut Context<Workspace>) -> impl IntoElement {
    let numbers = rollup::facts(&[child])
        .into_iter()
        .chain(metrics.iter().filter(|metric| metric.resource == child.id).map(|metric| (metric.label.clone(), format::metric(metric.value, metric.unit))));
    let mut lines = div().flex().flex_col().gap(px(4.0));
    let mut shown = 0;
    for (name, value) in numbers.take(CHILD_LINES) {
        shown += 1;
        lines = lines.child(
            div()
                .flex()
                .justify_between()
                .gap(px(8.0))
                .text_sm()
                .child(div().truncate().text_color(theme.text_muted).child(name))
                .child(mono(value).text_color(theme.text_primary)),
        );
    }
    if shown == 0 {
        lines = lines.child(div().text_sm().text_color(theme.text_muted).child(copy::NOTHING_TO_COUNT));
    }
    let (target, hover) = (child.id.clone(), theme.alpha_4);
    card(theme)
        .id(SharedString::from(format!("child-{}", child.id)))
        .flex_1()
        .min_w(px(CHILD_MIN))
        .gap(px(10.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(brand_mark(theme, child.brand.as_deref(), kind_icon(child.kind), ICON_SM, theme.text_secondary))
                .child(div().flex_1().min_w_0().truncate().text_sm().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(child.name.clone()))
                .child(dot(health_colors(theme, child.health).0)),
        )
        .child(lines)
        .on_click(cx.listener(move |this, _, _, cx| this.select(target.clone(), cx)))
}
