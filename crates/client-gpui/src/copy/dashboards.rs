//! The Dashboards page's words, and the starter dashboard New dashboard makes.

/// The page, in the sidebar and as its title.
pub const DASHBOARDS: &str = "Dashboards";
/// Under the title.
pub const DASHBOARDS_LEAD: &str = "Pages built from the data Hestia already has. Arrange widgets on the canvas, or ask an agent over MCP to write one.";
/// Makes one from the starter.
pub const NEW_DASHBOARD: &str = "New dashboard";
/// Makes one from YAML on the clipboard.
pub const PASTE_DASHBOARD: &str = "New from clipboard";
/// Turns the canvas into the editor.
pub const EDIT_DASHBOARD: &str = "Edit";
/// Leaves the editor.
pub const STOP_EDITING: &str = "Done";
/// Copies the YAML.
pub const COPY_YAML: &str = "Copy YAML";
/// Removes the open dashboard.
pub const REMOVE_DASHBOARD: &str = "Remove";
/// The same button, waiting for the second press.
pub const REMOVE_DASHBOARD_CONFIRM: &str = "Press again to remove";
/// When there are none yet.
pub const DASHBOARDS_EMPTY: &str = "No dashboards yet. New dashboard starts one from your machines; an agent can write one with save_dashboard.";
/// When the clipboard holds no text.
pub const DASHBOARD_CLIPBOARD_EMPTY: &str = "The clipboard holds no YAML. Copy a dashboard first.";
/// The toast's detail after Copy YAML.
pub const DASHBOARD_YAML: &str = "The dashboard's YAML";
/// A widget whose selector matches nothing, or whose reading is missing.
pub const WIDGET_EMPTY: &str = "Nothing matches yet";
/// The alerts widget with nothing open.
pub const WIDGET_NO_ALERTS: &str = "No open alerts";
/// Widget headings when the YAML gives none.
pub const WIDGET_STAT: &str = "Stat";
pub const WIDGET_TABLE: &str = "Resources";
pub const WIDGET_HEALTH: &str = "Health";
pub const WIDGET_ALERTS: &str = "Alerts";

/// What New dashboard makes: a page for every machine, to change from there.
pub const DASHBOARD_STARTER: &str = "# A Hestia dashboard. Build it on the canvas, or have an agent write it.
# Every widget, and how to pick resources: docs/dashboards.md, or ask an agent to read dashboard_guide.
name: My lab
columns: 12
widgets:
  - type: stat
    title: Machines
    span: 3
    select: { kind: host }
  - type: stat
    title: Down
    span: 3
    select: { health: down }
  - type: stat
    title: Busiest CPU
    span: 3
    select: { kind: host }
    metric: cpu
    reduce: max
  - type: stat
    title: Containers
    span: 3
    select: { kind: host }
    metric: containers
    reduce: sum
  - type: chart
    title: CPU, last day
    span: 6
    select: { kind: host }
    metric: cpu
    hours: 24
  - type: chart
    title: Memory, last day
    span: 6
    select: { kind: host }
    metric: memory
    hours: 24
  - type: table
    title: Disks
    span: 6
    select: { kind: disk }
    columns: [provider, name, used]
  - type: alerts
    span: 6
";
