//! Saved credentials: a user name and a key or password the owner keeps once, by name, and picks when adding a
//! connection instead of typing them again. The daemon seals the key with the rest; no answer carries it. A connection
//! added with one takes its own copy of the key.

use serde::{Deserialize, Serialize};

/// One saved credential, without its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialInfo {
    /// Its id, made from its name.
    pub id: String,
    /// Its name, such as `Office Windows`.
    pub label: String,
    /// The user or account it signs in as, when it has one.
    pub user: Option<String>,
    /// When it was saved, in Unix milliseconds.
    pub created_at: u64,
}

/// The answer to `GET /v1/credentials`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialsResponse {
    /// Every saved credential, oldest first.
    pub credentials: Vec<CredentialInfo>,
}

/// A credential to save. Carries the key, so the client drops it once the daemon answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialRequest {
    /// Its name.
    pub label: String,
    /// The user or account, when it has one.
    pub user: Option<String>,
    /// The key or password.
    pub secret: String,
}
