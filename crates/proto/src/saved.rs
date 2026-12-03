//! What the owner sets on saved things: the icon a connection or SSH login shows, and the reveal code that lets the
//! owner see a kept secret again. A secret only ever comes back through `POST /v1/reveal/secret`, with the code.

use serde::{Deserialize, Serialize};

/// The most characters an icon name has, such as `logo:terraform` or `icon:server`.
pub const ICON_MAX: usize = 40;
/// The fewest characters a reveal code has.
pub const REVEAL_CODE_MIN: usize = 6;

/// A saved thing, by kind and id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Saved {
    /// A connection.
    Connection(String),
    /// An SSH login.
    Shell(String),
}

/// `PUT /v1/icons`: the icon a saved thing shows, or none for its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconRequest {
    /// What it is set on.
    pub target: Saved,
    /// The icon's name, `logo:<brand>` or `icon:<glyph>`; none for the default.
    pub icon: Option<String>,
}

/// The answer to `GET /v1/reveal`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealStatus {
    /// True once the owner has set a code.
    pub set: bool,
    /// Seconds until a code may be tried again, after too many wrong ones.
    pub locked_seconds: Option<u64>,
}

/// `PUT /v1/reveal`: sets the reveal code, or changes it with the current one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealCodeRequest {
    /// The new code, at least [`REVEAL_CODE_MIN`] characters.
    pub code: String,
    /// The code set now, when there is one.
    pub current: Option<String>,
}

/// `POST /v1/reveal/secret`: a kept secret, for the code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealRequest {
    /// The reveal code.
    pub code: String,
    /// Whose secret.
    pub target: Saved,
}

/// The answer to `POST /v1/reveal/secret`. The client shows it briefly, then drops it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealResponse {
    /// The secret: a key, a token or a password.
    pub secret: String,
}

/// True when `icon` is a name the daemon keeps: `logo:` or `icon:`, then lowercase letters, digits and dashes.
#[must_use]
pub fn valid_icon(icon: &str) -> bool {
    let name = icon.strip_prefix("logo:").or_else(|| icon.strip_prefix("icon:"));
    icon.len() <= ICON_MAX && name.is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_names_are_checked_and_targets_read_plainly() -> Result<(), serde_json::Error> {
        assert!(valid_icon("logo:terraform") && valid_icon("icon:hard-drives"));
        assert!(!valid_icon("terraform") && !valid_icon("logo:") && !valid_icon("logo:../x") && !valid_icon(&format!("icon:{}", "a".repeat(40))));
        assert_eq!(serde_json::to_string(&Saved::Shell("lab".to_owned()))?, r#"{"kind":"shell","id":"lab"}"#);
        Ok(())
    }
}
