//! The History card on a resource's page: each reading as a calm area chart over the last hour, day or week, with
//! its low and high. Hovering a chart marks the nearest sample and shows its value and age.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    Bounds, Context, FontWeight, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, SharedString, Styled, TextAlign, TextRun, Window, canvas, div, fill,
    font, point, prelude::*, px, size,
};
use hestia_core::{Metric, ResourceId, Unit};
use hestia_proto::Series;

use crate::assets::Icon;
use crate::copy;
use crate::format;
use crate::history::RANGES;
use crate::theme::{FONT_MONO, Theme};
use crate::views::kit::{card, card_title, empty_state, metric_label, mono, skeleton};
use crate::workspace::Workspace;

/// A chart's height.
const HEIGHT: f32 = 76.0;
/// The line's width.
const LINE: f32 = 1.5;
/// Guide lines across a chart.
const GUIDES: usize = 3;
/// Room kept above a free-ranging series' high and below its low, as a share of its span.
const HEADROOM: f64 = 0.12;
/// The hover dot's size and the hover label's text size and padding.
const DOT: f32 = 7.0;
const LABEL_TEXT: f32 = 11.0;
const LABEL_PAD: f32 = 6.0;
/// An hour, in milliseconds.
const HOUR_MS: u64 = 3_600_000;
/// The fewest samples worth a line.
const MIN_SAMPLES: usize = 2;
/// The skeleton charts drawn while the history loads.
const WAITING_CHARTS: usize = 2;
/// A chart's narrowest width.
const CHART_MIN_WIDTH: f32 = 260.0;

/// The card, or nothing when the resource has no readings.
pub fn render(workspace: &Workspace, theme: &Theme, id: &ResourceId, readings: &[&Metric], cx: &mut Context<Workspace>) -> Option<impl IntoElement> {
    if readings.is_empty() {
        return None;
    }
    let history = &workspace.history;
    let mine = history.resource.as_ref() == Some(id);
    let header = div().flex().items_center().justify_between().child(card_title(theme, Icon::History, copy::HISTORY)).child(ranges(history.hours, theme, cx));
    let mut body = card(theme).child(header);
    if let Some(problem) = history.problem.as_ref().filter(|_| mine) {
        return Some(body.child(div().text_sm().text_color(theme.danger).child(problem.clone())));
    }
    let mut grid = div().flex().flex_wrap().gap(px(20.0));
    let mut drawn = 0;
    for metric in readings {
        let Some(series) = history.series.iter().find(|series| mine && series.key == metric.key.0) else { continue };
        if series.samples.len() < MIN_SAMPLES {
            continue;
        }
        drawn += 1;
        grid = grid.child(chart(theme, SharedString::from(format!("chart-{}", metric.key.0)), metric_label(theme, metric), metric, series, history.hours));
    }
    let waiting = drawn == 0 && (history.loading || !mine);
    body = if waiting {
        let still = workspace.chrome.prefs.reduce_motion;
        body.child(div().flex().flex_wrap().gap(px(20.0)).children((0..WAITING_CHARTS).map(|nth| {
            div()
                .flex_1()
                .min_w(px(CHART_MIN_WIDTH))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(skeleton(theme, ("chart-wait-label", nth), Some(90.0), 10.0, still))
                .child(skeleton(theme, ("chart-wait", nth), None, HEIGHT, still))
        })))
    } else if drawn == 0 {
        body.child(empty_state(theme, Icon::History, copy::HISTORY_EMPTY))
    } else {
        body.child(grid)
    };
    Some(body)
}

/// The range choice: 1h, 24h, 7d.
fn ranges(chosen: u64, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let hover_ink = theme.text_primary;
    div().flex().p(px(2.0)).rounded(px(7.0)).bg(theme.alpha_6).children(RANGES.map(|hours| {
        let on = hours == chosen;
        div()
            .id(SharedString::from(format!("range-{hours}")))
            .px(px(10.0))
            .h(px(24.0))
            .flex()
            .items_center()
            .rounded(px(5.0))
            .cursor_pointer()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { theme.text_primary } else { theme.text_muted })
            .when(on, |option| option.bg(theme.surface_card).shadow(theme.shadow_card()))
            .when(!on, |option| option.hover(move |style| style.text_color(hover_ink)))
            .child(copy::history_range(hours))
            .on_click(cx.listener(move |this, _, _, cx| this.set_history_range(hours, cx)))
    }))
}

/// One reading's chart under `label` (its element id `id`): its value, the area, and its low and high under it. The
/// dashboards' chart widget draws one for each resource.
pub fn chart(theme: &Theme, id: SharedString, label: impl IntoElement, metric: &Metric, series: &Series, hours: u64) -> impl IntoElement {
    let values = series.samples.iter().map(|(_, value)| *value);
    let low = values.clone().fold(f64::INFINITY, f64::min);
    let high = values.fold(f64::NEG_INFINITY, f64::max);
    let (floor, ceiling) = scale(low, high, metric.unit, metric.max);
    let now = now_ms();
    // A history shorter than the range (a machine added an hour ago, on the 24h view) starts at its first sample, so
    // the line fills the chart instead of hugging its right edge.
    let first = series.samples.first().map_or(0, |(at, _)| *at);
    let start = now.saturating_sub(hours * HOUR_MS).max(first.min(now.saturating_sub(1)));
    let samples = series.samples.clone();
    let unit = metric.unit;
    let (line, wash, guide, plate, plate_text) = (theme.chart_line(), theme.chart_wash(), theme.chart_grid(), theme.action_primary, theme.action_primary_text);
    let area = canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let to_point = |at: u64, value: f64| point(x_at(bounds, at, start, now), y_at(bounds, value, floor, ceiling));
            for step in 1..=GUIDES {
                #[expect(clippy::cast_precision_loss, reason = "a handful of guide lines")]
                let y = bounds.top() + bounds.size.height * (step as f32 / (GUIDES + 1) as f32);
                window.paint_quad(fill(Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(1.0))), guide));
            }
            let points: Vec<_> = samples.iter().map(|&(at, value)| to_point(at, value)).collect();
            paint_area(window, &points, bounds, wash);
            paint_line(window, &points, line);
            let mouse = window.mouse_position();
            if bounds.contains(&mouse)
                && let Some((index, spot)) =
                    points.iter().enumerate().min_by(|a, b| f32::from((a.1.x - mouse.x).abs()).total_cmp(&f32::from((b.1.x - mouse.x).abs())))
            {
                window.paint_quad(fill(Bounds::new(point(spot.x, bounds.top()), size(px(1.0), bounds.size.height)), line.opacity(0.35)));
                window.paint_quad(fill(Bounds::centered_at(*spot, size(px(DOT), px(DOT))), line).corner_radii(px(DOT / 2.0)));
                let (at, value) = samples[index];
                let words = format!("{}  {}", format::metric(value, unit), format::ago(at, now));
                paint_label(window, cx, &words, *spot, bounds, plate, plate_text);
            }
        },
    )
    .size_full();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .flex_1()
        .min_w(px(CHART_MIN_WIDTH))
        .child(div().flex().justify_between().text_sm().child(label).child(mono(format::metric(metric.value, metric.unit)).text_color(theme.text_primary)))
        .child(div().id(id).h(px(HEIGHT)).w_full().on_mouse_move(|_, window, _| window.refresh()).on_hover(|_, window, _| window.refresh()).child(area))
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(theme.text_muted)
                .child(copy::history_since(hours))
                .child(copy::history_low_high(&format::metric(low, metric.unit), &format::metric(high, metric.unit))),
        )
}

/// The value range a chart spans: from 0 for usage and counts (to the most when there is one, 100 for a percent),
/// otherwise the series' own low to high with a little room either side.
fn scale(low: f64, high: f64, unit: Unit, max: Option<f64>) -> (f64, f64) {
    let span = (high - low).abs().max(f64::EPSILON);
    let from_zero = matches!(unit, Unit::Percent | Unit::Bytes | Unit::BytesPerSecond | Unit::Count) && low >= 0.0;
    let floor = if from_zero { 0.0 } else { low - span * HEADROOM };
    let ceiling = match (unit, max) {
        (Unit::Percent, _) => 100.0_f64.max(high),
        (_, Some(max)) if max > 0.0 => max.max(high),
        _ => high + span * HEADROOM,
    };
    if ceiling > floor { (floor, ceiling) } else { (floor, floor + 1.0) }
}

#[expect(clippy::cast_precision_loss, clippy::cast_possible_truncation, reason = "a point on screen")]
fn x_at(bounds: Bounds<Pixels>, at: u64, start: u64, now: u64) -> Pixels {
    let share = at.saturating_sub(start) as f64 / now.saturating_sub(start).max(1) as f64;
    bounds.left() + bounds.size.width * share.clamp(0.0, 1.0) as f32
}

#[expect(clippy::cast_possible_truncation, reason = "a point on screen")]
fn y_at(bounds: Bounds<Pixels>, value: f64, floor: f64, ceiling: f64) -> Pixels {
    let share = ((value - floor) / (ceiling - floor)).clamp(0.0, 1.0);
    bounds.bottom() - bounds.size.height * share as f32
}

fn paint_area(window: &mut Window, points: &[gpui::Point<Pixels>], bounds: Bounds<Pixels>, wash: Hsla) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
    let mut path = PathBuilder::fill();
    path.move_to(point(first.x, bounds.bottom()));
    for spot in points {
        path.line_to(*spot);
    }
    path.line_to(point(last.x, bounds.bottom()));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, wash);
    }
}

fn paint_line(window: &mut Window, points: &[gpui::Point<Pixels>], ink: Hsla) {
    let Some(first) = points.first() else { return };
    let mut path = PathBuilder::stroke(px(LINE));
    path.move_to(*first);
    for spot in &points[1..] {
        path.line_to(*spot);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

/// The hover label: the sample's value and age on the dark plate, above the dot, kept inside the chart.
fn paint_label(window: &mut Window, cx: &mut gpui::App, words: &str, spot: gpui::Point<Pixels>, bounds: Bounds<Pixels>, plate: Hsla, ink: Hsla) {
    let run = TextRun { len: words.len(), font: font(FONT_MONO), color: ink, background_color: None, underline: None, strikethrough: None };
    let shaped = window.text_system().shape_line(words.to_owned().into(), px(LABEL_TEXT), &[run], None);
    let (width, height) = (shaped.width + px(LABEL_PAD * 2.0), px(LABEL_TEXT + LABEL_PAD * 1.6));
    let left = (spot.x - width / 2.0).clamp(bounds.left(), (bounds.right() - width).max(bounds.left()));
    let top = (spot.y - height - px(DOT)).max(bounds.top() - height - px(2.0));
    window.paint_quad(fill(Bounds::new(point(left, top), size(width, height)), plate).corner_radii(px(5.0)));
    let _ = shaped.paint(point(left + px(LABEL_PAD), top + px(LABEL_PAD * 0.8)), px(LABEL_TEXT), TextAlign::Left, None, window, cx);
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_starts_at_zero_and_a_percent_ends_at_a_hundred() {
        assert_eq!(scale(20.0, 40.0, Unit::Percent, None), (0.0, 100.0));
        assert_eq!(scale(2.0, 8.0, Unit::Bytes, Some(16.0)), (0.0, 16.0));
    }

    #[test]
    fn a_temperature_spans_its_own_range() {
        let (floor, ceiling) = scale(40.0, 50.0, Unit::Celsius, None);
        assert!(floor < 40.0 && floor > 35.0);
        assert!(ceiling > 50.0 && ceiling < 55.0);
    }

    #[test]
    fn a_flat_series_still_has_height() {
        let (floor, ceiling) = scale(0.0, 0.0, Unit::Count, None);
        assert!(ceiling > floor);
    }
}
