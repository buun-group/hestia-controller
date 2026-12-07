//! The sidebar's words for renaming a connection and choosing what it shows.

/// A sidebar connection's name, on hover.
pub const RENAME_HINT: &str = "Double click to rename";
/// The rename field, when emptied.
pub const RENAME_PLACEHOLDER: &str = "Name";
/// The toast when the daemon refuses a new name.
pub const RENAME_FAILED: &str = "Could not rename it";
/// The cog on a connection's row.
pub const CHOOSE_ROWS: &str = "Choose what shows";
/// Over the rows while choosing.
pub const CHOOSE_ROWS_HINT: &str = "Hide what you do not need here. Press the cog again when done.";
/// The eye on a shown row, while choosing.
pub const HIDE_ROW: &str = "Hide from the sidebar";
/// The eye on a hidden row, while choosing.
pub const SHOW_ROW: &str = "Show in the sidebar";
