//! Connections: the devices the daemon talks to. The owner adds one in the app with its address and key; the daemon
//! tests it, pins the device's certificate, and keeps the key in its own owner-only file. The key goes to the daemon
//! and never comes back: no answer here carries one.

use hestia_core::ProviderKind;
use serde::{Deserialize, Serialize};

/// An adapter the daemon can connect, and the words the add form shows for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterSpec {
    /// Its id, such as `proxmox`.
    pub id: String,
    /// Its name, such as `Proxmox VE`.
    pub label: String,
    /// Its family.
    pub kind: ProviderKind,
    /// An example address, such as `https://pve.lan:8006`.
    pub url_example: String,
    /// The account field's label, such as `API token ID`, when the adapter takes one.
    pub account: Option<String>,
    /// An example account, such as `hestia@pve!controller`.
    pub account_example: Option<String>,
    /// The secret field's label, such as `API token secret`.
    pub secret: String,
    /// Where the owner makes the key, in a sentence or two.
    pub help: String,
    /// The product, for its logo: `proxmox`, `kubernetes`, `github`. A daemon older than this field sends none.
    #[serde(default)]
    pub brand: Option<String>,
}

/// The answer to `GET /v1/adapters`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdaptersResponse {
    /// Every adapter this build can connect from the app.
    pub adapters: Vec<AdapterSpec>,
}

/// Where a connection came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionSource {
    /// Added in the app; the daemon keeps its key. Can be removed in the app.
    App,
    /// A `[providers]` table in `config.toml`. Changed there, not in the app.
    Config,
}

/// One connection, without its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionInfo {
    /// Its provider id, the prefix of every resource id it owns.
    pub id: String,
    /// Its adapter.
    pub adapter: String,
    /// The words the UI shows for it.
    pub label: String,
    /// The device's address, when it has one.
    pub url: Option<String>,
    /// The account it signs in as, when the adapter takes one.
    pub account: Option<String>,
    /// The pinned certificate's SHA-256, when the address is HTTPS.
    pub fingerprint: Option<String>,
    /// Where it came from.
    pub source: ConnectionSource,
    /// When it was added in the app, in Unix milliseconds; 0 for one from the config.
    pub created_at: u64,
    /// The icon the owner chose, such as `logo:terraform`; none for its adapter's logo.
    #[serde(default)]
    pub icon: Option<String>,
    /// The saved SSH login it is reached through, if any.
    #[serde(default)]
    pub via: Option<String>,
}

/// The answer to `GET /v1/connections`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionsResponse {
    /// Every connection, config first, then the app's oldest first.
    pub connections: Vec<ConnectionInfo>,
    /// Where `hestia-reporter` sends readings, when the daemon listens for them.
    #[serde(default)]
    pub reporter: Option<ReporterEndpoint>,
}

/// The daemon's reporter port: what `hestia-reporter install` needs besides the connection's id and key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReporterEndpoint {
    /// The port, on every address the daemon's machine has.
    pub port: u16,
    /// The SHA-256 of the port's certificate, in hex, for the reporter to pin.
    pub fingerprint: String,
    /// The address other machines reach the daemon at, from `[reporters] address`; none when it is not set.
    #[serde(default)]
    pub address: Option<String>,
}

/// What `hestia-reporter` sends to `POST /v1/report/{id}`, with the connection's key as the bearer token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportRequest {
    /// The probe script's output, as the daemon would read it over SSH.
    pub output: String,
    /// The most seconds the reporter waits between reports, when it sends only on change; older reporters send none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u64>,
}

/// A connection to test or add. Carries the key, so the client drops it once the daemon answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionRequest {
    /// The adapter.
    pub adapter: String,
    /// The words the UI shows for it.
    pub label: String,
    /// The device's address.
    pub url: String,
    /// The account, when the adapter takes one.
    pub account: Option<String>,
    /// The key or password.
    pub secret: String,
    /// The certificate to accept. A test without one learns it; an add over HTTPS needs the one its test showed.
    pub fingerprint: Option<String>,
    /// A saved SSH login to reach the device through, for one only that machine can see.
    #[serde(default)]
    pub via: Option<String>,
    /// A saved credential whose user and key fill an empty account and secret.
    #[serde(default)]
    pub credential: Option<String>,
    /// The owner's reveal code, to use a saved credential at an address it was not used at
    /// before; the daemon asks for it with `423 Locked`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// The answer to `POST /v1/connections/test`. A test without a fingerprint only reads the one the device shows, before
/// any key is sent, so it finds no resources; the key is tried once the owner trusts the fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestResponse {
    /// The certificate the device showed, for the owner to trust; none over plain HTTP.
    pub fingerprint: Option<String>,
    /// How many resources the daemon found.
    pub resources: usize,
    /// The names of the first few top-level resources, such as the nodes.
    pub sample: Vec<String>,
}

/// `PATCH /v1/connections/{id}`: renames a connection added in the app. Its id, and so its history, stay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameRequest {
    /// The new name, as the sidebar shows it.
    pub label: String,
}

/// `POST /v1/connections/{id}/trust`: pins a new certificate after the device's was renewed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustRequest {
    /// The new certificate's SHA-256, as the device showed it.
    pub fingerprint: String,
}
