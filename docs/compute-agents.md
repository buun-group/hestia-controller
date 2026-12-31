# Compute agents

Your Claude can start Claude sub-agents on your other machines through Hestia, and you can start your own sessions
there (see [Sessions](#sessions)). Each one runs in a fresh Docker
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

1. **Connect the machines.** In Connections, add each machine as a Linux machine (SSH), or a
   [Windows machine (SSH)](#windows-machines). It needs Docker, and the SSH user must be in the `docker` group. This
   computer can lend itself too (`url = "local"`).
2. **Add the keys** in Settings, Compute agents:
   - **Claude token:** run `claude setup-token` and paste the token. Agents use your Claude plan.
   - **GitHub:** install the Hestia (Buun Group) GitHub App on each organisation agents should work in, then press
     **Sign in with GitHub**. The code is copied and GitHub's page opens: paste it and press **Authorize**. One sign-in
     covers every organisation where the app is installed; no token to make. Or paste a fine-grained token instead.
   Both are kept sealed in the daemon's `secrets.json`. No API answer returns them, and they reach a sandbox through an
   env file written from SSH standard input, never a command line.
3. **List the repositories** agents may work in, in the same section. A repository you keep an
   [environment](#environments) for counts too. For any other, an agent's ask waits for your approval, since a sandbox
   runs that repository's code. An owner updating from an earlier release starts with an empty list: add yours once, or
   approve each start. Sessions you start yourself are not held to it.
4. **Lend the machines:** turn each on, and set how many agents it takes at once.
5. **Set the limits:** agents at once across every machine, cores and memory each, and the longest run.
6. **Connect Claude:** in AI agents, add an agent and run the `claude mcp add --transport http hestia ...` command it
   shows.
7. **Optional, a sub-agent:** copy [claude/hestia-remote.md](claude/hestia-remote.md) to `~/.claude/agents/` (or the
   project's `.claude/agents/`). Claude then delegates suitable tasks to it the way it uses any sub-agent: "run the
   test fixes on my other machines".

## The tools

| Tool | What it does |
|---|---|
| `list_compute` | Machines lent, with cores, CPU in use, free memory, graphics card, agents running and caps; the limits per agent; the repositories that need no asking and which get graphics tools; your other machines and what each needs before it can take agents; which key is missing |
| `spawn_agent` | Starts an agent: `task` (the full brief), `repo` (https), optional `base`, `machine`, `reason`, `graphics`. Answers at once with the run id |
| `wait_agent` | Waits up to five minutes for a run to finish; answers the report, push and commits, or what it said last |
| `agent_status` | One run now, without waiting |
| `list_agents` | The latest runs |
| `cancel_agent` | Stops a run and removes its sandbox; anything it pushed stays |

## Sessions

A session is the same sandbox with you in it: Claude Code runs interactively, and you watch it and talk to it from
Hestia's window, like a Claude Code cloud session but on your own machines. It works on any Claude plan, with the same
`claude setup-token` token as agents.

1. Open **Sessions** in the sidebar. Give the repository, optionally a branch to start from and a first message, and
   pick a machine or leave **Idlest**. Press **Start session**.
2. The sandbox clones the repository onto `hestia/agent-<id>`, runs the repository's setup, and starts Claude Code in
   a tmux session. Once it runs, the window opens it in a terminal tab.
3. Type to Claude as you would locally. Close the tab whenever you like: the session keeps working in its sandbox, and
   **Open** on the Sessions page attaches again, on this computer or another one with the window.
4. Type `/exit` in Claude when you are done. The sandbox commits anything left, pushes the branch and ends. **Stop**
   ends it without pushing. It also ends at the longest run.

The window attaches through the daemon: over SSH (`docker exec`) for a machine you lent, or the Docker socket for this
one. The window never holds a key, and every open and leave is in the audit log.

## Environments

An environment is what a sandbox gets for one repository, for agents and sessions alike. Keep one at the bottom of the
Sessions page:

- **Setup command**, such as `pnpm install`, runs in the clone before Claude starts. A repository's own
  `.hestia/setup.sh` runs after it, so setup can also live in the repository.
- **Variables** as `KEY=VALUE`, separated by spaces. Their values are sealed in the daemon's `secrets.json` and only the
  names come back. Leave the field blank to keep the saved values while you change the setup command.
- **Graphics tools**, a switch. See below.

## Graphics tools

For headless browser work, rendering and 3D, turn on **Graphics tools** in the repository's environment. Its sandboxes
then get:

| What | Detail |
|---|---|
| Chromium | At `$CHROME_BIN` and `$PUPPETEER_EXECUTABLE_PATH`, started with `--no-sandbox`: the container is the boundary, and Chromium's own sandbox needs rights a Hestia sandbox drops |
| Blender | 5.1.2 from blender.org, checked against its published checksum; `blender -b` runs headless |
| Shared memory | 2 GiB, since a browser crashes on Docker's default 64 MiB |
| The graphics card | The machine's NVIDIA card, when Docker there can hand one over (`--gpus all`). A machine without one starts the sandbox all the same |

An agent can also ask for them on one run, with `graphics: true` on `spawn_agent`.

- The image with the tools is its own, about 5.5 GB, built the first time a machine needs it. That first start takes
  several minutes longer. Sandboxes without the tools keep the small image.
- Blender's Cycles renders on the card (CUDA). Tested on Docker in WSL 2 with an RTX card.
- Chromium still draws WebGL on the CPU there: in WSL 2 a container gets the card for compute, not for drawing. On a
  machine running Linux itself this is not tested yet.
- Drawing on the CPU needs cores. Raise **Cores each** and **Memory each** in Settings, Compute agents, for
  repositories that render.

## Windows machines

A Windows machine added in Connections as **Windows machine (SSH)** can be lent like a Linux one. Its sandboxes run in
its default WSL distribution, so that distribution needs Docker (Docker Desktop with the WSL backend, or Docker inside
it). A machine that only sends its readings (the monitoring install) cannot run sandboxes: Hestia can read it but not
start anything on it. Add it over SSH as well, then lend that connection.

## Limits and safety

- An agent runs with its permission prompts off, inside the container: it can do anything in the container and
  push its own branch, and it can reach what the machine reaches: the internet and your home network. The container has the cores and memory you set
  and stops after the longest run.
- The git token goes to `https://github.com/` only, to a separate user inside the container that clones, and pushes the
  one branch `hestia/agent-<id>`. A repository's setup, its build and Claude never have it: not in their environment, not
  in a file they can read. So a private dependency or submodule on GitHub cannot be fetched with it: give the
  repository's environment a narrow token of its own. A repository elsewhere is cloned without any token.
- The Claude token is given to Claude when it starts, after setup has ended and what setup left running was stopped.
  Code that Claude itself runs from the repository could still reach it, which is why repositories are listed.
- The container keeps two Linux capabilities (to change user), gains no privileges, is held to 4096 processes, and sits
  on a Docker network of its own (`hestia-sandboxes`) where sandboxes cannot reach one another.
- The git token is still what limits a leak. Signing
  in gives agents what your account can push to in the organisations you granted. To hold them to a few repositories,
  paste a fine-grained token for just those instead.
- Over your cap on agents at once, or for a repository you did not list, an ask becomes an approval you answer in the app.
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
