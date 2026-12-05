#!/usr/bin/env node
/**
 * Rebuilds a binary when a source file changes and restarts it, for `pnpm dev:watch`:
 *
 *   node tools/watch.mjs <package> <binary> [args...]
 *
 * Rust has no hot reload, so this is the next best: save, and a moment later the new build is running. A build that
 * fails leaves the old one running and prints the compiler's errors. Uses Node's own file watcher, no dependency.
 * Runs cargo through rustup's proxies and points the window at the dev daemon, as `with-rustup.mjs` does.
 */
import { spawn } from 'node:child_process'
import { watch } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter, join } from 'node:path'

import { DEV_URL } from './dev-ports.mjs'

/** How long the files must stay quiet before a rebuild, so one save of many files builds once. */
const SETTLE_MS = 400
/** The folders whose changes rebuild. */
const WATCHED = ['crates']
/** The file endings that matter: code, manifests and the window's bundled art. */
const SOURCES = ['.rs', '.toml', '.svg', '.ttf']

const [pkg, binary, ...args] = process.argv.slice(2)
if (pkg === undefined || binary === undefined) {
  process.stderr.write('usage: node tools/watch.mjs <package> <binary> [args...]\n')
  process.exit(2)
}

const proxies = join(process.env.CARGO_HOME ?? join(homedir(), '.cargo'), 'bin')
const env = { HESTIA_URL: DEV_URL, ...process.env, PATH: `${proxies}${delimiter}${process.env.PATH ?? ''}` }
const shell = process.platform === 'win32'

let running = null
let building = false
let again = false
let timer = null

/** Builds the binary; resolves true when it built. */
const build = () =>
  new Promise((resolve) => {
    const cargo = spawn('cargo', ['build', '-p', pkg, '--bin', binary], { stdio: 'inherit', env, shell })
    cargo.on('exit', (code) => resolve(code === 0))
  })

/** Stops the running binary, if any, and waits for it to go. */
const stop = () =>
  new Promise((resolve) => {
    if (running === null || running.exitCode !== null) {
      resolve()
      return
    }
    running.once('exit', () => resolve())
    running.kill()
  })

/** Starts the built binary itself (not `cargo run`, whose child would outlive a stop) with the arguments given. */
const start = () => {
  const path = join('target', 'debug', process.platform === 'win32' ? `${binary}.exe` : binary)
  running = spawn(path, args, { stdio: 'inherit', env })
}

const cycle = async () => {
  if (building) {
    again = true
    return
  }
  building = true
  const built = await build()
  if (built) {
    await stop()
    start()
    process.stdout.write(`watch: ${binary} restarted\n`)
  } else {
    process.stdout.write(`watch: ${binary} did not build; the last build keeps running\n`)
  }
  building = false
  if (again) {
    again = false
    await cycle()
  }
}

for (const folder of WATCHED) {
  watch(folder, { recursive: true }, (_, file) => {
    if (file === null || !SOURCES.some((ending) => file.endsWith(ending))) return
    clearTimeout(timer)
    timer = setTimeout(cycle, SETTLE_MS)
  })
}

process.on('SIGINT', async () => {
  await stop()
  process.exit(0)
})
process.on('SIGTERM', async () => {
  await stop()
  process.exit(0)
})

await cycle()
