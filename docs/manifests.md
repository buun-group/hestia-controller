# Manifests

A manifest is a YAML file that sets up many things at once: the connections Hestia talks to, the objects it deploys onto them, and the actions it runs. Keep one per site or per service in git. Import it from the app, or have an AI agent apply it for you.

Hestia always checks a manifest first. It shows each step and what it would do, and changes nothing until you apply. If any step fails the check, nothing is applied, so a typo never leaves half a lab set up.

## A manifest

```yaml
version: 1

connections:
  - adapter: kubernetes
    label: k3s
    url: https://k3s.lan:6443
    secret_env: HESTIA_K3S_TOKEN
    fingerprint: "AB:CD:...:EF"

  - adapter: github
    label: Buun Group runners
    account: buun-group
    secret_env: HESTIA_GITHUB_TOKEN

deploy:
  - connection: k3s
    objects:
      - apiVersion: v1
        kind: Namespace
        metadata: { name: shop }
      - apiVersion: apps/v1
        kind: Deployment
        metadata: { name: web, namespace: shop }
        spec:
          replicas: 2
          selector: { matchLabels: { app: web } }
          template:
            metadata: { labels: { app: web } }
            spec:
              containers:
                - name: web
                  image: ghcr.io/buun-group/shop-web:1.4.2

actions:
  - resource: "pve:qemu/101"
    action: start
```

[examples/manifests/lab.yml](../examples/manifests/lab.yml) is a fuller one to copy.

## What each part takes

| Part | Field | What it is |
|---|---|---|
| `version` | | Always `1` |
| `connections` | `adapter` | `unifi`, `proxmox`, `kubernetes`, `github` or `host` |
| | `label` | The name the app shows. A connection with the same adapter and label, or the same address, is skipped as already there |
| | `url` | The device's address. GitHub's may be left out |
| | `account` | UniFi: the site, first when left out. Proxmox: the API token ID. GitHub: the organisation or `owner/repo` |
| | `secret_env` | The environment variable, on the daemon's machine, that holds the key. Left out for `host` with `url: local` |
| | `fingerprint` | The certificate's SHA-256, for UniFi, Proxmox and Kubernetes; for `host` over SSH, the host key as `ssh-keygen -lf` prints it |
| `deploy` | `connection` | The connection's id or label, including one this manifest adds |
| | `objects` | Kubernetes objects: Namespace, ConfigMap, Service, ServiceAccount, PersistentVolumeClaim, Deployment, StatefulSet, DaemonSet, Job, CronJob, Ingress, HorizontalPodAutoscaler |
| `actions` | `resource` | A resource id, as the app's details or an agent's `list_resources` show it |
| | `action` | An action the resource offers, such as `start`, `restart` or `stop` |

Steps run in order: connections, then deployments, then actions.

## Keys stay out of the file

A manifest never holds a key. A connection names the environment variable the daemon reads it from, so the file is safe in git. The variables that hold Hestia's own keys (the API token, the secrets key, the gateway's token) are refused. A `secret` field is refused. So is a Kubernetes Secret: create it with `kubectl create secret`, then refer to it by name.

Get a certificate's fingerprint with:

```sh
openssl s_client -connect k3s.lan:6443 </dev/null | openssl x509 -noout -fingerprint -sha256
```

## Import from the app

1. Open **Connections** and find **Import a manifest**.
2. Press **Choose a file**, or type the file's path and press **Check**. (WSL and some Linux desktops have no file picker; the path field always works.)
3. Read the plan. Each step shows **Planned**, **Skipped** (already there) or **Failed** with the reason.
4. Press **Apply**. When steps change what runs or send a key (new connections, deploys, destructive actions), the button turns to **Press again to apply**: the second press confirms them. Under each deploy is what it would really do, and a connection names the variable and the address its key goes to. With the lock on, applying asks for the reveal code.

## Apply from an AI agent

An agent connected over MCP has two tools:

| Tool | What it does |
|---|---|
| `plan_manifest` | Checks a manifest and answers each step's outcome. Changes nothing |
| `apply_manifest` | Applies it. Safe actions run at once. Each deploy and each destructive action becomes an approval you answer in the app |

An agent cannot add connections, since they need keys. Ask it things like "Scale the shop's workers to four" or "Deploy this manifest to k3s", and approve what it files.

## Over the API

`POST /v1/import` with the owner's token:

```json
{ "yaml": "version: 1\n...", "apply": false }
```

The answer lists every step with its `kind`, `target`, `destructive`, `outcome` and `message`. Send `"apply": true` to apply, and `"confirmed": true` once the owner has confirmed the steps that change what runs. Without it, those steps come back as `needs_confirmation` and nothing runs.

Every step is audited like any other action: a deploy is recorded as `apply` on `<connection>:apply/<Kind>/<namespace>/<name>`.

## See also

| Document | What it covers |
|---|---|
| [agents.md](agents.md) | Connecting Claude and approvals |
| [security.md](security.md) | Keys, certificates, the audit log |
