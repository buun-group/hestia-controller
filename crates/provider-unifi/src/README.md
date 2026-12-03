# UniFi provider

UniFi Network through the console's official local integration API, with an API key (Network 9 and later): the gateway, its networks, every switch and access point with their ports, clients per device, CPU, memory and WAN traffic. Restarts a device and power-cycles a PoE port.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Code organisation](../../../.standards/docs/standards/core/code-organisation.md) | I/O in `lib.rs`, the API's shapes in `shapes.rs`, pure mapping in `map.rs` |
| [Testing](../../../.standards/docs/standards/core/testing-strategy.md) | Mapping tested against answers shaped as Network 9 gives them |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| Talk to the console only through `hestia_net::Client` | - | It pins the certificate; the key never goes elsewhere |
| Only the official integration API, never the legacy `/api/s/<site>` endpoints | - | The brief: isolate legacy calls, and none is needed yet |
| Every field the API may leave out is optional | - | A newer or older Network app must still read |
| Run only an action `map::actions` offers now | - | An offline device or a port without PoE never gets a request |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | `UnifiProvider`: settings, the `X-API-KEY` header, the site, paged lists, a short cache of one poll, actions |
| `shapes.rs` | The API's answers: sites, devices, ports, readings, clients, networks |
| `map.rs` | A poll into resources (gateway on top), metrics and actions |
| `map/tests.rs` | The mapping's tests |

## Account

An API key: in the Network app, open Settings, Control Plane, Integrations, and create one. It acts with the rights of the admin who made it, so make it from a dedicated admin limited to the Network app. The address is the console's, such as `https://192.168.1.1`; a self-hosted Network app takes its full integration address, such as `https://unifi.lan:8443/integration`.
