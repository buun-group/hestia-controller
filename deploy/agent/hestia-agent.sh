#!/bin/sh
# One Claude agent run in a Hestia sandbox: clone the repository, make the branch, run Claude Code headless on the task,
# commit what is left, push the branch, and print one HESTIA_RESULT line for controllerd to read.
#
# The environment comes from controllerd through an env file, never a command line:
#   HESTIA_REPO        the repository to clone (https)
#   HESTIA_BASE        the branch to start from (optional; the default branch otherwise)
#   HESTIA_BRANCH      the branch to work on and push
#   HESTIA_TASK_B64    the task, base64, since an env file holds one line a value
#   HESTIA_MAX_SECONDS the longest Claude may run
#   CLAUDE_CODE_OAUTH_TOKEN  from `claude setup-token`
#   GH_TOKEN           a token that may push to the repository
set -u

result() {
  printf 'HESTIA_RESULT {"stage":"%s","exit":%s,"pushed":%s,"branch":"%s","commits":%s}\n' "$1" "$2" "$3" "$HESTIA_BRANCH" "${4:-0}"
}

TASK=$(printf '%s' "$HESTIA_TASK_B64" | base64 -d) || { result decode 1 false; exit 1; }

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
git checkout -q -b "$HESTIA_BRANCH" || { result branch 1 false; exit 1; }
start=$(git rev-parse HEAD)

GUIDE="You are a sub-agent running in a Hestia sandbox on another machine, on git branch $HESTIA_BRANCH. Work only in this repository. Commit your work with clear Conventional Commit messages as you go; Hestia pushes the branch when you finish, so never push yourself. Finish with a short report: what you changed, what you checked, and anything left undone."

timeout "${HESTIA_MAX_SECONDS:-3600}" claude -p "$TASK" --output-format stream-json --verbose \
  --permission-mode bypassPermissions --append-system-prompt "$GUIDE"
code=$?

git add -A
git diff --cached --quiet || git commit -q -m "chore: work left uncommitted by the Hestia agent"
commits=$(git rev-list --count "$start..HEAD")
pushed=false
if [ "$commits" -gt 0 ]; then
  git push -q origin "$HESTIA_BRANCH" && pushed=true
fi
result done "$code" "$pushed" "$commits"
exit "$code"
