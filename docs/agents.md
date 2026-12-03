# AI agents

Hestia lets Claude, or any client that speaks the Model Context Protocol (MCP), work your lab for you. The agent reads everything and runs safe actions by itself. Anything destructive waits for you to approve it in the Hestia app.

## Connect Claude

1. Start Hestia (`pnpm dev`) and open **AI agents** in the sidebar.
2. Pick **Claude Code**, **Claude Desktop** or **Other MCP client**. Hestia makes a token for that agent.
3. Press **Copy setup** and paste it where the card says. The token shows once.

| Client | Where the setup goes |
|---|---|
| Claude Code | Run the copied `claude mcp add --transport http hestia ...` command in a terminal |
| Claude Desktop | Paste into `claude_desktop_config.json` and restart Claude Desktop. It uses `mcp-remote`, so it needs Node.js |
| Other clients | The copied JSON names the URL and the `Authorization` header |

Then ask in plain words, such as "Which VMs are using the most memory?" or "Restart the IoT port on the switch."

## What an agent can do

| Tool | What it does | Needs approval |
|---|---|---|
| `list_resources` | Every provider and resource, with health; filter by provider, kind or name | No |
| `get_resource` | One resource: properties, current readings, the actions it offers now | No |
| `metric_history` | One reading over time, up to seven days | No |
| `run_action` | Runs a safe action at once. A destructive one becomes an approval | Destructive only |
| `get_approval` | Where an approval stands, with its outcome | No |
| `read_audit` | The latest actions anyone ran | No |
| `list_alerts` | What is wrong now, worst first: providers not answering, resources down or degraded, readings near their limit | No |
| `plan_manifest` | Checks a manifest and answers what each step would do. Changes nothing | No |
| `apply_manifest` | Applies a manifest: safe actions run, each deploy and destructive action becomes an approval. Cannot add connections | Deploys and destructive actions |
| `list_compute`, `spawn_agent`, `wait_agent`, `agent_status`, `list_agents`, `cancel_agent` | Claude sub-agents on the machines you lent; see [compute-agents.md](compute-agents.md) | Only over your cap on agents at once |

## Approvals

When an agent asks for a destructive action (reboot, power off, disable) or a deploy from a manifest, nothing runs. The request shows at the top of every pane in the Hestia app, with the agent's name and its reason.

- **Approve and run** runs it at once, as confirmed. A deploy applies exactly the object the agent sent.
- **Deny** refuses it.
- An approval nobody answers lapses after 30 minutes.

The audit log records `agent: <name>` for what an agent ran, and `agent: <name>, approved by the owner` for what you approved.

## Tokens

| Rule | How |
|---|---|
| One token per agent | Made in the app; it starts `hst_` |
| Shown once | The daemon keeps only its SHA-256, so a copy of `hestia.db` lets nobody in |
| Revoke any time | **Revoke** on the agent's row; it stops working at once |
| Kept apart from the owner's token | An agent token works only on `/mcp`; the owner's token never works there |

## The endpoint

`POST /mcp` on the daemon, such as `http://127.0.0.1:7420/mcp`. It speaks JSON-RPC 2.0 over Streamable HTTP and answers in plain JSON, without a stream or a session. Requests from a browser are refused unless they come from a local origin.

The daemon listens on loopback only until TLS lands. To use an agent on another machine, tunnel the port over SSH as [security.md](security.md) shows.

## See also

| Document | What it covers |
|---|---|
| [manifests.md](manifests.md) | Setting up many things at once from a YAML file |
| [security.md](security.md) | Tokens, secrets, the audit log, confirmations |
| [README](../README.md) | Quick start |
