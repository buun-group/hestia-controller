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
#   CLAUDE_CODE_OAUTH_TOKEN  from `claude setup-token`
#   GH_TOKEN           a token that may push to the repository
set -u

# How often a session checks whether Claude is still running, in seconds.
SESSION_POLL=5

result() {
  printf 'HESTIA_RESULT {"stage":"%s","exit":%s,"pushed":%s,"branch":"%s","commits":%s}\n' "$1" "$2" "$3" "$HESTIA_BRANCH" "${4:-0}"
}

TASK=$(printf '%s' "${HESTIA_TASK_B64:-}" | base64 -d) || { result decode 1 false; exit 1; }
SETUP=$(printf '%s' "${HESTIA_SETUP_B64:-}" | base64 -d) || { result decode 1 false; exit 1; }

git config --global user.name "${HESTIA_GIT_NAME:-Hestia agent}"
git config --global user.email "${HESTIA_GIT_EMAIL:-agent@hestia.invalid}"
# The token is read from the environment when git asks, so it is never written into the clone's remote address.
git config --global credential.helper '!f() { echo username=x-access-token; echo "password=$GH_TOKEN"; }; f'

if [ -n "${HESTIA_BASE:-}" ]; then
  git clone --quiet --branch "$HESTIA_BASE" "$HESTIA_REPO" repo || { result clone 1 false; exit 1; }
else
  git clone --quiet "$HESTIA_REPO" repo || { result clone 1 false; exit 1; }
fi
cd repo || exit 1
WORK=$(pwd)
git checkout -q -b "$HESTIA_BRANCH" || { result branch 1 false; exit 1; }
start=$(git rev-parse HEAD)

# The setup: the owner's command for this repository, then the repository's own script. A failed setup is reported
# and the run goes on, so Claude can see what is missing and say so.
if [ -n "$SETUP" ]; then
  echo "hestia: running the setup command"
  sh -c "$SETUP" || echo "hestia: the setup command failed"
fi
if [ -f .hestia/setup.sh ]; then
  echo "hestia: running .hestia/setup.sh"
  sh .hestia/setup.sh || echo "hestia: .hestia/setup.sh failed"
fi

if [ "${HESTIA_MODE:-run}" = session ]; then
  GUIDE="You are working in a Hestia session on another machine, in a fresh sandbox, on git branch $HESTIA_BRANCH. The owner is talking to you live. Work only in this repository. Commit your work with clear Conventional Commit messages as you go; Hestia pushes the branch when the session ends, when the owner types /exit."
  # Claude Code's first-run screens (theme, trusting the folder, skipping prompts) are answered here, since the
  # sandbox is new every time and the owner already chose all three by starting a session.
  cat > "$HOME/.claude.json" <<EOF
{"hasCompletedOnboarding":true,"bypassPermissionsModeAccepted":true,"theme":"dark","projects":{"$WORK":{"hasTrustDialogAccepted":true,"hasCompletedProjectOnboarding":true}}}
EOF
  printf '%s' "$TASK" > "$HOME/hestia-task"
  printf '%s' "$GUIDE" > "$HOME/hestia-guide"
  cat > "$HOME/hestia-claude.sh" <<'EOF'
cd "$1" || exit 1
unset CI
if [ -s "$HOME/hestia-task" ]; then
  claude --permission-mode bypassPermissions --append-system-prompt "$(cat "$HOME/hestia-guide")" "$(cat "$HOME/hestia-task")"
else
  claude --permission-mode bypassPermissions --append-system-prompt "$(cat "$HOME/hestia-guide")"
fi
EOF
  # Esc reaches Claude at once, focus is passed on, no status bar under Claude's own, and a long scrollback.
  printf 'set -g escape-time 10\nset -g focus-events on\nset -g status off\nset -g history-limit 50000\n' > "$HOME/.tmux.conf"
  tmux new-session -d -s claude -x 200 -y 50 "sh $HOME/hestia-claude.sh $WORK"
  echo "hestia: session started; attach from the Hestia window"
  waited=0
  while tmux has-session -t claude 2>/dev/null; do
    if [ "$waited" -ge "${HESTIA_MAX_SECONDS:-3600}" ]; then
      echo "hestia: the session reached its time limit"
      tmux kill-session -t claude
      break
    fi
    sleep "$SESSION_POLL"
    waited=$((waited + SESSION_POLL))
  done
  code=0
else
  GUIDE="You are a sub-agent running in a Hestia sandbox on another machine, on git branch $HESTIA_BRANCH. Work only in this repository. Commit your work with clear Conventional Commit messages as you go; Hestia pushes the branch when you finish, so never push yourself. Finish with a short report: what you changed, what you checked, and anything left undone."
  timeout "${HESTIA_MAX_SECONDS:-3600}" claude -p "$TASK" --output-format stream-json --verbose \
    --permission-mode bypassPermissions --append-system-prompt "$GUIDE"
  code=$?
fi

git add -A
git diff --cached --quiet || git commit -q -m "chore: work left uncommitted by the Hestia agent"
commits=$(git rev-list --count "$start..HEAD")
pushed=false
if [ "$commits" -gt 0 ]; then
  git push -q origin "$HESTIA_BRANCH" && pushed=true
fi
if [ "${HESTIA_MODE:-run}" = session ]; then
  printf '{"type":"result","result":"Session ended: %s commits on %s, pushed: %s."}\n' "$commits" "$HESTIA_BRANCH" "$pushed"
fi
result done "$code" "$pushed" "$commits"
exit "$code"
