#!/usr/bin/env node
/**
 * Frees the dev ports before `pnpm dev` starts, so a controllerd left over from a crashed run never stops the next one.
 * Works on Linux and macOS (lsof) and Windows (netstat and taskkill). A port nothing holds is left alone.
 *
 *   node tools/kill-ports.mjs
 */
import { execFileSync } from 'node:child_process'

import { DEV_PORTS } from './dev-ports.mjs'

/** The process ids listening on `port`. */
function holders(port) {
  try {
    if (process.platform === 'win32') {
      const table = execFileSync('netstat', ['-ano', '-p', 'tcp'], { encoding: 'utf8' })
      return [...new Set(table.split('\n').filter((line) => line.includes(`:${port} `) && line.includes('LISTENING')).map((line) => line.trim().split(/\s+/).at(-1)))]
    }
    return execFileSync('lsof', ['-ti', `tcp:${port}`, '-sTCP:LISTEN'], { encoding: 'utf8' }).split('\n').filter(Boolean)
  } catch {
    // lsof exits 1 when nothing listens.
    return []
  }
}

for (const port of DEV_PORTS) {
  for (const pid of holders(port)) {
    try {
      if (process.platform === 'win32') execFileSync('taskkill', ['/PID', pid, '/F'], { stdio: 'ignore' })
      else process.kill(Number(pid), 'SIGTERM')
      process.stdout.write(`kill-ports: freed port ${port} (process ${pid})\n`)
    } catch {
      process.stderr.write(`kill-ports: could not stop process ${pid} on port ${port}. Stop it yourself, then run pnpm dev again.\n`)
    }
  }
}
