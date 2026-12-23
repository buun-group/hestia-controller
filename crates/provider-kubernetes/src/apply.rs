//! Where a manifest object goes: its kind and API version mapped to the path server-side apply patches. Pure. Only
//! the kinds a home lab deploys are known; a Secret is refused, so a key never sits in a manifest file.

use serde_json::Value;

/// The namespace an object without one goes to.
const DEFAULT_NAMESPACE: &str = "default";

/// The kinds Hestia applies: kind, API version, plural, and whether it lives in a namespace.
const KINDS: [(&str, &str, &str, bool); 12] = [
    ("Namespace", "v1", "namespaces", false),
    ("ConfigMap", "v1", "configmaps", true),
    ("Service", "v1", "services", true),
    ("ServiceAccount", "v1", "serviceaccounts", true),
    ("PersistentVolumeClaim", "v1", "persistentvolumeclaims", true),
    ("Deployment", "apps/v1", "deployments", true),
    ("StatefulSet", "apps/v1", "statefulsets", true),
    ("DaemonSet", "apps/v1", "daemonsets", true),
    ("Job", "batch/v1", "jobs", true),
    ("CronJob", "batch/v1", "cronjobs", true),
    ("Ingress", "networking.k8s.io/v1", "ingresses", true),
    ("HorizontalPodAutoscaler", "autoscaling/v2", "horizontalpodautoscalers", true),
];

/// Where one object goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Its kind, such as `Deployment`.
    pub kind: String,
    /// Its namespace, empty for a cluster-wide kind.
    pub namespace: String,
    /// Its name.
    pub name: String,
    /// The path to patch, without the query.
    pub path: String,
}

impl Target {
    /// How the object reads to a person: `Deployment shop/web`.
    #[must_use]
    pub fn describe(&self) -> String {
        if self.namespace.is_empty() { format!("{} {}", self.kind, self.name) } else { format!("{} {}/{}", self.kind, self.namespace, self.name) }
    }
}

fn text<'a>(object: &'a Value, pointer: &str) -> &'a str {
    object.pointer(pointer).and_then(Value::as_str).unwrap_or_default()
}

/// True for text that is safe as one part of the path: lowercase letters, digits, dots inside and dashes, so a name can
/// never lead the request to another object. Empty is left to the caller.
fn plain_name(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.') && !text.starts_with('.') && !text.contains("..")
}

/// Where `object` goes, or why it cannot be applied.
///
/// # Errors
/// When it has no kind or name, is a Secret, or is a kind Hestia does not apply.
pub fn target(object: &Value) -> Result<Target, String> {
    let (kind, version, name) = (text(object, "/kind"), text(object, "/apiVersion"), text(object, "/metadata/name"));
    if kind.is_empty() || version.is_empty() || name.is_empty() {
        return Err("every object needs apiVersion, kind and metadata.name.".to_owned());
    }
    if kind == "Secret" {
        return Err(format!("{name} is a Secret. Keep keys out of manifests: create it with kubectl create secret, then refer to it by name."));
    }
    for (what, given) in [("name", name), ("namespace", text(object, "/metadata/namespace"))] {
        if !plain_name(given) {
            return Err(format!("{given:?} is not a {what} Kubernetes takes: use lowercase letters, digits, dots and dashes."));
        }
    }
    let Some((_, known_version, plural, namespaced)) = KINDS.iter().find(|(each, ..)| *each == kind) else {
        let known: Vec<&str> = KINDS.iter().map(|(each, ..)| *each).collect();
        return Err(format!("Hestia does not apply {kind} yet. It applies {}.", known.join(", ")));
    };
    if version != *known_version {
        return Err(format!("{kind} {name} has apiVersion {version}; Hestia applies {kind} as {known_version}."));
    }
    let group = if version == "v1" { "/api/v1".to_owned() } else { format!("/apis/{version}") };
    let namespace = if *namespaced {
        let given = text(object, "/metadata/namespace");
        if given.is_empty() { DEFAULT_NAMESPACE.to_owned() } else { given.to_owned() }
    } else {
        String::new()
    };
    let path = if *namespaced { format!("{group}/namespaces/{namespace}/{plural}/{name}") } else { format!("{group}/{plural}/{name}") };
    Ok(Target { kind: kind.to_owned(), namespace, name: name.to_owned(), path })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_deployment_goes_to_its_namespace_and_a_namespace_to_the_cluster() {
        let deployment = json!({ "apiVersion": "apps/v1", "kind": "Deployment", "metadata": { "name": "web", "namespace": "shop" } });
        assert_eq!(target(&deployment).map(|found| found.path), Ok("/apis/apps/v1/namespaces/shop/deployments/web".to_owned()));
        let namespace = json!({ "apiVersion": "v1", "kind": "Namespace", "metadata": { "name": "shop" } });
        assert_eq!(target(&namespace).map(|found| found.path), Ok("/api/v1/namespaces/shop".to_owned()));
        let service = json!({ "apiVersion": "v1", "kind": "Service", "metadata": { "name": "web" } });
        assert_eq!(target(&service).map(|found| found.describe()), Ok("Service default/web".to_owned()));
    }

    #[test]
    fn a_secret_or_an_unknown_kind_is_refused() {
        assert!(target(&json!({ "apiVersion": "v1", "kind": "Secret", "metadata": { "name": "db" } })).is_err());
        assert!(target(&json!({ "apiVersion": "example.com/v1", "kind": "Widget", "metadata": { "name": "w" } })).is_err());
        assert!(target(&json!({ "kind": "Deployment" })).is_err());
    }

    #[test]
    fn a_name_cannot_lead_the_request_elsewhere() {
        for name in ["../../kube-system/configmaps/x", "web?force=false", "web/scale", "web%2f..", "..", "Web"] {
            assert!(target(&json!({ "apiVersion": "v1", "kind": "ConfigMap", "metadata": { "name": name } })).is_err(), "{name}");
            assert!(target(&json!({ "apiVersion": "v1", "kind": "ConfigMap", "metadata": { "name": "web", "namespace": name } })).is_err(), "{name}");
        }
        assert!(target(&json!({ "apiVersion": "v1", "kind": "ConfigMap", "metadata": { "name": "kube-root-ca.crt" } })).is_ok());
    }
}
