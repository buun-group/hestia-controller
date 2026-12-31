#!/bin/sh
# One Claude agent run in a Hestia sandbox: clone the repository, make the branch, run the setup, run Claude Code on
# the task, commit what is left, push the branch, and print one HESTIA_RESULT line for controllerd to read.
#
# Two modes:
#   run      (default) Claude Code headless (`claude -p`), for an agent another Claude started over MCP.
#   session  Claude Code interactive inside tmux session `claude`, for the owner to attach to from the Hestia window,
#            watch and talk to. The run ends when Claude exits (/exit) or the time runs out.
#
# The environment comes from controllerd through an env file, never a command line:
#   HESTIA_REPO        the repository to clone (https)
#   HESTIA_BASE        the branch to start from (optional; the default branch otherwise)
#   HESTIA_BRANCH      the branch to work on and push
#   HESTIA_TASK_B64    the task, base64, since an env file holds one line a value (may be empty in a session)
#   HESTIA_SETUP_B64   a setup command for the repository, base64 (optional); .hestia/setup.sh in the repository runs too
#   HESTIA_MODE        run or session
#   HESTIA_MAX_SECONDS the longest Claude may run
#   HESTIA_GRAPHICS    set by the image itself when it holds Chromium and Blender (graphics.dockerfile)
#   CLAUDE_CODE_OAUTH_TOKEN  from `claude setup-token`
#   GH_TOKEN           a GitHub token that may push to the repository; controllerd sends it for github.com only
#
# Three users, so code from the repository never holds a key it does not need:
#   root     this script. It takes both tokens out of its environment at once and runs nothing from the repository.
#   courier  clones and pushes, and is the only one given the GitHub token. It reads the agent's commits as a bundle.
#   agent    runs the setup and Claude Code. It never has the GitHub token, and has Claude's only while Claude runs,
#            after everything the setup left running was stopped.
set -u

# How often a session checks whether Claude is still running, in seconds.
SESSION_POLL=5
# Claude Code by its full path, so nothing the setup puts on the agent's PATH can stand in for it.
CLAUDE=/usr/local/bin/claude
AGENT_HOME=/home/agent
COURIER_HOME=/home/courier
CLONE=/courier/repo
WORK=/work/repo
BUNDLE=/work/push.bundle

# The tokens move into variables that are not exported, so no child process inherits them.
unset claude_token github_token
claude_token=${CLAUDE_CODE_OAUTH_TOKEN:-}
github_token=${GH_TOKEN:-}
unset CLAUDE_CODE_OAUTH_TOKEN GH_TOKEN
# controllerd decides this too; the script holds to it on its own.
case "$HESTIA_REPO" in
  [Hh][Tt][Tt][Pp][Ss]://[Gg][Ii][Tt][Hh][Uu][Bb].[Cc][Oo][Mm]/*) ;;
  *) github_token= ;;
esac
agent_path=$AGENT_HOME/.cargo/bin:$PATH

# Runs a command as the user that works in the repository, with neither token.
as_agent() {
  setpriv --reuid=agent --regid=agent --clear-groups --no-new-privs \
    env HOME="$AGENT_HOME" USER=agent LOGNAME=agent PATH="$agent_path" "$@"
}

# The same, with Claude's token in the environment, for Claude alone.
as_claude() (
  CLAUDE_CODE_OAUTH_TOKEN=$claude_token
  export CLAUDE_CODE_OAUTH_TOKEN
  as_agent "$@"
)

# Runs git as the courier. The token is in the courier's environment only, which no other user can read, and git is
# told to offer it to github.com alone, whatever address a redirect or the clone names.
courier() (
  HESTIA_PUSH_TOKEN=$github_token
  export HESTIA_PUSH_TOKEN
  setpriv --reuid=courier --regid=courier --clear-groups --no-new-privs \
    env HOME="$COURIER_HOME" USER=courier LOGNAME=courier GIT_TERMINAL_PROMPT=0 \
    git -c credential.helper= -c core.hooksPath=/dev/null \
    -c credential.https://github.com.helper='!f() { echo username=x-access-token; echo "password=$HESTIA_PUSH_TOKEN"; }; f' "$@"
)

# Stops every process the agent's user left running. The kill reaches all of them but the one that sends it.
stop_agent() {
  as_agent sh -c 'kill -KILL -1' 2>/dev/null
  return 0
}

result() {
  printf 'HESTIA_RESULT {"stage":"%s","exit":%s,"pushed":%s,"branch":"%s","commits":%s}\n' "$1" "$2" "$3" "$HESTIA_BRANCH" "${4:-0}"
}

TASK=$(printf '%s' "${HESTIA_TASK_B64:-}" | base64 -d) || { result decode 1 false; exit 1; }
SETUP=$(printf '%s' "${HESTIA_SETUP_B64:-}" | base64 -d) || { result decode 1 false; exit 1; }

if [ -n "${HESTIA_BASE:-}" ]; then
  courier clone --quiet --no-checkout --branch "$HESTIA_BASE" "$HESTIA_REPO" "$CLONE" || { result clone 1 false; exit 1; }
else
  courier clone --quiet --no-checkout "$HESTIA_REPO" "$CLONE" || { result clone 1 false; exit 1; }
fi
start=$(courier -C "$CLONE" rev-parse --verify HEAD) || { result branch 1 false; exit 1; }

# The agent works in its own copy, so nothing it writes to .git is ever read by the courier.
as_agent cp -R "$CLONE" "$WORK" || { result clone 1 false; exit 1; }
cd "$WORK" || { result clone 1 false; exit 1; }
as_agent git config --global user.name "${HESTIA_GIT_NAME:-Hestia agent}"
as_agent git config --global user.email "${HESTIA_GIT_EMAIL:-agent@hestia.invalid}"
as_agent git reset -q --hard "$start" || { result branch 1 false; exit 1; }
as_agent git checkout -q -b "$HESTIA_BRANCH" || { result branch 1 false; exit 1; }

# The setup: the owner's command for this repository, then the repository's own script. A failed setup is reported
# and the run goes on, so Claude can see what is missing and say so. Neither script can see a token.
if [ -n "$SETUP" ]; then
  echo "hestia: running the setup command"
  as_agent sh -c "$SETUP" || echo "hestia: the setup command failed"
fi
if [ -f .hestia/setup.sh ]; then
  echo "hestia: running .hestia/setup.sh"
  as_agent sh .hestia/setup.sh || echo "hestia: .hestia/setup.sh failed"
fi
# What the setup left running would otherwise wait for Claude's token and read it from the next process.
stop_agent

# In the image with graphics tools, Claude is told what is there and how to start it, since a browser's own sandbox
# cannot start inside this one.
TOOLS=
if [ -n "${HESTIA_GRAPHICS:-}" ]; then
  TOOLS=" This sandbox has graphics tools. Blender runs headless as blender -b. Chromium is at ${CHROME_BIN:-chromium}, which already passes --no-sandbox; a browser you start another way, such as one Playwright downloads, needs --no-sandbox too. Run nvidia-smi to see whether a graphics card is here: Blender's Cycles can render on it. Chromium may still draw WebGL on the CPU, so give it time."
fi

if [ "${HESTIA_MODE:-run}" = session ]; then
  GUIDE="You are working in a Hestia session on another machine, in a fresh sandbox, on git branch $HESTIA_BRANCH. The owner is talking to you live. Work only in this repository. Commit your work with clear Conventional Commit messages as you go; Hestia pushes the branch when the session ends, when the owner types /exit, so never push yourself.$TOOLS"
  # Claude Code's first-run screens (theme, trusting the folder, skipping prompts) are answered here, since the
  # sandbox is new every time and the owner already chose all three by starting a session. The files are written as
  # the agent: a link the setup left in its home must not lead root anywhere.
  as_agent sh -s "$WORK" "$TASK" "$GUIDE" <<'PREPARE'
cat > "$HOME/.claude.json" <<EOF
{"hasCompletedOnboarding":true,"bypassPermissionsModeAccepted":true,"theme":"dark","projects":{"$1":{"hasTrustDialogAccepted":true,"hasCompletedProjectOnboarding":true}}}
EOF
printf '%s' "$2" > "$HOME/hestia-task"
printf '%s' "$3" > "$HOME/hestia-guide"
cat > "$HOME/hestia-claude.sh" <<'EOF'
cd "$1" || exit 1
unset CI
if [ -s "$HOME/hestia-task" ]; then
  "$2" --permission-mode bypassPermissions --append-system-prompt "$(cat "$HOME/hestia-guide")" "$(cat "$HOME/hestia-task")"
else
  "$2" --permission-mode bypassPermissions --append-system-prompt "$(cat "$HOME/hestia-guide")"
fi
EOF
# Esc reaches Claude at once, focus is passed on, no status bar under Claude's own, and a long scrollback.
printf 'set -g escape-time 10\nset -g focus-events on\nset -g status off\nset -g history-limit 50000\n' > "$HOME/.tmux.conf"
PREPARE
  as_claude tmux new-session -d -s claude -x 200 -y 50 "sh $AGENT_HOME/hestia-claude.sh $WORK $CLAUDE"
  echo "hestia: session started; attach from the Hestia window"
  waited=0
  while as_agent tmux has-session -t claude 2>/dev/null; do
    if [ "$waited" -ge "${HESTIA_MAX_SECONDS:-3600}" ]; then
      echo "hestia: the session reached its time limit"
      as_agent tmux kill-session -t claude
      break
    fi
    sleep "$SESSION_POLL"
    waited=$((waited + SESSION_POLL))
  done
  code=0
else
  GUIDE="You are a sub-agent running in a Hestia sandbox on another machine, on git branch $HESTIA_BRANCH. Work only in this repository. Commit your work with clear Conventional Commit messages as you go; Hestia pushes the branch when you finish, so never push yourself. Finish with a short report: what you changed, what you checked, and anything left undone.$TOOLS"
  as_claude timeout "${HESTIA_MAX_SECONDS:-3600}" "$CLAUDE" -p "$TASK" --output-format stream-json --verbose \
    --permission-mode bypassPermissions --append-system-prompt "$GUIDE"
  code=$?
fi
stop_agent

as_agent git add -A
as_agent git diff --cached --quiet || as_agent git commit -q -m "chore: work left uncommitted by the Hestia agent"
commits=$(as_agent git rev-list --count "$start..$HESTIA_BRANCH" 2>/dev/null)
# The agent's git answered this, so it is checked before it is counted with.
case "$commits" in
  '' | *[!0-9]* | ??????????*) commits=0 ;;
esac
pushed=false
if [ "$commits" -gt 0 ]; then
  as_agent rm -rf "$BUNDLE"
  as_agent git bundle create --quiet "$BUNDLE" "$start..$HESTIA_BRANCH" \
    && as_agent chmod 644 "$BUNDLE" \
    && courier -C "$CLONE" fetch --quiet --no-tags "$BUNDLE" "refs/heads/$HESTIA_BRANCH:refs/heads/$HESTIA_BRANCH" \
    && courier -C "$CLONE" push --quiet origin "refs/heads/$HESTIA_BRANCH:refs/heads/$HESTIA_BRANCH" \
    && pushed=true
fi
if [ "${HESTIA_MODE:-run}" = session ]; then
  printf '{"type":"result","result":"Session ended: %s commits on %s, pushed: %s."}\n' "$commits" "$HESTIA_BRANCH" "$pushed"
fi
result done "$code" "$pushed" "$commits"
exit "$code"
