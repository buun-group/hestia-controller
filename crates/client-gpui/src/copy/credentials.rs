//! The words of saved credentials: their card on the Connections page and the add form's picker.

/// The page, its sidebar row and its lead.
pub const CREDENTIALS_PAGE: &str = "Credentials";
pub const CREDENTIALS_LEAD: &str = "Users and keys you keep once, by name, and pick when you add a device instead of typing them again.";

/// The card.
pub const CREDENTIALS: &str = "Saved credentials";
pub const CREDENTIALS_HINT: &str = "Keep a user and key once, then pick them when you add a device. The daemon seals the key; this app never sees it again.";
pub const CREDENTIALS_NONE: &str = "No saved credentials yet.";
pub const CREDENTIAL_ADD: &str = "Save a credential";
pub const CREDENTIAL_NAME: &str = "Name";
pub const CREDENTIAL_NAME_PLACEHOLDER: &str = "Office Windows";
pub const CREDENTIAL_USER: &str = "User or account (optional)";
pub const CREDENTIAL_USER_PLACEHOLDER: &str = "administrator";
pub const CREDENTIAL_SECRET: &str = "Key or password";
pub const CREDENTIAL_SAVE: &str = "Save";
pub const CREDENTIAL_SAVING: &str = "Saving";
pub const CREDENTIAL_REMOVE: &str = "Remove";
/// What a credential with no user shows in place of one.
pub const CREDENTIAL_NO_USER: &str = "Key only";

/// The add form's picker.
pub const CREDENTIAL_PICK: &str = "Credentials";
pub const CREDENTIAL_TYPE: &str = "Type them";

/// The add form's key field, when a saved credential fills it.
#[must_use]
pub fn credential_uses(label: &str) -> String {
    format!("Uses the key saved in {label}.")
}
