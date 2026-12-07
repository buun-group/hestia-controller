#!/usr/bin/env node
// Sets the Hestia Gateway up in one go: signs in to Cloudflare if needed, deploys the Worker, makes the two tokens,
// sets them as Worker secrets over standard input (never in a command line or shell history), checks /healthz, and
// prints the three values to paste in Hestia, Settings, Remote access.
//
// Run again, it deploys and keeps the tokens already set. Pass --rotate to make new ones (paired computers stay
// paired; the daemon, apps and reporters then need the new tokens).

import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

/** The folder wrangler runs in: infra/gateway. */
const HERE = resolve(dirname(fileURLToPath(import.meta.url)), "..");
/** The Worker secrets the gateway needs. */
const SECRETS = ["DAEMON_TOKEN", "CLIENT_TOKEN"];
/** Random bytes in each token. */
const TOKEN_BYTES = 32;
/** How often, and how many times, to ask /healthz while the deploy settles. */
const HEALTH_WAIT_MS = 2000;
const HEALTH_TRIES = 15;
/** The longest one /healthz request may take. */
const HEALTH_TIMEOUT_MS = 5000;
/** Wrangler's address for a workers.dev deploy. */
const WORKERS_DEV = /https:\/\/[a-z0-9.-]+\.workers\.dev/i;

const rotate = process.argv.includes("--rotate");

/** Prints one line for the owner. */
function say(line = "") {
  process.stdout.write(`${line}\n`);
}

/** Runs wrangler with `args`; `input` goes to its standard input. Resolves with its output, rejects on failure. */
function wrangler(args, { input, quiet = false } = {}) {
  return new Promise((done, fail) => {
    const child = spawn("pnpm", ["exec", "wrangler", ...args], {
      cwd: HERE,
      shell: process.platform === "win32",
      stdio: [input === undefined ? "inherit" : "pipe", "pipe", "pipe"],
    });
    let out = "";
    child.stdout.on("data", (chunk) => {
      out += chunk;
      if (!quiet) process.stdout.write(chunk);
    });
    child.stderr.on("data", (chunk) => {
      out += chunk;
      if (!quiet) process.stderr.write(chunk);
    });
    if (input !== undefined) child.stdin.end(input);
    child.on("error", fail);
    child.on("close", (code) => (code === 0 ? done(out) : fail(new Error(`wrangler ${args[0]} failed (exit ${code}).`))));
  });
}

/** Runs wrangler with the terminal attached, for the browser sign in. */
function attached(args) {
  return new Promise((done, fail) => {
    const child = spawn("pnpm", ["exec", "wrangler", ...args], { cwd: HERE, shell: process.platform === "win32", stdio: "inherit" });
    child.on("error", fail);
    child.on("close", (code) => (code === 0 ? done() : fail(new Error(`wrangler ${args[0]} failed (exit ${code}).`))));
  });
}

/** The secrets the deployed Worker already has. */
async function secretsSet() {
  try {
    const listed = JSON.parse(await wrangler(["secret", "list", "--format", "json"], { quiet: true }));
    return new Set(listed.map((secret) => secret.name));
  } catch {
    return new Set();
  }
}

/** Asks /healthz until it answers ok. */
async function healthy(https) {
  for (let attempt = 0; attempt < HEALTH_TRIES; attempt += 1) {
    try {
      const answer = await fetch(`${https}/healthz`, { signal: AbortSignal.timeout(HEALTH_TIMEOUT_MS) });
      if (answer.ok) return true;
    } catch {
      // Not up yet: a new workers.dev name can take a few seconds.
    }
    await new Promise((wait) => setTimeout(wait, HEALTH_WAIT_MS));
  }
  return false;
}

async function main() {
  say("Hestia Gateway setup\n");
  try {
    await wrangler(["whoami"], { quiet: true }).then((out) => {
      if (/not authenticated/i.test(out)) throw new Error("signed out");
    });
  } catch {
    if (process.env.CLOUDFLARE_API_TOKEN) {
      throw new Error("Cloudflare refused CLOUDFLARE_API_TOKEN. Check the token in your .envrc has Workers Scripts: Edit, and CLOUDFLARE_ACCOUNT_ID names its account.");
    }
    say("Signing in to Cloudflare. A browser window opens.\n");
    await attached(["login"]);
  }

  say("Deploying the Worker.\n");
  const deployed = await wrangler(["deploy"]);
  const https = deployed.match(WORKERS_DEV)?.[0];
  if (!https) {
    throw new Error("could not find the workers.dev address in wrangler's output. Turn workers.dev on for the Worker in the Cloudflare dashboard, then run this again.");
  }

  const have = await secretsSet();
  const tokens = {};
  for (const name of SECRETS) {
    if (have.has(name) && !rotate) continue;
    tokens[name] = randomBytes(TOKEN_BYTES).toString("hex");
    say(`Setting ${name}.`);
    await wrangler(["secret", "put", name], { input: tokens[name], quiet: true });
  }

  say("\nChecking the gateway answers.");
  const ok = await healthy(https);
  const wss = https.replace(/^https:/, "wss:");

  say("");
  say(ok ? "The gateway is up." : "The gateway did not answer /healthz yet. Give it a minute, then check it in a browser.");
  say("");
  say("Paste these in Hestia, Settings, Remote access, on the daemon's machine:");
  say("");
  say(`  Gateway address  ${wss}`);
  if (Object.keys(tokens).length === 0) {
    say("  Daemon token     unchanged (run with --rotate to make new tokens)");
    say("  Client token     unchanged");
  } else {
    say(`  Daemon token     ${tokens.DAEMON_TOKEN ?? "unchanged"}`);
    say(`  Client token     ${tokens.CLIENT_TOKEN ?? "unchanged"}`);
    say("");
    say("Keep both tokens in your password manager. They are not shown again. Other computers need the gateway");
    say("address and the client token to pair.");
  }
}

main().catch((error) => {
  process.stderr.write(`\nSetup stopped: ${error.message}\n`);
  process.exit(1);
});
