//! The words for the reveal code: the settings section, the eye on a row, and the secret it shows. Part of `copy.rs`.

/// The settings section's title.
pub const REVEAL_CODE: &str = "Reveal code";
/// Under the title: what the code is for.
pub const REVEAL_CODE_HINT: &str = "Asked before a saved password or key is shown. Five wrong tries lock it for 15 minutes.";
/// The state when a code is set.
pub const REVEAL_SET: &str = "Set";
/// The state when none is.
pub const REVEAL_NOT_SET: &str = "Not set";
/// The field for the code in use, to change it.
pub const CURRENT_CODE: &str = "Current code";
/// The field for the new code.
pub const NEW_CODE: &str = "New code";
/// The new code's placeholder.
pub const CODE_PLACEHOLDER: &str = "At least 6 characters";
/// Saves the code.
pub const SAVE_CODE: &str = "Save code";
/// After it is saved.
pub const CODE_SAVED: &str = "Code saved.";
/// A code that is too short.
pub const CODE_TOO_SHORT: &str = "The code needs at least 6 characters.";
/// The code prompt's field.
pub const ENTER_CODE: &str = "Reveal code";
/// The eye's tooltip, and the prompt's button.
pub const SHOW_SECRET: &str = "Show secret";
/// Hides the secret.
pub const HIDE_SECRET: &str = "Hide";
/// While the daemon checks the code.
pub const CHECKING: &str = "Checking";
/// Under the prompt.
pub const REVEAL_AUDITED: &str = "Every reveal is written to the audit log.";
/// When no code is set yet.
pub const SET_CODE_FIRST: &str = "Set a reveal code in Settings first.";
/// Under a shown secret.
pub const SECRET_HIDES: &str = "Hides in 30 seconds.";
/// Copies the secret.
pub const COPY: &str = "Copy";
