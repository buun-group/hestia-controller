//! Every word the client shows that does not come from the daemon. Views take their copy from here, never inline, so
//! wording stays consistent and a translation later has one file to start from.

use hestia_core::ProviderKind;

mod brands;
mod commands;
mod credentials;
mod dashboards;
mod editor;
mod fleet;
mod gateway;
mod group;
mod guides;
mod jobs;
mod kinds;
mod links;
mod notifications;
mod reveal;
mod sessions;
mod settings;
mod sidebar;
mod terminal;

pub use brands::*;
pub use commands::*;
pub use credentials::*;
pub use dashboards::*;
pub use editor::*;
pub use fleet::*;
pub use gateway::*;
pub use group::*;
pub use guides::*;
pub use jobs::*;
pub use kinds::{agent_kind, agent_kind_hint, approval_status, health, provider_kind, resource_kind, step_kind, step_outcome, theme_preference};
pub use links::*;
pub use notifications::*;
pub use reveal::*;
pub use sessions::*;
pub use settings::*;
pub use sidebar::*;
pub use terminal::*;

/// The app's name.
pub const APP_NAME: &str = "Hestia";
/// The overview item in the sidebar.
pub const OVERVIEW: &str = "Overview";
/// The sidebar's categories.
pub const NAV_MONITORING: &str = "Monitoring";
pub const NAV_AUTOMATION: &str = "Automation";
pub const NAV_SETUP: &str = "Setup";
/// The overview's heading.
pub const OVERVIEW_TITLE: &str = "Your lab";
/// Under the overview's heading.
pub const OVERVIEW_LEAD: &str = "Every provider controllerd watches, as of its last poll.";
/// Summary tile: providers.
pub const TILE_PROVIDERS: &str = "Providers";
/// Summary tile: resources.
pub const TILE_RESOURCES: &str = "Resources";
/// Summary tile: resources needing a look.
pub const TILE_ATTENTION: &str = "Need a look";
/// Summary tile: running VMs.
pub const TILE_VMS: &str = "VMs running";
/// The activity card's heading.
pub const ACTIVITY: &str = "Recent activity";
/// The activity card with nothing in it.
pub const ACTIVITY_EMPTY: &str = "No actions yet. Every action you run is recorded here and in the daemon's audit log.";
/// The readings card.
pub const READINGS: &str = "Readings";
/// The facts card.
pub const DETAILS: &str = "Details";
/// The actions card.
pub const ACTIONS: &str = "Actions";
/// The actions card when there are none.
pub const ACTIONS_EMPTY: &str = "Nothing to run on this resource.";
/// Contains, in a resource's summary.
pub const CHILDREN: &str = "Contains";
/// While an action runs.
pub const RUNNING: &str = "Running";
/// Cancel a confirmation.
pub const CANCEL: &str = "Cancel";
/// The confirmation's warning line.
pub const CONFIRM_WARNING: &str = "This is recorded in the audit log.";
/// Connecting, before the first answer.
pub const CONNECTING: &str = "Connecting to controllerd";
/// The offline state's heading.
pub const OFFLINE_TITLE: &str = "controllerd is not answering";
/// The refused state's heading: something answered, but not to this window's key.
pub const REFUSED_TITLE: &str = "controllerd turned this window away";
/// The refused state's first line.
pub const REFUSED_LEAD: &str = "Something answered at this address but did not accept this window's key. Usually another controllerd holds the port.";
/// What to do when refused, in order.
pub const REFUSED_STEPS: [&str; 3] = [
    "Stop any other controllerd on this machine, such as pnpm dev or one running inside WSL.",
    "Close and reopen Hestia. It starts its own daemon once the port is free.",
    "Set HESTIA_API_TOKEN yourself? Check it matches the daemon's api-token file.",
];
/// Under the steps: the window keeps asking.
pub const REFUSED_RETRYING: &str = "This page checks again every few seconds.";
/// Ask the daemon again now.
pub const TRY_AGAIN: &str = "Try again";
/// Copy the daemon's address.
pub const COPY_ADDRESS: &str = "Copy address";
/// The banner when the daemon stops answering after it had answered.
pub const STALE: &str = "controllerd stopped answering. This is its last snapshot; it updates again once the daemon is back.";
/// The settings button and dialog.
pub const SETTINGS: &str = "Settings";
/// The theme setting.
pub const THEME: &str = "Theme";
/// Under the theme setting.
pub const THEME_HINT: &str = "Light or dark, on this computer.";
/// The reduced motion setting.
pub const REDUCE_MOTION: &str = "Reduce motion";
/// Under the reduced motion setting.
pub const REDUCE_MOTION_HINT: &str = "Hold the Hestia mark still while it loads, refreshes or updates.";
/// The refresh button.
pub const REFRESH: &str = "Refresh";
/// The overview's card before any device is connected.
pub const EMPTY_TITLE: &str = "Nothing connected yet";
/// What to do first.
pub const EMPTY_LEAD: &str =
    "Add your first device or service: a UniFi gateway, a Proxmox host, a k3s cluster, GitHub runners. Or import a manifest to set up many at once.";
/// The button that opens Connections.
pub const EMPTY_ADD: &str = "Add a device";
/// The help button: it opens the project on GitHub.
pub const HELP: &str = "Help and documentation";
/// Collapse the sidebar to its rail.
pub const COLLAPSE_SIDEBAR: &str = "Collapse sidebar";
/// Open the sidebar from its rail.
pub const EXPAND_SIDEBAR: &str = "Expand sidebar";
/// The pin on the peeking sidebar: it stays open.
pub const PIN_SIDEBAR: &str = "Keep sidebar open";
/// The pin on the open sidebar: it folds to icons.
pub const UNPIN_SIDEBAR: &str = "Fold sidebar to icons";
/// Fold every device in the sidebar shut.
pub const FOLD_ALL: &str = "Fold all";
/// Open every device in the sidebar.
pub const UNFOLD_ALL: &str = "Unfold all";
/// The sidebar's edge.
pub const RESIZE_SIDEBAR: &str = "Drag to resize. Double click to reset.";
/// Window controls.
pub const MINIMISE: &str = "Minimise";
/// Window controls.
pub const MAXIMISE: &str = "Maximise";
/// Window controls.
pub const RESTORE: &str = "Restore";
/// Window controls.
pub const CLOSE: &str = "Close";
/// The footer's logo, which opens the group site.
pub const BUUN_GROUP: &str = "Buun Group";
/// A provider whose poll failed.
pub const PROVIDER_DOWN: &str = "Last poll failed";

/// The agents item in the sidebar.
pub const AGENTS: &str = "AI agents";
/// The agents page's heading.
pub const AGENTS_TITLE: &str = "AI agents";
/// Under the agents page's heading.
pub const AGENTS_LEAD: &str = "Let Claude or another AI agent run your lab for you. Agents can read everything and run safe actions. \
Anything destructive waits for your approval here.";
/// The MCP endpoint's label.
pub const AGENTS_ENDPOINT: &str = "MCP endpoint";
/// The card that connects a new agent.
pub const CONNECT_AGENT: &str = "Connect an agent";
/// The token card's heading.
pub const TOKEN_TITLE: &str = "Finish setup";
/// The token card's warning.
pub const TOKEN_ONCE: &str = "The token in this setup is shown once. Copy it now. You can revoke it here at any time.";
/// Copy the setup snippet.
pub const COPY_SETUP: &str = "Copy setup";
/// After copying.
pub const COPIED: &str = "Copied";
/// Close the token card.
pub const DONE: &str = "Done";
/// The connected agents card.
pub const CONNECTED_AGENTS: &str = "Connected agents";
/// The connected agents card with nothing in it.
pub const AGENTS_EMPTY: &str = "No agents yet. Connect one above.";
/// An agent that never called.
pub const NEVER_USED: &str = "Not used yet";
/// Revoke an agent.
pub const REVOKE: &str = "Revoke";
/// Revoke, armed.
pub const REVOKE_CONFIRM: &str = "Revoke now";
/// The pending approvals' heading.
pub const APPROVALS: &str = "Waiting for your approval";
/// Approve an agent's request: it runs at once.
pub const APPROVE: &str = "Approve and run";
/// The code an approval takes.
pub const APPROVE_CODE: &str = "Reveal code, to approve";
/// Approve pressed with no code typed.
pub const APPROVE_NEEDS_CODE: &str = "Type your reveal code to approve. It shows the answer is yours and not an agent's. Set one in Settings, Security.";
/// Shows the exact content an approval would run.
pub const SHOW_CONTENT: &str = "Show all of it";
/// Hides it again.
pub const HIDE_CONTENT: &str = "Hide it";
/// Refuse an agent's request.
pub const DENY: &str = "Deny";
/// An approval without a reason.
pub const NO_REASON: &str = "The agent gave no reason.";
/// The decided approvals' heading.
pub const DECIDED: &str = "Recent decisions";

/// The connections item in the sidebar.
pub const CONNECTIONS: &str = "Connections";
/// Under the connections page's heading.
pub const CONNECTIONS_LEAD: &str = "The devices controllerd talks to. Add one with its address and key: the daemon tests it, pins its certificate \
and keeps the key in its own file. This app never stores it.";
/// The card that adds a device.
pub const ADD_DEVICE: &str = "Add a device";
/// The add form's name field.
pub const FIELD_NAME: &str = "Name";
/// The add form's address field.
pub const FIELD_URL: &str = "Address";
/// The placeholder in a key field.
pub const SECRET_PLACEHOLDER: &str = "Paste the key";
/// Test the form's connection.
pub const TEST_CONNECTION: &str = "Test connection";
/// While the daemon tests.
pub const TESTING: &str = "Testing";
/// While the daemon adds.
pub const ADDING: &str = "Adding";
/// The device showed its certificate or host key. Nothing was sent to it.
pub const ANSWERED: &str = "It answered. Your key has not been sent to it: compare the fingerprint first.";
/// The certificate line's label.
pub const CERTIFICATE: &str = "Certificate SHA-256";
/// Under the certificate: what to check before trusting it.
pub const CERTIFICATE_HINT: &str = "Check this matches the fingerprint the device shows (in Proxmox: the node, System, Certificates). \
Hestia accepts only this certificate from now on.";
/// Over plain HTTP to this machine, there is no certificate.
pub const NO_CERTIFICATE: &str = "Plain HTTP on this machine: no certificate to pin.";
/// Trust the certificate and add.
pub const TRUST_AND_ADD: &str = "Trust and add";
/// The connections list's heading.
pub const YOUR_CONNECTIONS: &str = "Your connections";
/// The connections list with nothing in it.
pub const CONNECTIONS_EMPTY: &str = "No connections yet. Add a device above.";
/// A connection from the config file.
pub const FROM_CONFIG: &str = "config.toml";
/// Remove a connection.
pub const REMOVE: &str = "Remove";
/// Remove, armed.
pub const REMOVE_CONFIRM: &str = "Remove now";
/// Trust a renewed certificate.
pub const TRUST_NEW: &str = "Trust new certificate";
/// Trust, armed.
pub const TRUST_NEW_CONFIRM: &str = "Trust it now";

/// What a test found, such as `Found 5 resources: pve1`.
#[must_use]
pub fn found(resources: usize, sample: &[String]) -> String {
    let noun = if resources == 1 { "resource" } else { "resources" };
    if sample.is_empty() { format!("Found {resources} {noun}.") } else { format!("Found {resources} {noun}: {}.", sample.join(", ")) }
}

/// A new agent's name: the kind, numbered from the second, such as `Claude Code 2`.
#[must_use]
pub fn agent_name(kind: &str, nth: usize) -> String {
    if nth <= 1 { kind.to_owned() } else { format!("{kind} {nth}") }
}

/// An approval's title, such as `Claude Code wants to reboot k3s-01`.
#[must_use]
pub fn approval_title(agent: &str, label: &str, resource: &str) -> String {
    format!("{agent} wants to {} {resource}", label.to_lowercase())
}

/// When an agent last called, such as `Last used 3m ago`.
#[must_use]
pub fn last_used(ago: &str) -> String {
    format!("Last used {ago}")
}

/// When an approval lapses, such as `Lapses in 28m`.
#[must_use]
pub fn lapses_in(left: &str) -> String {
    format!("Lapses in {left}")
}

/// The import card's heading.
pub const IMPORT_TITLE: &str = "Import a manifest";
/// Under the import card's heading.
pub const IMPORT_LEAD: &str =
    "Set up many connections, deployments and actions at once from a .yml file. Hestia checks it first and changes nothing until you apply.";
/// The import card's button.
pub const IMPORT_CHOOSE: &str = "Choose a file";
/// The path field, for a system without a file picker.
pub const IMPORT_PATH_PLACEHOLDER: &str = "Or type its path, such as ~/lab/hestia.yml";
/// Checks the typed path.
pub const IMPORT_CHECK: &str = "Check";
/// When the system has no file picker, as on WSL without a desktop portal.
pub const NO_FILE_PICKER: &str = "This system has no file picker. Type the file's path instead.";
/// The file picker's prompt.
pub const IMPORT_PROMPT: &str = "Import";
/// While the daemon checks a manifest.
pub const IMPORT_PLANNING: &str = "Checking the manifest";
/// Applies a planned manifest.
pub const IMPORT_APPLY: &str = "Apply";
/// Apply, armed: the next press confirms.
pub const IMPORT_APPLY_CONFIRM: &str = "Press again to apply";
/// While the daemon applies a manifest.
pub const IMPORT_APPLYING: &str = "Applying";
/// Under a plan with a failed step.
pub const IMPORT_FIX: &str = "Fix the steps marked Failed and choose the file again. Nothing was applied.";

/// Why an offered release is not installed: it is no newer than this window.
pub const UPDATE_NOT_NEWER: &str = "The daemon offered a release that is not newer than this app.";
/// No data folder to keep an installer in.
pub const UPDATE_NO_FOLDER: &str = "There is no home folder to save the update in.";
/// The saved installer is not the one that was checked.
pub const UPDATE_CHANGED: &str = "The file changed after it was checked, so it was not opened. Try again.";
/// The update button, when a newer release is out.
#[must_use]
pub fn update_available(version: &str) -> String {
    format!("Hestia {version} is out. Open the release")
}

/// Under a plan whose steps change what runs.
#[must_use]
pub fn import_confirm(changes: usize) -> String {
    let noun = if changes == 1 { "step changes" } else { "steps change" };
    format!("{changes} {noun} what runs. Apply asks you to press again to confirm.")
}

/// When the chosen file cannot be read.
#[must_use]
pub fn unreadable_file(reason: &str) -> String {
    format!("That file could not be read: {reason}.")
}

/// The confirmation's title, such as `Reboot U6 Pro Lounge?`.
#[must_use]
pub fn confirm_title(action: &str, resource: &str) -> String {
    format!("{action} {resource}?")
}

/// A provider card's subtitle, such as `Network, 16 resources`.
#[must_use]
pub fn provider_subtitle(kind: ProviderKind, resources: usize) -> String {
    let noun = if resources == 1 { "resource" } else { "resources" };
    format!("{}, {resources} {noun}", provider_kind(kind))
}
