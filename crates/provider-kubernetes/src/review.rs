//! What applying an object would really do, for the owner to read before approving it. Pure, and read from the exact
//! object that is applied. It lists what an object reaches (the host, other namespaces, secrets, the network) and
//! errs towards saying more: a field it does not know is shown and marked, never skipped.

use hestia_core::Effect;
use serde_json::{Map, Value};

use crate::apply;

/// The longest value shown on one line; the full content is beside it.
const MAX_VALUE: usize = 300;
/// Namespaces the cluster itself runs in.
const SYSTEM_NAMESPACES: [&str; 3] = ["kube-system", "kube-public", "kube-node-lease"];
/// Labels on a namespace that loosen what its pods may do.
const POD_SECURITY: &str = "pod-security.kubernetes.io/";
/// Fields of a pod that change only where or how long it runs, listed as ordinary facts.
const POD_PLAIN: [&str; 14] = [
    "restartPolicy",
    "terminationGracePeriodSeconds",
    "activeDeadlineSeconds",
    "nodeSelector",
    "nodeName",
    "affinity",
    "topologySpreadConstraints",
    "dnsPolicy",
    "hostname",
    "subdomain",
    "enableServiceLinks",
    "readinessGates",
    "schedulerName",
    "imagePullSecrets",
];
/// Fields of a pod the review reads itself.
const POD_READ: [&str; 11] = [
    "containers",
    "initContainers",
    "volumes",
    "hostNetwork",
    "hostPID",
    "hostIPC",
    "serviceAccountName",
    "serviceAccount",
    "automountServiceAccountToken",
    "securityContext",
    "shareProcessNamespace",
];
/// Fields of a container that say nothing a person must weigh.
const CONTAINER_PLAIN: [&str; 7] =
    ["name", "resources", "imagePullPolicy", "workingDir", "terminationMessagePath", "terminationMessagePolicy", "restartPolicy"];
/// Fields of a container the review reads itself.
const CONTAINER_READ: [&str; 12] =
    ["image", "command", "args", "env", "envFrom", "ports", "volumeMounts", "securityContext", "livenessProbe", "readinessProbe", "startupProbe", "lifecycle"];
/// Kinds of volume that stay inside the cluster and hold no key.
const PLAIN_VOLUMES: [&str; 5] = ["configMap", "emptyDir", "persistentVolumeClaim", "downwardAPI", "ephemeral"];
/// Fields of a workload that only say how it is rolled out.
const WORKLOAD_PLAIN: [&str; 17] = [
    "template",
    "jobTemplate",
    "selector",
    "strategy",
    "updateStrategy",
    "minReadySeconds",
    "revisionHistoryLimit",
    "progressDeadlineSeconds",
    "paused",
    "serviceName",
    "podManagementPolicy",
    "persistentVolumeClaimRetentionPolicy",
    "backoffLimit",
    "ttlSecondsAfterFinished",
    "concurrencyPolicy",
    "startingDeadlineSeconds",
    "suspend",
];

/// Every fact about `object` the owner should read, what it is first.
#[must_use]
pub fn effects(object: &Value) -> Vec<Effect> {
    let mut out = Vec::new();
    let kind = text(object, "/kind");
    match apply::target(object) {
        Ok(target) => {
            out.push(Effect::note("Object", &target.describe()));
            if SYSTEM_NAMESPACES.contains(&target.namespace.as_str()) || SYSTEM_NAMESPACES.contains(&target.name.as_str()) {
                out.push(Effect::risk("System namespace", "The cluster itself runs there. A change can break the cluster or take it over."));
            }
        }
        Err(reason) => out.push(Effect::risk("Unknown", &format!("Hestia cannot say what this does and will not apply it: {reason}"))),
    }
    metadata(&mut out, object);
    match kind {
        "Deployment" | "StatefulSet" | "DaemonSet" | "Job" => workload(&mut out, object, kind, "/spec/template"),
        "CronJob" => workload(&mut out, object, kind, "/spec/jobTemplate/spec/template"),
        "Service" => service(&mut out, object),
        "Ingress" => ingress(&mut out, object),
        "ConfigMap" => {
            for part in ["data", "binaryData"] {
                if let Some(data) = object[part].as_object() {
                    out.push(Effect::note("Sets", &data.keys().map(String::as_str).collect::<Vec<_>>().join(", ")));
                }
            }
            rest(&mut out, "", object, &["data", "binaryData", "immutable"]);
        }
        "ServiceAccount" => {
            rest(&mut out, "", object, &["automountServiceAccountToken"]);
            out.push(Effect::note("Grants", "Nothing by itself; roles bound to it decide what it can do."));
        }
        "PersistentVolumeClaim" => {
            out.push(Effect::note("Storage", &short(&object["spec"])));
            rest(&mut out, "", object, &["spec"]);
        }
        "HorizontalPodAutoscaler" => {
            out.push(Effect::note("Scales", &short(&object["spec"])));
            rest(&mut out, "", object, &["spec"]);
        }
        _ => rest(&mut out, "", object, &[]),
    }
    out
}

fn text<'a>(object: &'a Value, pointer: &str) -> &'a str {
    object.pointer(pointer).and_then(Value::as_str).unwrap_or_default()
}

/// A value on one line, cut when long.
fn short(value: &Value) -> String {
    let full = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    if full.chars().count() <= MAX_VALUE {
        return full;
    }
    format!("{} (cut here; the full content has the rest)", full.chars().take(MAX_VALUE).collect::<String>())
}

/// Marks every field of `value` that is not in `known`. At the top, the fields every object has are known.
fn rest(out: &mut Vec<Effect>, what: &str, value: &Value, known: &[&str]) {
    let top = what.is_empty();
    match value {
        Value::Null => {}
        Value::Object(fields) => {
            for (field, value) in fields {
                if known.contains(&field.as_str()) || (top && matches!(field.as_str(), "apiVersion" | "kind" | "metadata")) {
                    continue;
                }
                let path = if top { field.clone() } else { format!("{what}.{field}") };
                out.push(Effect::risk("Also sets", &format!("{path}: {}", short(value))));
            }
        }
        other => out.push(Effect::risk("Unreadable", &format!("{what}: {}", short(other)))),
    }
}

fn metadata(out: &mut Vec<Effect>, object: &Value) {
    let none = Map::new();
    let labels = object.pointer("/metadata/labels").and_then(Value::as_object).unwrap_or(&none);
    for (name, value) in labels.iter().filter(|(name, _)| name.starts_with(POD_SECURITY)) {
        out.push(Effect::risk("Pod security", &format!("{name}: {}", short(value))));
    }
    let annotations = object.pointer("/metadata/annotations").and_then(Value::as_object).unwrap_or(&none);
    for (name, value) in annotations {
        // An ingress controller runs what some annotations say, so none passes unmarked there.
        let fact = format!("{name}: {}", short(value));
        out.push(if text(object, "/kind") == "Ingress" { Effect::risk("Annotation", &fact) } else { Effect::note("Annotation", &fact) });
    }
    rest(out, "metadata", &object["metadata"], &["name", "namespace", "labels", "annotations"]);
}

fn workload(out: &mut Vec<Effect>, object: &Value, kind: &str, template: &str) {
    let spec = &object["spec"];
    if kind == "DaemonSet" {
        out.push(Effect::risk("Runs on", "Every node of the cluster."));
    }
    for (field, label) in [("replicas", "Copies"), ("schedule", "Schedule"), ("parallelism", "At once"), ("completions", "Runs")] {
        if !spec[field].is_null() {
            out.push(Effect::note(label, &short(&spec[field])));
        }
    }
    let known: Vec<&str> = WORKLOAD_PLAIN
        .into_iter()
        .chain([
            "replicas",
            "schedule",
            "parallelism",
            "completions",
            "timeZone",
            "successfulJobsHistoryLimit",
            "failedJobsHistoryLimit",
            "volumeClaimTemplates",
        ])
        .collect();
    rest(out, "spec", spec, &known);
    rest(out, "", object, &["spec"]);
    for claim in spec["volumeClaimTemplates"].as_array().into_iter().flatten() {
        out.push(Effect::note("Storage", &short(claim)));
    }
    let Some(template) = object.pointer(template) else {
        out.push(Effect::risk("Unreadable", "It names no pod template, so Hestia cannot say what it runs."));
        return;
    };
    pod(out, &template["spec"]);
    rest(out, "template", template, &["spec", "metadata"]);
    if let Some(annotations) = template.pointer("/metadata/annotations").and_then(Value::as_object) {
        for (name, value) in annotations {
            out.push(Effect::note("Pod annotation", &format!("{name}: {}", short(value))));
        }
    }
}

/// True unless a field is missing or plainly off, so an odd value counts as on.
fn on(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false))
}

fn pod(out: &mut Vec<Effect>, spec: &Value) {
    for (field, words) in [
        ("hostNetwork", "Uses the node's own network: it can listen on and reach what the node can."),
        ("hostPID", "Sees and can signal every process on the node."),
        ("hostIPC", "Shares memory with every process on the node."),
    ] {
        if on(&spec[field]) {
            out.push(Effect::risk("Host access", words));
        }
    }
    let account = [text(spec, "/serviceAccountName"), text(spec, "/serviceAccount")].into_iter().find(|name| !name.is_empty());
    let mounts = spec["automountServiceAccountToken"] != Value::Bool(false);
    match account {
        Some(name) => out.push(Effect::risk("Service account", &format!("Runs as {name}, with every right that account has in the cluster."))),
        None if mounts => out.push(Effect::note("Service account", "The namespace's default one.")),
        None => {}
    }
    security(out, "The pod", &spec["securityContext"]);
    if on(&spec["shareProcessNamespace"]) {
        out.push(Effect::note("Processes", "Its containers see one another's processes."));
    }
    let mut any = false;
    for group in ["initContainers", "containers"] {
        match &spec[group] {
            Value::Null => {}
            Value::Array(containers) => {
                for each in containers {
                    any = true;
                    container(out, each);
                }
            }
            other => out.push(Effect::risk("Unreadable", &format!("{group}: {}", short(other)))),
        }
    }
    if !any {
        out.push(Effect::risk("Unreadable", "It names no container, so Hestia cannot say what it runs."));
    }
    match &spec["volumes"] {
        Value::Null => {}
        Value::Array(volumes) => volumes.iter().for_each(|each| volume(out, each)),
        other => out.push(Effect::risk("Unreadable", &format!("volumes: {}", short(other)))),
    }
    for field in POD_PLAIN {
        if !spec[field].is_null() {
            out.push(Effect::note(field, &short(&spec[field])));
        }
    }
    rest(out, "pod", spec, &[&POD_READ[..], &POD_PLAIN[..]].concat());
}

fn container(out: &mut Vec<Effect>, spec: &Value) {
    let name = match text(spec, "/name") {
        "" => "A container",
        name => name,
    };
    match text(spec, "/image") {
        "" => out.push(Effect::risk("Image", &format!("{name} names no image."))),
        image => out.push(Effect::note("Image", &format!("{name} runs {image}"))),
    }
    for field in ["command", "args"] {
        if !spec[field].is_null() {
            out.push(Effect::note(if field == "command" { "Command" } else { "Arguments" }, &format!("{name}: {}", short(&spec[field]))));
        }
    }
    security(out, name, &spec["securityContext"]);
    for variable in list(&spec["env"]) {
        let from = &variable["valueFrom"];
        if from.is_null() {
            out.push(Effect::note("Variable", &format!("{name}: {} = {}", text(variable, "/name"), short(&variable["value"]))));
        } else if from["configMapKeyRef"].is_object() || from["fieldRef"].is_object() || from["resourceFieldRef"].is_object() {
            out.push(Effect::note("Variable", &format!("{name}: {} from {}", text(variable, "/name"), short(from))));
        } else {
            out.push(Effect::risk("Reads a secret", &format!("{name}: {} from {}", text(variable, "/name"), short(from))));
        }
    }
    for source in list(&spec["envFrom"]) {
        let fact = format!("{name}: every key of {}", short(source));
        out.push(if source["secretRef"].is_null() { Effect::note("Variables", &fact) } else { Effect::risk("Reads a secret", &fact) });
    }
    for port in list(&spec["ports"]) {
        if on(&port["hostPort"]) {
            out.push(Effect::risk("Host port", &format!("{name} opens port {} on the node itself.", short(&port["hostPort"]))));
        } else {
            out.push(Effect::note("Port", &format!("{name}: {}", short(&port["containerPort"]))));
        }
    }
    for mount in list(&spec["volumeMounts"]) {
        let fact = format!("{name}: {} at {}", text(mount, "/name"), text(mount, "/mountPath"));
        match text(mount, "/mountPropagation") {
            "" | "None" => out.push(Effect::note("Mounts", &fact)),
            how => out.push(Effect::risk("Mounts", &format!("{fact}, shared with the node ({how})"))),
        }
    }
    for hook in ["livenessProbe", "readinessProbe", "startupProbe", "lifecycle"] {
        if !spec[hook].is_null() {
            out.push(Effect::note(hook, &format!("{name}: {}", short(&spec[hook]))));
        }
    }
    rest(out, name, spec, &[&CONTAINER_READ[..], &CONTAINER_PLAIN[..]].concat());
}

/// The items of a list, or the value itself when it is something else, so a malformed one is still shown.
fn list(value: &Value) -> Vec<&Value> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    }
}

/// The security settings that give something away. One that only takes rights away is not listed.
fn security(out: &mut Vec<Effect>, who: &str, context: &Value) {
    let Some(fields) = context.as_object() else { return rest(out, "securityContext", context, &[]) };
    for (field, value) in fields {
        let fact = match field.as_str() {
            "privileged" if on(value) => format!("{who} is privileged: it has the node's root rights."),
            "allowPrivilegeEscalation" if on(value) => format!("{who} may gain more rights than it started with."),
            "capabilities" => {
                rest(out, &format!("{who} capabilities"), value, &["add", "drop"]);
                let added = list(&value["add"]);
                if added.is_empty() {
                    continue;
                }
                format!("{who} gets the Linux capabilities {}.", added.into_iter().map(short).collect::<Vec<_>>().join(", "))
            }
            "runAsUser" | "runAsGroup" if value.as_i64().is_some_and(|id| id > 0) => continue,
            "runAsUser" => format!("{who} runs as root."),
            "runAsGroup" => format!("{who} runs in the root group."),
            "runAsNonRoot" | "readOnlyRootFilesystem" if value.is_boolean() => continue,
            "privileged" | "allowPrivilegeEscalation" | "fsGroup" | "fsGroupChangePolicy" | "supplementalGroups" | "supplementalGroupsPolicy" => continue,
            "seccompProfile" | "appArmorProfile" if text(value, "/type") == "RuntimeDefault" => continue,
            _ => format!("{who} sets {field}: {}", short(value)),
        };
        out.push(Effect::risk("Security", &fact));
    }
}

fn volume(out: &mut Vec<Effect>, spec: &Value) {
    let name = text(spec, "/name");
    let Some(fields) = spec.as_object() else { return rest(out, "volume", spec, &[]) };
    for (kind, source) in fields.iter().filter(|(field, _)| *field != "name") {
        out.push(match kind.as_str() {
            "hostPath" => Effect::risk("Host folder", &format!("{name} is {} on the node itself.", short(&source["path"]))),
            "secret" => Effect::risk("Reads a secret", &format!("{name} holds {}", short(source))),
            "projected" => Effect::risk("Projected volume", &format!("{name}: {}", short(source))),
            kind if PLAIN_VOLUMES.contains(&kind) => Effect::note("Volume", &format!("{name}: {kind} {}", short(source))),
            kind => Effect::risk("Volume", &format!("{name}: {kind} {}", short(source))),
        });
    }
}

fn service(out: &mut Vec<Effect>, object: &Value) {
    let spec = &object["spec"];
    match text(spec, "/type") {
        "" | "ClusterIP" => out.push(Effect::note("Reachable", "Inside the cluster only.")),
        "NodePort" => out.push(Effect::risk("Reachable", "From the network, on a port of every node.")),
        "LoadBalancer" => out.push(Effect::risk("Reachable", "From the network, on an address the load balancer gives it.")),
        other => out.push(Effect::risk("Reachable", &format!("{other} {}", text(spec, "/externalName")))),
    }
    for port in list(&spec["ports"]) {
        out.push(Effect::note("Port", &short(port)));
    }
    out.push(Effect::note("Sends to", &short(&spec["selector"])));
    rest(out, "spec", spec, &["type", "ports", "selector", "clusterIP", "sessionAffinity", "ipFamilyPolicy", "ipFamilies", "externalName"]);
    rest(out, "", object, &["spec"]);
}

fn ingress(out: &mut Vec<Effect>, object: &Value) {
    let spec = &object["spec"];
    out.push(Effect::risk("Reachable", "From wherever the cluster's ingress is, which can be the internet."));
    for rule in list(&spec["rules"]) {
        out.push(Effect::note("Route", &short(rule)));
    }
    for field in ["defaultBackend", "tls", "ingressClassName"] {
        if !spec[field].is_null() {
            out.push(Effect::note(field, &short(&spec[field])));
        }
    }
    rest(out, "spec", spec, &["rules", "defaultBackend", "tls", "ingressClassName"]);
    rest(out, "", object, &["spec"]);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn risks(object: &Value) -> Vec<String> {
        effects(object).into_iter().filter(|effect| effect.risk).map(|effect| format!("{}: {}", effect.label, effect.value)).collect()
    }

    fn deployment(pod: &Value) -> Value {
        json!({ "apiVersion": "apps/v1", "kind": "Deployment", "metadata": { "name": "web", "namespace": "shop" },
            "spec": { "replicas": 2, "selector": { "matchLabels": { "app": "web" } }, "template": { "metadata": { "labels": { "app": "web" } }, "spec": pod } } })
    }

    #[test]
    fn an_ordinary_deployment_carries_no_risk() {
        let object = deployment(&json!({ "containers": [{ "name": "web", "image": "nginx:1.29", "ports": [{ "containerPort": 80 }],
            "securityContext": { "privileged": false, "allowPrivilegeEscalation": false, "runAsUser": 1000, "capabilities": { "drop": ["ALL"] } } }] }));
        assert_eq!(risks(&object), Vec::<String>::new());
        let shown = effects(&object);
        assert!(shown.contains(&Effect::note("Object", "Deployment shop/web")));
        assert!(shown.contains(&Effect::note("Image", "web runs nginx:1.29")));
        assert!(shown.contains(&Effect::note("Copies", "2")));
    }

    #[test]
    fn everything_that_reaches_the_node_is_marked() {
        let cases = [
            (json!({ "hostNetwork": true, "containers": [{ "name": "a", "image": "i" }] }), "Host access"),
            (json!({ "hostPID": true, "containers": [{ "name": "a", "image": "i" }] }), "Host access"),
            (json!({ "hostIPC": "true", "containers": [{ "name": "a", "image": "i" }] }), "Host access"),
            (json!({ "serviceAccountName": "admin", "containers": [{ "name": "a", "image": "i" }] }), "Runs as admin"),
            (json!({ "containers": [{ "name": "a", "image": "i", "securityContext": { "privileged": true } }] }), "is privileged"),
            (
                json!({ "initContainers": [{ "name": "a", "image": "i", "securityContext": { "privileged": true } }], "containers": [{ "name": "b", "image": "i" }] }),
                "is privileged",
            ),
            (json!({ "containers": [{ "name": "a", "image": "i", "securityContext": { "capabilities": { "add": ["SYS_ADMIN"] } } }] }), "SYS_ADMIN"),
            (json!({ "containers": [{ "name": "a", "image": "i", "securityContext": { "runAsUser": 0 } }] }), "runs as root"),
            (json!({ "containers": [{ "name": "a", "image": "i", "securityContext": { "allowPrivilegeEscalation": true } }] }), "gain more rights"),
            (json!({ "containers": [{ "name": "a", "image": "i", "securityContext": { "procMount": "Unmasked" } }] }), "procMount"),
            (json!({ "containers": [{ "name": "a", "image": "i", "ports": [{ "containerPort": 80, "hostPort": 80 }] }] }), "Host port"),
            (json!({ "containers": [{ "name": "a", "image": "i" }], "volumes": [{ "name": "root", "hostPath": { "path": "/" } }] }), "root is / on the node"),
            (json!({ "containers": [{ "name": "a", "image": "i" }], "volumes": [{ "name": "k", "secret": { "secretName": "db" } }] }), "Reads a secret"),
            (json!({ "containers": [{ "name": "a", "image": "i", "envFrom": [{ "secretRef": { "name": "db" } }] }] }), "Reads a secret"),
            (
                json!({ "containers": [{ "name": "a", "image": "i", "env": [{ "name": "P", "valueFrom": { "secretKeyRef": { "name": "db", "key": "p" } } }] }] }),
                "Reads a secret",
            ),
        ];
        for (pod, wanted) in cases {
            let found = risks(&deployment(&pod));
            assert_eq!(found.len(), 1, "{pod} gave {found:?}");
            assert!(found[0].contains(wanted), "{wanted} is missing from {found:?}");
        }
    }

    #[test]
    fn a_cron_job_and_a_daemon_set_are_read_as_deeply() {
        let pod = json!({ "spec": { "hostPID": true, "containers": [{ "name": "a", "image": "i" }] } });
        let cron = json!({ "apiVersion": "batch/v1", "kind": "CronJob", "metadata": { "name": "n" },
            "spec": { "schedule": "* * * * *", "jobTemplate": { "spec": { "template": pod.clone() } } } });
        assert!(risks(&cron).iter().any(|risk| risk.starts_with("Host access")));
        let daemon =
            json!({ "apiVersion": "apps/v1", "kind": "DaemonSet", "metadata": { "name": "n", "namespace": "kube-system" }, "spec": { "template": pod } });
        let found = risks(&daemon);
        assert!(found.iter().any(|risk| risk.contains("Every node")) && found.iter().any(|risk| risk.starts_with("System namespace")), "{found:?}");
    }

    #[test]
    fn what_is_not_known_is_shown_and_marked() {
        let widget = json!({ "apiVersion": "example.com/v1", "kind": "Widget", "metadata": { "name": "w" }, "spec": { "x": 1 } });
        let found = risks(&widget);
        assert!(found[0].starts_with("Unknown") && found.iter().any(|risk| risk.contains("spec: {\"x\":1}")), "{found:?}");
        let odd = deployment(&json!({ "hostnetwork": true, "containers": [{ "name": "a", "image": "i", "volumeDevices": [] }] }));
        let found = risks(&odd);
        assert!(found.iter().any(|risk| risk.contains("pod.hostnetwork")) && found.iter().any(|risk| risk.contains("a.volumeDevices")), "{found:?}");
        assert!(
            risks(&json!({ "apiVersion": "apps/v1", "kind": "Deployment", "metadata": { "name": "w" } })).iter().any(|risk| risk.starts_with("Unreadable"))
        );
        assert!(risks(&deployment(&json!({ "containers": "privileged" }))).iter().any(|risk| risk.contains("containers: privileged")));
    }

    #[test]
    fn a_service_open_to_the_network_is_marked() {
        let service = |spec: Value| json!({ "apiVersion": "v1", "kind": "Service", "metadata": { "name": "web" }, "spec": spec });
        assert_eq!(risks(&service(json!({ "selector": { "app": "web" }, "ports": [{ "port": 80 }] }))), Vec::<String>::new());
        assert!(risks(&service(json!({ "type": "NodePort" })))[0].contains("every node"));
        assert!(risks(&service(json!({ "externalIPs": ["192.0.2.1"] })))[0].contains("externalIPs"));
    }
}
