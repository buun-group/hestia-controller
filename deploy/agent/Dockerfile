# The sandbox a Claude agent works in on a connected machine. controllerd sends this file and hestia-agent.sh to the
# machine and builds it there the first time an agent is placed on it (see docs/compute-agents.md). Nothing is pulled
# from a registry Hestia runs.
FROM node:22.23.5-bookworm-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl git tmux build-essential pkg-config libssl-dev python3 \
 && rm -rf /var/lib/apt/lists/*

RUN npm install -g --no-fund --no-audit @anthropic-ai/claude-code@2.1.332

# Claude Code refuses to skip its permission prompts as root, and the sandbox is the boundary, so it runs as a user.
RUN useradd --create-home --shell /bin/bash agent && mkdir /work && chown agent:agent /work
USER agent
ENV PATH=/home/agent/.cargo/bin:$PATH DISABLE_AUTOUPDATER=1 CI=1

# Rust, so agents working on Rust code (Hestia among them) build and test without installing it each run.
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --component clippy,rustfmt

COPY --chown=agent:agent hestia-agent.sh /home/agent/hestia-agent.sh
WORKDIR /work
ENTRYPOINT ["sh", "/home/agent/hestia-agent.sh"]
