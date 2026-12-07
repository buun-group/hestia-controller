//! The dashboard editor's words: the inspector beside the canvas, the tools on each widget, and the choices.

/// The inspector's heading with no widget chosen.
pub const ADD_WIDGET: &str = "Add a widget";
/// Under it.
pub const ADD_WIDGET_LEAD: &str = "Pick one to place at the end of the page. Choose a widget on the canvas to change it.";
/// The empty slot at the end of the canvas.
pub const ADD_WIDGET_SLOT: &str = "Add a widget";
/// The dashboard's own settings, with no widget chosen.
pub const DASHBOARD_SETTINGS: &str = "Page";
/// The dashboard's name field.
pub const DASHBOARD_NAME: &str = "Name";
/// Leaves the chosen widget.
pub const WIDGET_DONE: &str = "Done";

/// The widget types, in the add list and the type choice.
pub const KIND_STAT: &str = "Number";
pub const KIND_GAUGE: &str = "Gauge";
pub const KIND_CHART: &str = "Chart";
pub const KIND_TABLE: &str = "Table";
pub const KIND_HEALTH: &str = "Health";
pub const KIND_ALERTS: &str = "Alerts";
pub const KIND_TEXT: &str = "Text";
/// What each type shows, under its name in the add list.
pub const KIND_STAT_LEAD: &str = "A count, or one reading combined";
pub const KIND_GAUGE_LEAD: &str = "One reading against its limit";
pub const KIND_CHART_LEAD: &str = "A reading over time";
pub const KIND_TABLE_LEAD: &str = "Resources as rows";
pub const KIND_HEALTH_LEAD: &str = "A dot for each resource";
pub const KIND_ALERTS_LEAD: &str = "What needs a look";
pub const KIND_TEXT_LEAD: &str = "A heading or a note";

/// Inspector fields.
pub const FIELD_TYPE: &str = "Type";
pub const FIELD_TITLE: &str = "Title";
pub const FIELD_TITLE_PLACEHOLDER: &str = "Shown above the widget";
pub const FIELD_WIDTH: &str = "Width";
pub const FIELD_FROM: &str = "From";
pub const FIELD_KIND: &str = "Kind";
pub const FIELD_MATCHES: &str = "Name matches";
pub const FIELD_NAME_PLACEHOLDER: &str = "Such as *-listener";
pub const FIELD_HEALTH: &str = "Health";
pub const FIELD_READING: &str = "Reading";
pub const FIELD_COMBINE: &str = "Combine";
pub const FIELD_RANGE: &str = "Range";
pub const FIELD_COLUMNS: &str = "Columns";
pub const FIELD_SEVERITY: &str = "Show";
pub const FIELD_TEXT: &str = "Words";
pub const FIELD_TEXT_PLACEHOLDER: &str = "A heading or a note";
/// A choice that leaves a filter off.
pub const ANY: &str = "Any";
/// The stat's reading choice that counts the resources instead.
pub const COUNT_THEM: &str = "Count them";
/// When nothing picked has a reading to offer.
pub const NO_READINGS: &str = "Nothing picked has readings. Change From or Kind.";

/// Widths, as shares of the row.
pub const WIDTH_QUARTER: &str = "Quarter";
pub const WIDTH_THIRD: &str = "Third";
pub const WIDTH_HALF: &str = "Half";
pub const WIDTH_TWO_THIRDS: &str = "Two thirds";
pub const WIDTH_FULL: &str = "Full";

/// How a number combines readings.
pub const COMBINE_SUM: &str = "Total";
pub const COMBINE_AVG: &str = "Average";
pub const COMBINE_MIN: &str = "Lowest";
pub const COMBINE_MAX: &str = "Highest";

/// Chart ranges.
pub const RANGE_HOUR: &str = "1h";
pub const RANGE_SIX: &str = "6h";
pub const RANGE_DAY: &str = "24h";
pub const RANGE_THREE_DAYS: &str = "3d";
pub const RANGE_WEEK: &str = "7d";

/// Table columns that are not readings.
pub const COLUMN_NAME: &str = "Name";
pub const COLUMN_HEALTH: &str = "Health";
pub const COLUMN_KIND: &str = "Kind";
pub const COLUMN_PROVIDER: &str = "From";

/// The alerts widget's floor.
pub const SEVERITY_WARNING: &str = "Warnings and up";
pub const SEVERITY_CRITICAL: &str = "Critical only";

/// The tools on a widget in the editor.
pub const MOVE_EARLIER: &str = "Move earlier";
pub const MOVE_LATER: &str = "Move later";
pub const NARROWER: &str = "Narrower";
pub const WIDER: &str = "Wider";
pub const REMOVE_WIDGET: &str = "Remove widget";

/// How many resources the chosen widget looks at.
pub fn picks(count: usize) -> String {
    match count {
        0 => "Picks nothing yet".to_owned(),
        1 => "Picks 1 resource".to_owned(),
        _ => format!("Picks {count} resources"),
    }
}
