# Compute agents

Your Claude can start Claude sub-agents on your other machines through Hestia. Each one runs in a fresh Docker
container on a machine you lent, clones a repository, works on its own branch, pushes it and reports back. The thinking
happens in Anthropic's cloud either way; what moves off your computer is the work the agent does: builds, tests, Docker
builds, benchmarks. For a Rust workspace that is most of the CPU.

## How it works

1. Your Claude (Claude Code on this computer) is connected to Hestia's MCP endpoint with its own agent token.
2. It calls `spawn_agent` with a brief and a repository. Hestia picks the machine you lent with the most free CPU that
   has room for one more agent (the cores and memory you set per agent) and is under its cap.
3. The first time, Hestia builds the sandbox image on that machine from [deploy/agent](../deploy/agent/): Node,
   Claude Code (pinned), git, build tools and Rust. It takes a few minutes, once per machine per image version.
4. The sandbox clones the repository with your git token, makes the branch `hestia/agent-<id>`, runs Claude Code
   headless on the brief with your Claude token, commits, pushes the branch and prints its result.
5. Your Claude calls `wait_agent` until it finishes, reads the report, fetches the branch and reviews it.

While an agent runs it shows on Active jobs with the Claude logo, and its machine's CPU and memory show what it uses.

## Set it up

1. **Connect the machines.** In Connections, add each machine as a Linux machine (SSH). It needs Docker, and the SSH
   user must be in the `docker` group. This computer can lend itself too (`url = "local"`).
2. **Add the keys** in Settings, Compute agents:
   - **Claude token:** run `claude setup-token` and paste the token. Agents use your Claude plan.
   - **GitHub:** install the Hestia (Buun Group) GitHub App on each organisation agents should work in, then press
     **Sign in with GitHub**. The code is copied and GitHub's page opens: paste it and press **Authorize**. One sign-in
     covers every organisation where the app is installed; no token to make. Or paste a fine-grained token instead.
   Both are kept sealed in the daemon's `secrets.json`. No API answer returns them, and they reach a sandbox through an
   env file written from SSH standard input, never a command line.
3. **Lend the machines:** turn each on, and set how many agents it takes at once.
4. **Set the limits:** agents at once across every machine, cores and memory each, and the longest run.
5. **Connect Claude:** in AI agents, add an agent and run the `claude mcp add --transport http hestia ...` command it
   shows.
6. **Optional, a sub-agent:** copy [claude/hestia-remote.md](claude/hestia-remote.md) to `~/.claude/agents/` (or the
   project's `.claude/agents/`). Claude then delegates suitable tasks to it the way it uses any sub-agent: "run the
   test fixes on my other machines".

## The tools

| Tool | What it does |
|---|---|
| `list_compute` | Machines lent, with cores, CPU in use, free memory, agents running and caps; the limits per agent |
| `spawn_agent` | Starts an agent: `task` (the full brief), `repo` (https), optional `base`, `machine`, `reason`. Answers at once with the run id |
| `wait_agent` | Waits up to five minutes for a run to finish; answers the report, push and commits, or what it said last |
| `agent_status` | One run now, without waiting |
| `list_agents` | The latest runs |
| `cancel_agent` | Stops a run and removes its sandbox; anything it pushed stays |

## Limits and safety

- An agent runs with its permission prompts off, inside the container: it can do anything in the container and
  anything your git token allows on GitHub, nothing else on the machine. The container has the cores and memory you set
  and stops after the longest run.
- An agent never pushes to anything but its own branch by instruction, but the git token is what limits it. Signing
  in gives agents what your account can push to in the organisations you granted. To hold them to a few repositories,
  paste a fine-grained token for just those instead.
- Over your cap on agents at once, an ask becomes an approval you answer in the app.
- Every start and stop is in the audit log, with which agent asked.

## Sign in with GitHub

Signing in uses GitHub's device flow with Buun Group's GitHub App, **Hestia (Buun Group)**
([github.com/apps/hestia-buun-group](https://github.com/apps/hestia-buun-group)). The daemon needs only the app's
Client ID, which is public and built in: no client secret is kept and nothing listens for a redirect.

- **Install the app on each organisation** agents should work in (and on your own account for your own repositories):
  open the app's page, press Install, and pick all or selected repositories. A GitHub App token reaches only where the
  app is installed, so this is the one step per organisation; signing in once then covers all of them.
- **What it may do** is set by the app, not by Hestia: Contents read and write (clone and push), Workflows read and
  write (push workflow files), Metadata read.
- **An organisation is missing:** install the app there, then sign out and sign in again to refresh the list.
- **Signing out** forgets the token and the account on the daemon. To revoke it at GitHub, remove the app under your
  GitHub Settings, Applications, Authorized GitHub Apps.
- **Your own app:** set `[github] client_id` in `config.toml` (or `HESTIA_GITHUB_CLIENT_ID`) to its Client ID. It
  needs Enable Device Flow ticked and, since the daemon keeps no secret to renew tokens with, Expire user
  authorization tokens turned off.

## Not yet

- Proxmox VM clones and k3s Job pods as sandboxes (the daemon's `Sandboxes` trait is ready for them).
- Agents that work on files only on this computer: commit and push first, then pass `base`.
