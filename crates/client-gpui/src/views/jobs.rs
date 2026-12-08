//! The Active jobs page: one row for each resource at work now, from any adapter. Each row shows its logo, its name,
//! where it runs, its kind, how long it has run and what it costs in CPU and memory; a click opens the resource.

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::format;
use crate::jobs::{Active, active};
use crate::theme::Theme;
use crate::views::kit::{ICON_MD, ICON_XS, brand_mark, card, gauge, gauge_ink, icon, kind_icon, mono, pill};
use crate::workspace::Workspace;

/// The width of the time and readings columns, so rows line up.
const COLUMN: f32 = 120.0;
/// The size of a row's logo.
const LOGO: f32 = 20.0;

/// The page.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let now = workspace.snapshot.polled_at;
    let jobs = active(&workspace.snapshot);
    let header = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::JOBS))
        .child(div().text_color(theme.text_muted).child(copy::JOBS_LEAD));
    let mut list = card(theme).gap(px(4.0));
    if jobs.is_empty() {
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .py(px(6.0))
                .child(icon(Icon::Runner, ICON_MD, theme.text_muted))
                .child(div().text_color(theme.text_secondary).child(copy::JOBS_NONE)),
        );
    }
    for job in &jobs {
        list = list.child(row(theme, job, now, cx));
    }
    div().flex().flex_col().gap(px(20.0)).child(header).child(list)
}

/// One job.
pub fn row(theme: &Theme, job: &Active<'_>, now: u64, cx: &mut Context<Workspace>) -> impl IntoElement {
    let resource = job.resource;
    let kind = resource.job.as_ref().map(|job| job.kind);
    let started = resource.job.as_ref().and_then(|job| job.started_ms);
    let place = [job.machine.clone(), Some(job.provider.info.label.clone())].into_iter().flatten().collect::<Vec<_>>().join("  ·  ");
    let target = resource.id.clone();
    let time = started.map_or_else(|| copy::JOB_STARTED_UNKNOWN.to_owned(), |at| format::running_for(at, now));
    div()
        .id(SharedString::from(format!("job-{}", resource.id)))
        .flex()
        .items_center()
        .gap(px(14.0))
        .px(px(10.0))
        .py(px(10.0))
        .rounded(px(8.0))
        .cursor_pointer()
        .hover(|row| row.bg(theme.alpha_6))
        .child(brand_mark(theme, resource.brand.as_deref(), kind_icon(resource.kind), LOGO, theme.text_secondary))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(div().truncate().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(resource.name.clone()))
                .child(div().truncate().text_xs().text_color(theme.text_muted).child(format!("{} {place}", copy::JOB_ON))),
        )
        .children(kind.map(|kind| pill(copy::job_kind(kind), theme.text_secondary, theme.alpha_6)))
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(6.0))
                .w(px(COLUMN))
                .child(icon(Icon::Timer, ICON_XS, theme.text_muted))
                .child(mono(time).text_sm().text_color(theme.text_secondary)),
        )
        .child(reading(theme, Icon::Cpu, job.cpu))
        .child(reading(theme, Icon::Memory, job.memory))
        .on_click(cx.listener(move |this, _, _, cx| this.select(target.clone(), cx)))
}

/// A reading in its column: its value, and a thin gauge when it has a most.
fn reading(theme: &Theme, glyph: Icon, metric: Option<&hestia_core::Metric>) -> impl IntoElement {
    let mut column = div().flex().flex_col().gap(px(4.0)).w(px(COLUMN));
    let Some(metric) = metric else {
        return column.child(div().text_sm().text_color(theme.text_muted).text_right().child(copy::JOB_NO_READING));
    };
    // The amount alone: the gauge under it shows the share, and "of 32 GB" would not fit the column.
    let value = format::metric(metric.value, metric.unit);
    column = column.child(
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(6.0))
            .child(icon(glyph, ICON_XS, theme.text_muted))
            .child(mono(value).text_sm().text_color(theme.text_primary).truncate()),
    );
    if let Some(max) = metric.max {
        let fraction = format::fraction(metric.value, max);
        column = column.child(gauge(theme, fraction, gauge_ink(theme, fraction)));
    }
    column
}
