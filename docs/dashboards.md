# Dashboards

A dashboard is a page you write in YAML. Its widgets point at data Hestia already has: resources, their readings, and
alerts. A dashboard holds no data and no secret, only where to look, so an AI agent can write one from what
`list_resources` and `get_resource` show.

## Make one

- **In the app:** open Dashboards and choose New dashboard. Hestia starts one from your machines and opens it on the
  canvas. Choose a widget to change its type, title, icon, width, what it picks and its reading in the panel beside it,
  use the tools under it to move, resize or remove it, and add widgets from the slot at the end: it opens the list of widget types in place. The panel tucks away with its caret. Each change is saved
  as you go; Hestia writes the YAML. Choose Edit to change it again, or paste YAML with New from clipboard.
- **With an agent:** connect it over MCP ([agents.md](agents.md)). It reads `dashboard_guide` (this page), checks its
  YAML with `check_dashboard`, and saves it with `save_dashboard`. A save shows in the app at once and is audited
  under the agent's name. Removing a dashboard is left to you, in the app.
- **Over the API:** `POST /v1/dashboards` with `{"source": "<yaml>"}` makes one. `PUT /v1/dashboards/{id}` replaces
  it. Either takes `{"dashboard": {...}}` instead, the dashboard as JSON, and the daemon writes its YAML. `POST /v1/dashboards/check` checks YAML without keeping it.

The daemon checks every save. An unknown field or widget type is refused, so a typo is caught; the error says which
widget and what to fix, and the parser's errors give the line.

## Shape

```yaml
name: Lab overview      # required, up to 60 characters
columns: 12             # the grid's columns, 1 to 24; 12 when left out
widgets:                # left to right, wrapping when a row is full
  - type: stat
    title: Machines down
    icon: warning       # a glyph beside the title; optional
    span: 3             # columns this widget takes; all of them when left out
    select: { kind: host, health: down }
```

Every widget takes `title`, `icon` and `span`. Most take `select`. `icon` is one of `server`, `desktop`, `cpu`,
`memory`, `disk`, `gpu`, `temperature`, `network`, `cluster`, `pod`, `workload`, `container`, `runner`, `pool`,
`cloud`, `warning`, `bell`, `check`, `timer`, `lightning`, `shield` and `globe`.

## Select: which resources

Every field given must match. None given matches every resource.

| Field | Matches | Example |
|---|---|---|
| `id` | One resource, by its full id | `sacha-desktop:host` |
| `provider` | One provider (a connection), by id or name, ignoring case | `desktop-8rt71ga` |
| `kind` | One kind: `host`, `vm`, `container`, `pod`, `workload`, `namespace`, `cluster`, `disk`, `volume`, `nas`, `share`, `pool`, `runner`, `gateway`, `switch`, `access_point`, `port`, `network`, `client`, `template` | `host` |
| `name` | Names matching, ignoring case; `*` is any run of characters | `'*-listener'` |
| `health` | `healthy`, `degraded`, `down`, `stopped` or `unknown` | `down` |

Quote a `name` that starts with `*`, as YAML reads a bare `*` as something else.

## Widgets

### stat

One number: how many resources match, or one reading folded across them.

| Field | |
|---|---|
| `metric` | A reading's key, such as `cpu`. Left out, the stat counts the resources |
| `reduce` | `count`, `sum`, `avg`, `min` or `max`. `count` without a metric, else `avg` |

### gauge

One reading of one resource (the first that matches) as a bar against its limit.

| Field | |
|---|---|
| `metric` | Required. A reading with a limit reads as a share of it, such as `memory` on a host or `used` on a disk; a percent reads as itself |
| `warn` | Percent at which the bar turns amber. 80 when left out |
| `critical` | Percent at which it turns red. 90 when left out |

### chart

One reading over time, a small chart for each resource.

| Field | |
|---|---|
| `metric` | Required, such as `cpu`, `memory`, `net_in` |
| `hours` | How far back, 1 to 168. 1 when left out |
| `limit` | The most resources drawn. 6 when left out |

### table

The resources as rows.

| Field | |
|---|---|
| `columns` | What each column shows: `name`, `health`, `kind`, `provider`; else a reading's key, such as `cpu`; else a fact's name as the resource page shows it, such as `Phase` or `OS`. `[name, health]` when left out |
| `limit` | The most rows. 50 when left out |

### health

A dot for each resource, coloured by its health, with its name.

### alerts

The open alerts, worst first.

| Field | |
|---|---|
| `severity` | `warning` shows every alert; `critical` only critical ones |
| `limit` | The most alerts. 10 when left out |

### text

Words of your own: a heading, a note, a runbook link.

| Field | |
|---|---|
| `text` | Required. A blank line starts a new paragraph |

## Finding the keys

Each resource's page in the app shows its readings and facts; `get_resource` over MCP answers the same, with each
reading's key. Common ones:

| Resource | Readings |
|---|---|
| Machine (`host`) | `cpu`, `memory`, `swap`, `load`, `net_in`, `net_out`, `temperature`, `containers` |
| GPU, on its machine | `gpu0`, `gpu0_memory`, `gpu0_temperature` (then `gpu1`, and so on) |
| Disk (`disk`) | `used` |
| Container, pod | `cpu`, `memory`; a pod also `restarts` |

## Example

```yaml
name: Runners
widgets:
  - type: stat
    title: Machines
    span: 3
    select: { kind: host }
  - type: stat
    title: Down
    span: 3
    select: { health: down }
  - type: stat
    title: Busiest CPU
    span: 3
    select: { kind: host }
    metric: cpu
    reduce: max
  - type: gauge
    title: Desktop D drive
    span: 3
    select: { provider: sacha-desktop, kind: disk, name: /mnt/d }
    metric: used
  - type: chart
    title: CPU, last day
    span: 6
    select: { kind: host }
    metric: cpu
    hours: 24
  - type: alerts
    span: 6
  - type: table
    title: Runner listeners
    select: { kind: pod, name: '*-listener' }
    columns: [provider, name, health, Phase, Started]
```
