# Standards

This project follows the [Buun Group coding standards](./.standards/docs/index.md).

- **Always-on rules:** [`./.standards/docs/standards/core/`](./.standards/docs/standards/core/index.md), naming, code organisation, imports, constants, docs, copy, forms.
- **Stack packs enabled in `.standards.json`:** Read the matching index when touching that stack.
- **Folder READMEs override globals.** Each folder's `README.md` is the source of truth for local conventions.

A hook dispatcher (`.standards/claude/enforcement/dispatch.ts`) surfaces the relevant standards doc + nearest folder README when you Read or edit code. In strict mode it blocks an edit until the governing docs have been Read. Read them before changing code.
