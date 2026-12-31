// The sandbox's entrypoint, run for real with stand-ins: `setpriv` notes which user a command would run as and what
// is in its environment, and `claude` makes one commit. What must hold is who sees which token.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPT = fileURLToPath(new URL("../deploy/agent/hestia-agent.sh", import.meta.url));
const CLAUDE_TOKEN = "claude-token-for-this-test";
const GITHUB_TOKEN = "github-token-for-this-test";
const STOP = "kill -KILL -1";
const skip = process.platform === "win32" ? "the entrypoint is a POSIX shell script" : false;

const git = (cwd, ...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid", ...args], { cwd, encoding: "utf8" });

function program(path, text) {
  writeFileSync(path, `#!/bin/sh\n${text}`);
  chmodSync(path, 0o755);
}

/**
 * Runs the entrypoint on a repository known as `address`, and answers what each command could see. `image` is what
 * the image itself sets, such as the graphics tools' variables.
 */
function run(address, setup, image = {}) {
  const root = mkdtempSync(join(tmpdir(), "hestia-agent-"));
  try {
    for (const folder of ["bin", "work", "courier", "agent-home", "courier-home", "seed"]) mkdirSync(join(root, folder));
    const seed = join(root, "seed");
    git(seed, "init", "-q", "-b", "main");
    mkdirSync(join(seed, ".hestia"));
    writeFileSync(join(seed, ".hestia/setup.sh"), `env > "${root}/setup-env"\n`);
    git(seed, "add", "-A");
    git(seed, "commit", "-q", "-m", "first");
    git(root, "clone", "-q", "--bare", seed, "remote.git");
    writeFileSync(join(root, "courier-home/.gitconfig"), `[url "file://${root}/remote.git"]\n\tinsteadOf = ${address}\n`);

    // The command that stops the agent's processes would stop the person running this test, so it is noted instead,
    // here and in the stand-in below.
    const text = readFileSync(SCRIPT, "utf8")
      .replaceAll(STOP, "echo stopped")
      .replace("/usr/local/bin/claude", join(root, "bin/claude"))
      .replace("AGENT_HOME=/home/agent", `AGENT_HOME=${root}/agent-home`)
      .replace("COURIER_HOME=/home/courier", `COURIER_HOME=${root}/courier-home`)
      .replaceAll("=/courier/", `=${root}/courier/`)
      .replaceAll("=/work/", `=${root}/work/`);
    assert.ok(!text.includes(STOP));
    writeFileSync(join(root, "entry.sh"), text);
    program(
      join(root, "bin/setpriv"),
      `case "$*" in *"kill "*) exit 1 ;; esac
user=
while :; do case "$1" in --reuid=*) user=\${1#--reuid=}; shift ;; --*) shift ;; *) break ;; esac; done
printf '%s|%s|%s|%s|%s\\n' "$user" "\${CLAUDE_CODE_OAUTH_TOKEN:-}" "\${HESTIA_PUSH_TOKEN:-}\${GH_TOKEN:-}" "$(env | grep -c -e ${CLAUDE_TOKEN} -e ${GITHUB_TOKEN})" "$(printf '%s ' "$@" | tr '\\n' ' ')" >> "${root}/calls"
exec "$@"
`,
    );
    program(join(root, "bin/claude"), `echo done > made-by-claude\ngit add -A\ngit commit -q -m "feat: work"\necho '{"type":"result","result":"Done."}'\n`);

    const ran = spawnSync("sh", [join(root, "entry.sh")], {
      cwd: join(root, "work"),
      encoding: "utf8",
      env: {
        PATH: `${join(root, "bin")}:${process.env.PATH}`,
        CLAUDE_CODE_OAUTH_TOKEN: CLAUDE_TOKEN,
        GH_TOKEN: GITHUB_TOKEN,
        HESTIA_REPO: address,
        HESTIA_BRANCH: "hestia/agent-1",
        HESTIA_TASK_B64: Buffer.from("Do it").toString("base64"),
        HESTIA_SETUP_B64: Buffer.from(setup.replaceAll("ROOT", root)).toString("base64"),
        OWNERS_VARIABLE: "kept",
        ...image,
      },
    });
    const calls = readFileSync(join(root, "calls"), "utf8").trim().split("\n").map((line) => {
      const [user, claude, github, secrets, command] = line.split("|");
      return { user, claude, github, secrets: Number(secrets), command };
    });
    const read = (name) => (existsSync(join(root, name)) ? readFileSync(join(root, name), "utf8") : "");
    const pushed = spawnSync("git", ["--git-dir", join(root, "remote.git"), "log", "--format=%s", "hestia/agent-1"], { encoding: "utf8" }).stdout;
    return { ran, calls, setupEnv: read("setup-env"), commandEnv: read("command-env"), pushed };
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

test("neither token reaches the setup, and each user gets only its own", { skip }, () => {
  const { ran, calls, setupEnv, commandEnv, pushed } = run("https://github.com/example/app", 'env > "ROOT/command-env"');
  assert.match(ran.stdout, /HESTIA_RESULT \{"stage":"done","exit":0,"pushed":true,"branch":"hestia\/agent-1","commits":1\}/, ran.stdout + ran.stderr);
  assert.equal(pushed, "feat: work\nfirst\n");
  for (const env of [setupEnv, commandEnv]) {
    assert.match(env, /OWNERS_VARIABLE=kept/);
    assert.doesNotMatch(env, new RegExp(`${CLAUDE_TOKEN}|${GITHUB_TOKEN}`));
  }
  const agent = calls.filter((call) => call.user === "agent");
  assert.ok(agent.length > 0 && agent.every((call) => call.github === ""), "the agent never has the GitHub token");
  const withClaude = agent.filter((call) => call.secrets > 0);
  assert.equal(withClaude.length, 1);
  assert.match(withClaude[0].command, /bin\/claude -p Do it/);
  const courier = calls.filter((call) => call.user === "courier");
  assert.ok(courier.length > 0 && courier.every((call) => call.github === GITHUB_TOKEN && call.claude === ""));
  assert.ok(courier.every((call) => call.command.includes("credential.https://github.com.helper=")), "git offers it to github.com alone");
  assert.ok(calls.every((call) => !call.command.includes(CLAUDE_TOKEN) && !call.command.includes(GITHUB_TOKEN)), "never on a command line");
});

test("the setup's processes are stopped before Claude starts", { skip }, () => {
  const { calls } = run("https://github.com/example/app", "true");
  const at = (wanted) => calls.findIndex((call) => call.command.includes(wanted));
  assert.ok(at(".hestia/setup.sh") < at("echo stopped"));
  assert.ok(at("echo stopped") < at("bin/claude -p"));
});

test("Claude is told about the graphics tools only in the image that has them", { skip }, () => {
  const claude = (calls) => calls.find((call) => call.command.includes("bin/claude -p"))?.command ?? "";
  const plain = claude(run("https://github.com/example/app", "true").calls);
  assert.match(plain, /sub-agent running in a Hestia sandbox/);
  assert.doesNotMatch(plain, /Blender|Chromium/);
  const graphics = claude(run("https://github.com/example/app", "true", { HESTIA_GRAPHICS: "1", CHROME_BIN: "/usr/local/bin/hestia-chromium" }).calls);
  assert.match(graphics, /blender -b/);
  assert.match(graphics, /Chromium is at \/usr\/local\/bin\/hestia-chromium, which already passes --no-sandbox/);
  // The image sets the browser's path; without it the script still runs under `set -u`.
  const { ran } = run("https://github.com/example/app", "true", { HESTIA_GRAPHICS: "1" });
  assert.match(ran.stdout, /"stage":"done","exit":0/, ran.stdout + ran.stderr);
});

test("another host never gets the GitHub token", { skip }, () => {
  for (const address of ["https://git.example.invalid/app", "https://github.com.example.invalid/app"]) {
    const { ran, calls } = run(address, "true");
    assert.match(ran.stdout, /"stage":"done"/, ran.stdout + ran.stderr);
    assert.ok(calls.every((call) => call.github === ""));
  }
});
