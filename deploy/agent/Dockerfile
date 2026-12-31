# The sandbox a Claude agent works in on a connected machine. controllerd sends this file and hestia-agent.sh to the
# machine and builds it there the first time an agent is placed on it (see docs/compute-agents.md). Nothing is pulled
# from a registry Hestia runs.
FROM node:22.23.5-bookworm-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl git tmux build-essential pkg-config libssl-dev python3 \
 && rm -rf /var/lib/apt/lists/*

RUN npm install -g --no-fund --no-audit @anthropic-ai/claude-code@2.1.332

# The sandbox is the boundary, so Claude Code runs without permission prompts, which it refuses to do as root. `agent`
# runs the setup and Claude; `courier` clones and pushes, and alone gets the GitHub token. Neither can read the
# other's processes. hestia-agent.sh starts as root to move between them, with every other capability dropped.
RUN useradd --create-home --shell /bin/bash agent \
 && useradd --create-home --shell /usr/sbin/nologin courier \
 && mkdir /work /courier && chown agent:agent /work && chown courier:courier /courier
ENV DISABLE_AUTOUPDATER=1 CI=1

# Rust, so agents working on Rust code (Hestia among them) build and test without installing it each run.
USER agent
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --component clippy,rustfmt

# The entrypoint goes in last: graphics.dockerfile is joined in above this line, so a changed script rebuilds no tools.
USER root
COPY hestia-agent.sh /usr/local/bin/hestia-agent.sh
WORKDIR /work
ENTRYPOINT ["sh", "/usr/local/bin/hestia-agent.sh"]
