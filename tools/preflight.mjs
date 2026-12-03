#!/usr/bin/env node
/**
 * Checks what `pnpm dev` needs before it builds anything: Node, the Rust toolchain through rustup, and on Linux the
 * system libraries GPUI links against. Each failure prints the fix and the README entry that explains it, then exits 1.
 *
 *   node tools/preflight.mjs
 */
import { execFileSync } from 'node:child_process'
import { homedir } from 'node:os'
import { delimiter, join } from 'node:path'

/** The oldest Node the tools run on. Matches .nvmrc and package.json engines. */
const MIN_NODE_MAJOR = 22

/** The pkg-config names GPUI needs on Linux, and the Ubuntu or Debian package that provides each. */
const LINUX_LIBRARIES = [
  ['xkbcommon', 'libxkbcommon-dev'],
  ['xkbcommon-x11', 'libxkbcommon-x11-dev'],
  ['wayland-client', 'libwayland-dev'],
  ['xcb', 'libxcb1-dev'],
  ['fontconfig', 'libfontconfig-dev'],
  ['freetype2', 'libfreetype-dev'],
]

const problems = []

/** Records a problem: what is wrong, the command that fixes it, and its README heading. */
function problem(what, fix, heading) {
  problems.push({ what, fix, heading })
}

/** True when `command` runs, with rustup's proxies on PATH as tools/with-rustup.mjs puts them. */
function runs(command, args) {
  const proxies = join(process.env.CARGO_HOME ?? join(homedir(), '.cargo'), 'bin')
  try {
    execFileSync(command, args, { stdio: 'ignore', env: { ...process.env, PATH: `${proxies}${delimiter}${process.env.PATH ?? ''}` }, shell: process.platform === 'win32' })
    return true
  } catch {
    return false
  }
}

const nodeMajor = Number(process.versions.node.split('.')[0])
if (nodeMajor < MIN_NODE_MAJOR) {
  problem(`Node ${process.versions.node} is too old; Hestia's tools need ${MIN_NODE_MAJOR} or later.`, 'nvm install (reads .nvmrc)', 'Node is too old')
}

if (!runs('rustup', ['--version'])) {
  problem('rustup is not installed, so the pinned Rust toolchain cannot be fetched.', "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh", 'rustup is missing')
}

if (process.platform === 'linux') {
  if (!runs('pkg-config', ['--version'])) {
    problem('pkg-config is not installed; the build uses it to find system libraries.', 'sudo apt install pkg-config', 'Linux libraries are missing')
  } else {
    const missing = LINUX_LIBRARIES.filter(([name]) => !runs('pkg-config', ['--exists', name]))
    if (missing.length > 0) {
      problem(
        `GPUI needs development files that are not installed: ${missing.map(([name]) => name).join(', ')}.`,
        `sudo apt install ${missing.map(([, pkg]) => pkg).join(' ')}`,
        'Linux libraries are missing',
      )
    }
  }
}

if (problems.length > 0) {
  for (const { what, fix, heading } of problems) {
    process.stderr.write(`\n${what}\n  Fix: ${fix}\n  See README, Troubleshooting: "${heading}".\n`)
  }
  process.stderr.write('\n')
  process.exit(1)
}
