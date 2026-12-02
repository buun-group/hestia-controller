# Project Brief: Open-Source Home Lab Controller (Rust + GPUI)

## Goal
Build a single control plane to manage all on-prem home lab hardware (network, storage, hypervisor and VMs) from one desktop app. It will be **released as open source**, so it must be cleanly architected, well documented, and not hardcoded to one person's network. Other people running similar gear (UniFi, Synology, vSphere/Proxmox) should be able to use it by editing a config file.

The headline feature: **deploy a new VM in a few clicks** (pick image → size → VLAN → deploy), backed by Terraform and Packer-built golden images.

## Reference environment (the author's setup, use as the first test target)
- **Gateway:** UniFi Dream Machine (UniFi Network 9.x, zone-based firewall, local DNS via Policy Table)
- **Storage:** Synology NAS (DSM 7)
- **Hypervisor:** a high-RAM server, currently vSphere, possibly moving to Proxmox (**support both behind one interface**)
- **Networks:**

| Network | VLAN | Subnet | Purpose |
|---|---|---|---|
| Default (Mgmt) | 1 | 192.168.1.0/24 | UniFi gear, hypervisor mgmt, NAS admin, controller daemon |
| IoT | - | 192.168.2.0/24 | Smart devices |
| Unrestricted | - | 192.168.5.0/24 | To be folded into Trusted or removed |
| Trusted | 20 | 192.168.20.0/24 | Laptops, phones |
| Servers | 30 | 192.168.30.0/24 | NAS shares, VMs (.2–.99 static, DHCP .100–.254) |
| Guest | 50 | 192.168.50.0/24 | Guest Wi-Fi |
| Storage | 60 | 192.168.60.0/24 | Hypervisor ↔ NAS NFS/iSCSI, not routed (if spare NIC) |

- **DNS:** UDM serves local records (`nas.home.arpa` etc.). Plan to move to a real-domain subdomain (`*.home.<domain>`) with a Let's Encrypt wildcard cert via Cloudflare DNS-01 and a Caddy reverse proxy.

## Architecture
Split into a **headless daemon** and a **thin GPUI client**. Do not build one monolithic desktop app.

```
[GPUI desktop app] ──gRPC or WebSocket (TLS)──> [controllerd]  (runs on Mgmt VLAN, e.g. Docker on the NAS)
                                                   ├─ UniFi adapter
                                                   ├─ Synology DSM adapter
                                                   ├─ Hypervisor adapter (vSphere + Proxmox)
                                                   ├─ Provisioning adapter (Terraform + Packer)
                                                   ├─ Optional later: Redfish/IPMI, SNMP, SSH, Home Assistant
                                                   └─ SQLite: inventory, metrics history, audit log
```

Why the split: polling and alerts keep running when the laptop is closed; credentials live in one place; other clients (CLI, mobile, web) can come later and reuse the API.

### Core abstraction
One `Provider` trait per device type, roughly:

```rust
#[async_trait]
trait Provider {
    async fn discover(&self) -> Result<Vec<Resource>>;
    async fn inventory(&self) -> Result<Inventory>;
    async fn metrics(&self) -> Result<Vec<Metric>>;
    async fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>>;
    async fn execute(&self, action: Action) -> Result<ActionResult>;
}
```

Adding new hardware must never require UI changes. The UI renders generic resources, metrics and actions.

### Adapters
- **UniFi:** the official local Network API (API key, `X-API-KEY` header). Devices, clients, port status, networks/VLANs, DNS records (create an A record per deployed VM). Fall back to legacy endpoints only where the official API lacks something, and isolate that code.
- **Synology:** DSM Web API (`SYNO.API.Auth`, `SYNO.Core.System`, storage/volume, SMART, Container Manager). Volumes, health, disks, shares, containers.
- **Hypervisor:** vSphere (vCenter REST API) and Proxmox (REST API) behind one interface. Hosts, VMs, power state, CPU/RAM/storage usage, console link.
- **Provisioning:** Packer builds golden images/templates (Ubuntu and others). Terraform deploys VMs from templates (Proxmox `bpg/proxmox` or `vsphere` provider), sets VLAN and static IP from the Servers range, then registers DNS in UniFi. The daemon drives Terraform (generated workspace per VM, state kept locally or in a configurable backend). The author's previous Terraform and image code was lost, so rebuild it in the repo under `infra/`.

## Tech stack
- **Daemon:** Rust, `tokio`, `reqwest`, `tonic` (gRPC) or `axum` + WebSockets, `sqlx` + SQLite, `serde`, `tracing`
- **Client:** Rust + **GPUI** (Zed's UI framework). Consider the `gpui-component` crate for tables, forms and the sidebar. GPUI has its own executor, not tokio: keep networking in the daemon, or run tokio on a separate thread and bridge with channels.
- **Infra:** Packer, Terraform, Docker Compose for deploying the daemon

## Suggested repo layout
```
crates/
  core/          # Provider trait, resource model, errors
  proto/         # gRPC/API definitions
  daemon/        # controllerd: scheduler, storage, API server, audit log
  client-gpui/   # desktop app
  provider-unifi/
  provider-synology/
  provider-proxmox/
  provider-vsphere/
  provider-terraform/
infra/
  packer/        # golden image templates
  terraform/     # VM modules
deploy/          # docker-compose for controllerd
docs/
config.example.toml
```

## Security requirements
- Secrets (API keys, passwords) only on the daemon, from the OS keyring, env vars or Vault, never in the client or the repo
- TLS between client and daemon; token auth
- Every action written to an audit log (who, what, when, result)
- Destructive actions (reboot, delete VM, port disable) need explicit confirmation in the UI
- Least-privilege API accounts per integration (document the required permissions)

## Open-source quality bar
- All environment specifics in `config.toml`, with `config.example.toml` documented
- Permissive license (MIT or Apache-2.0, author to confirm)
- CI: `cargo fmt`, `clippy`, tests, release builds for macOS/Linux/Windows where GPUI supports it
- README with screenshots, a quick start, and a per-adapter setup guide
- Mockable adapters so contributors can develop without real hardware

## Build phases
1. **Core + daemon skeleton:** Provider trait, config, SQLite, API server, audit log
2. **UniFi adapter (read-only):** devices, clients, networks, port status
3. **Synology adapter (read-only):** volumes, health, SMART, containers
4. **GPUI shell:** inventory tree, device detail pane, live metrics
5. **Hypervisor adapter:** list/power VMs, host usage (Proxmox and/or vSphere)
6. **Provisioning:** Packer images + Terraform VM deploy wizard + automatic UniFi DNS record
7. **Actions:** restart port, reboot AP, start/stop containers, with confirmations
8. **Alerts/notifications** from the daemon

## Open questions for the author
- Hypervisor: stay on vSphere or move to Proxmox? (Leaning Proxmox for open-source friendliness. Keep both behind the interface.)
- Hardware specifics: hypervisor model/CPU/RAM/NIC count, Synology model and NICs, UniFi switch/AP models, any UPS/Pis/mini PCs
- gRPC vs WebSocket for the client API
- Project name and license
