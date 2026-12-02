// Written by the Buun standards installer; commit it. The hooks run this instead of .standards/ directly, so a clone
// without the standards (they are fetched through the Buun gateway, never committed) says how to install them and no
// hook fails.
import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'

const root = process.env.CLAUDE_PROJECT_DIR ?? process.cwd()
const bundle = path.join(root, '.standards', 'claude', 'enforcement', 'dist', 'dispatch.mjs')
if (existsSync(bundle)) await import(pathToFileURL(bundle).href)
else {
  let event = ''
  try {
    event = JSON.parse(readFileSync(0, 'utf8')).hook_event_name ?? ''
  } catch {}
  if (event === 'SessionStart') {
    let locked = 'a release'
    try {
      locked = JSON.parse(readFileSync(path.join(root, '.standards.lock'), 'utf8')).version ?? locked
    } catch {}
    const words = `The Buun standards (${locked}) are not installed in this checkout. With the Buun gateway connected, call buun_standards_install to install the version this project is locked to, then start a new session.`
    process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'SessionStart', additionalContext: words } }) + '\n')
  }
}
