//! The manifest file: what it may hold and how it is read. A manifest sets up many things at once, in order:
//! connections first, then deployments onto them, then actions. It never holds a key: a connection names the
//! environment variable the daemon reads its key from, so the file can live in git. `docs/manifests.md` shows one.

use serde::Deserialize;
use serde_json::Value;

use crate::error::DaemonError;

/// The manifest version this daemon reads.
pub const VERSION: u32 = 1;
/// The largest manifest read, so a pasted file cannot exhaust memory.
pub const MAX_BYTES: usize = 1024 * 1024;
/// The most steps one manifest may hold.
const MAX_STEPS: usize = 500;

/// A whole manifest.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Always 1 for now.
    pub version: u32,
    /// Connections to add.
    #[serde(default)]
    pub connections: Vec<Connection>,
    /// Objects to create or update on a connection.
    #[serde(default)]
    pub deploy: Vec<Deploy>,
    /// Actions to run.
    #[serde(default)]
    pub actions: Vec<Step>,
}

/// One connection to add.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    /// Its adapter, such as `kubernetes`.
    pub adapter: String,
    /// The words the UI shows for it.
    pub label: String,
    /// Its address. GitHub's may be left out.
    #[serde(default)]
    pub url: Option<String>,
    /// The account, when the adapter takes one.
    #[serde(default)]
    pub account: Option<String>,
    /// The environment variable on the daemon's machine that holds its key; left out only for the machine the daemon
    /// runs on (`adapter: host`, `url: local`).
    #[serde(default)]
    pub secret_env: String,
    /// The certificate's SHA-256, for an adapter that pins one.
    #[serde(default)]
    pub fingerprint: Option<String>,
}

/// Objects to put on one connection.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deploy {
    /// The connection, by id or label.
    pub connection: String,
    /// The objects, such as Kubernetes manifests, as the adapter reads them.
    pub objects: Vec<Value>,
}

/// One action to run.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The resource id, such as `pve:qemu/101`.
    pub resource: String,
    /// The action id, such as `start`.
    pub action: String,
}

impl Manifest {
    /// How many steps it holds.
    pub fn steps(&self) -> usize {
        self.connections.len() + self.deploy.iter().map(|deploy| deploy.objects.len()).sum::<usize>() + self.actions.len()
    }
}

/// Reads a manifest from YAML (JSON is YAML too).
///
/// # Errors
/// When it is too large, is not YAML, holds a field it should not (such as a key), names another version, or holds
/// too many steps. Each error says what to change.
pub fn parse(yaml: &str) -> Result<Manifest, DaemonError> {
    if yaml.len() > MAX_BYTES {
        return Err(DaemonError::Invalid(format!("the manifest is over {} KiB. Split it into smaller files.", MAX_BYTES / 1024)));
    }
    if yaml.trim().is_empty() {
        return Err(DaemonError::Invalid("the manifest is empty.".to_owned()));
    }
    let manifest: Manifest = serde_saphyr::from_str(yaml).map_err(|error| {
        let text = error.to_string();
        let hint = if text.contains("`secret`") { " Keys never go in a manifest: set secret_env to the environment variable that holds it." } else { "" };
        DaemonError::Invalid(format!("the manifest could not be read: {text}.{hint}"))
    })?;
    if manifest.version != VERSION {
        return Err(DaemonError::Invalid(format!("the manifest says version {}; this daemon reads version {VERSION}.", manifest.version)));
    }
    if manifest.steps() > MAX_STEPS {
        return Err(DaemonError::Invalid(format!("the manifest has {} steps; split it so each has at most {MAX_STEPS}.", manifest.steps())));
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
version: 1
connections:
  - adapter: kubernetes
    label: k3s
    url: https://k3s.lan:6443
    secret_env: HESTIA_K3S_TOKEN
    fingerprint: "AB:CD"
deploy:
  - connection: k3s
    objects:
      - apiVersion: apps/v1
        kind: Deployment
        metadata: { name: web, namespace: shop }
        spec: { replicas: 2 }
actions:
  - resource: "pve:qemu/101"
    action: start
"#;

    #[test]
    fn a_manifest_reads_in_order() -> Result<(), DaemonError> {
        let manifest = parse(EXAMPLE)?;
        assert_eq!(manifest.steps(), 3);
        assert_eq!(manifest.connections.first().map(|connection| connection.secret_env.as_str()), Some("HESTIA_K3S_TOKEN"));
        let replicas = manifest.deploy.first().and_then(|deploy| deploy.objects.first()).and_then(|object| object.pointer("/spec/replicas")).cloned();
        assert_eq!(replicas, Some(Value::from(2)));
        Ok(())
    }

    #[test]
    fn the_shipped_example_reads() -> Result<(), DaemonError> {
        let manifest = parse(include_str!("../../../examples/manifests/lab.yml"))?;
        assert_eq!((manifest.connections.len(), manifest.steps()), (3, 8));
        Ok(())
    }

    #[test]
    fn a_key_in_the_file_is_refused() {
        let leaky = "version: 1\nconnections:\n  - adapter: github\n    label: gh\n    secret_env: X\n    secret: ghp_abc\n";
        let refused = parse(leaky).map_err(|error| error.to_string());
        assert!(refused.as_ref().is_err_and(|text| text.contains("secret_env")), "{refused:?}");
    }

    #[test]
    fn another_version_or_an_empty_file_is_refused() {
        assert!(parse("version: 2\n").is_err());
        assert!(parse("   ").is_err());
        assert!(parse("version: 1\nsurprise: true\n").is_err());
    }
}
