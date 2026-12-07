//! Reading a dashboard's YAML and checking it, before it is kept: the shape (unknown fields and widget types are
//! refused, so a typo is caught), then the numbers (spans, ranges, limits). Each error says what to fix, and the YAML
//! parser's own errors say the line. Pure, so it is tested without a database.

use hestia_proto::{Dashboard, HISTORY_MAX_HOURS, MAX_COLUMNS, MAX_NAME, MAX_SOURCE, MAX_WIDGETS, Widget};

use crate::error::DaemonError;

/// A percent's whole, for a gauge's thresholds.
const PERCENT: f64 = 100.0;

/// The dashboard `source` describes, once it passes every check.
///
/// # Errors
/// [`DaemonError::Invalid`] naming the first problem and how to fix it.
pub fn parse(source: &str) -> Result<Dashboard, DaemonError> {
    if source.trim().is_empty() {
        return Err(invalid("the dashboard is empty. Start with name: and widgets:."));
    }
    if source.len() > MAX_SOURCE {
        return Err(invalid(&format!("the dashboard is {} bytes; the most is {MAX_SOURCE}.", source.len())));
    }
    let dashboard: Dashboard =
        serde_saphyr::from_str(source).map_err(|error| invalid(&format!("the dashboard could not be read: {}", error.to_string().trim_end())))?;
    let name = dashboard.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(invalid(&format!("give the dashboard a name of 1 to {MAX_NAME} characters.")));
    }
    if dashboard.columns == 0 || dashboard.columns > MAX_COLUMNS {
        return Err(invalid(&format!("columns is {}; give 1 to {MAX_COLUMNS}.", dashboard.columns)));
    }
    if dashboard.widgets.len() > MAX_WIDGETS {
        return Err(invalid(&format!("the dashboard has {} widgets; the most is {MAX_WIDGETS}.", dashboard.widgets.len())));
    }
    for (index, widget) in dashboard.widgets.iter().enumerate() {
        check_widget(widget, dashboard.columns).map_err(|why| invalid(&format!("widget {} ({}): {why}", index + 1, kind(widget))))?;
    }
    Ok(dashboard)
}

/// The problem with one widget, if it has one.
fn check_widget(widget: &Widget, columns: u8) -> Result<(), String> {
    if let Some(span) = widget.span()
        && (span == 0 || span > columns)
    {
        return Err(format!("span is {span}; give 1 to {columns}, the grid's columns."));
    }
    match widget {
        Widget::Gauge(gauge) => {
            needs_metric(&gauge.metric)?;
            let (warn, critical) = (gauge.warn.unwrap_or(0.0), gauge.critical.unwrap_or(PERCENT));
            if !(0.0..=PERCENT).contains(&warn)
                || !(0.0..=PERCENT).contains(&critical)
                || (gauge.warn.is_some() && gauge.critical.is_some() && warn >= critical)
            {
                return Err("warn and critical are percents from 0 to 100, warn below critical.".to_owned());
            }
            Ok(())
        }
        Widget::Chart(chart) => {
            needs_metric(&chart.metric)?;
            if let Some(hours) = chart.hours
                && (hours == 0 || hours > HISTORY_MAX_HOURS)
            {
                return Err(format!("hours is {hours}; give 1 to {HISTORY_MAX_HOURS}."));
            }
            if chart.limit == Some(0) {
                return Err("limit is 0; give at least 1.".to_owned());
            }
            Ok(())
        }
        Widget::Stat(stat) => stat.metric.as_deref().map_or(Ok(()), needs_metric),
        Widget::Table(table) if table.limit == Some(0) => Err("limit is 0; give at least 1.".to_owned()),
        Widget::Alerts(alerts) if alerts.limit == Some(0) => Err("limit is 0; give at least 1.".to_owned()),
        Widget::Text(note) if note.text.trim().is_empty() => Err("text is empty.".to_owned()),
        Widget::Table(_) | Widget::Alerts(_) | Widget::Text(_) | Widget::Health(_) => Ok(()),
    }
}

fn needs_metric(metric: &str) -> Result<(), String> {
    if metric.trim().is_empty() { Err("metric is empty; give a reading's key, such as cpu.".to_owned()) } else { Ok(()) }
}

/// The widget's type, as the YAML spells it.
fn kind(widget: &Widget) -> &'static str {
    match widget {
        Widget::Stat(_) => "stat",
        Widget::Gauge(_) => "gauge",
        Widget::Chart(_) => "chart",
        Widget::Table(_) => "table",
        Widget::Health(_) => "health",
        Widget::Alerts(_) => "alerts",
        Widget::Text(_) => "text",
    }
}

fn invalid(why: &str) -> DaemonError {
    DaemonError::Invalid(why.to_owned())
}

#[cfg(test)]
mod tests {
    use hestia_core::{Health, ResourceKind};
    use hestia_proto::{DEFAULT_COLUMNS, Reduce};

    use super::*;

    const EXAMPLE: &str = "
name: Lab overview
widgets:
  - type: stat
    title: Machines down
    span: 3
    select: { kind: host, health: down }
  - type: stat
    title: Average CPU
    span: 3
    select: { kind: host }
    metric: cpu
    reduce: max
  - type: chart
    span: 6
    select: { kind: host }
    metric: cpu
    hours: 24
  - type: table
    span: 12
    select: { kind: pod, name: '*-listener' }
    columns: [provider, name, health, Phase]
  - type: text
    text: Hello
";

    #[test]
    fn the_example_reads_with_its_defaults() -> Result<(), DaemonError> {
        let dashboard = parse(EXAMPLE)?;
        assert_eq!((dashboard.name.as_str(), dashboard.columns, dashboard.widgets.len()), ("Lab overview", DEFAULT_COLUMNS, 5));
        let Widget::Stat(down) = &dashboard.widgets[0] else { return Err(invalid("first widget is not a stat")) };
        assert_eq!((down.select.kind, down.select.health), (Some(ResourceKind::Host), Some(Health::Down)));
        let Widget::Stat(cpu) = &dashboard.widgets[1] else { return Err(invalid("second widget is not a stat")) };
        assert_eq!(cpu.reduce, Some(Reduce::Max));
        Ok(())
    }

    #[test]
    fn a_typo_or_an_unknown_type_is_refused() {
        let typo = parse("name: x\nwidgets:\n  - type: stat\n    titel: oops\n");
        assert!(matches!(typo, Err(DaemonError::Invalid(why)) if why.contains("titel")));
        let unknown = parse("name: x\nwidgets:\n  - type: pie\n");
        assert!(matches!(unknown, Err(DaemonError::Invalid(why)) if why.contains("pie")));
    }

    #[test]
    fn numbers_out_of_range_name_the_widget() {
        let wide = parse("name: x\ncolumns: 4\nwidgets:\n  - type: health\n    span: 6\n");
        assert!(matches!(wide, Err(DaemonError::Invalid(why)) if why.starts_with("widget 1 (health): span is 6")));
        let long = parse("name: x\nwidgets:\n  - type: chart\n    metric: cpu\n    hours: 999\n");
        assert!(matches!(long, Err(DaemonError::Invalid(why)) if why.contains("hours is 999")));
        assert!(matches!(parse("  "), Err(DaemonError::Invalid(_))));
        assert!(matches!(parse("name: ''\n"), Err(DaemonError::Invalid(_))));
    }
}
