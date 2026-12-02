# Agents

This repository follows the Buun Group coding standards, mounted at `.standards`.
Packs: core, testing. A folder README overrides them for its folder.

## Before you write code

Ask the Buun gateway MCP: `standards__query_library` with what you are building. It answers one line a rule with its
ref; pass the refs you need as `ids` for the rule and its code. Without the gateway, read
`.standards/docs/standards/core/index.md` and the pack docs under `.standards/docs/standards/packs/`.

## Before you finish

- `node .standards/claude/enforcement/ci.ts < /dev/null`: the standards gates. They must pass.
- `node .standards/claude/scripts/adopt.ts`: what is left to fix, ranked. Fix the top items first.

Codex, Gemini CLI and Cursor run `.standards/claude/scripts/agent-hook.ts` on their hook events (`.codex/`, `.gemini/`,
`.cursor/`): the same checks as Claude Code. Fix what it reports; run the check before you say done, and end with
how it was checked and what to watch.

Skills are in `.standards/skills/<name>/SKILL.md`: when a task matches one (`standards-onboard` to add, update or
audit the standards; `buun-identity-setup` to add Sign in with Buun; `product-setup` for a new product), read it and
follow it.

When a check, a review or the owner finds a problem no rule caught, send it with `standards__propose_update`.
Commits are Conventional Commits, with no line crediting an AI tool.
