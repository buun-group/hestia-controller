//! Following agent runs: every little while, and whenever an agent asks after one, look at each live run's sandbox.
//! A finished sandbox's output gives the report (Claude's final answer) and the `HESTIA_RESULT` line (exit code, push,
//! commits); then the sandbox is removed. A sandbox that vanished fails its run.

use std::time::Duration;

use hestia_core::SandboxState;
use hestia_proto::{AgentRun, RunStatus};
use serde_json::Value;

use super::runs::{self, Ending};
use super::spawn::blocking;
use crate::api::AppState;

/// How often live runs are looked at when nobody asks.
const EVERY: Duration = Duration::from_secs(20);
/// How much of a finished sandbox's output is read.
const FINAL_OUTPUT: usize = 512 * 1024;
/// How much of a running sandbox's output is read for its progress.
const PROGRESS_OUTPUT: usize = 64 * 1024;
/// How many of Claude's latest messages make up the progress.
const PROGRESS_MESSAGES: usize = 4;
/// The line the sandbox ends with.
const RESULT_MARK: &str = "HESTIA_RESULT ";
/// What stands where a token was printed.
const HIDDEN: &str = "[token hidden]";
/// When a sandbox printed no report, the last of its output stands in, this long.
const TAIL: usize = 2000;

/// Looks at live runs every [`EVERY`], for as long as the daemon runs.
pub async fn follow(state: AppState) {
    let mut tick = tokio::time::interval(EVERY);
    loop {
        tick.tick().await;
        refresh(&state).await;
    }
}

/// Looks at every running run once, and ends the ones whose sandbox stopped.
pub async fn refresh(state: &AppState) {
    let store = state.store.clone();
    let Ok(live) = blocking(move || runs::live(&store)).await else { return };
    for run in live.into_iter().filter(|run| run.status == RunStatus::Running) {
        look(state, &run).await;
    }
}

/// Looks at one running run's sandbox.
async fn look(state: &AppState, run: &AgentRun) {
    let Some(provider) = state.providers.owner(&run.provider) else { return };
    let Some(sandboxes) = provider.sandboxes() else { return };
    let name = super::sandbox(run.id);
    let ending = match sandboxes.state(&name).await {
        Ok(SandboxState::Running) | Err(_) => return,
        Ok(SandboxState::Missing) => {
            Outcome { status: RunStatus::Failed, exit_code: None, pushed: false, commits: 0, report: "The sandbox vanished before it finished.".to_owned() }
        }
        Ok(SandboxState::Exited(code)) => {
            let output = sandboxes.logs(&name, FINAL_OUTPUT).await.unwrap_or_default();
            let mut read = read(&output, code);
            read.report = hide(&read.report, &keys(state));
            read
        }
    };
    let store = state.store.clone();
    let id = run.id;
    let ended = blocking(move || {
        runs::finish(
            &store,
            id,
            &Ending { status: ending.status, exit_code: ending.exit_code, pushed: ending.pushed, commits: ending.commits, report: &ending.report },
        )
    })
    .await
    .unwrap_or(false);
    if ended {
        let _ = sandboxes.remove(&name).await;
        tracing::info!(id, "agent run ended");
    }
}

/// The latest few things Claude said in a running sandbox, for an agent checking on it.
pub async fn progress(state: &AppState, run: &AgentRun) -> Option<String> {
    if run.status != RunStatus::Running {
        return None;
    }
    let provider = state.providers.owner(&run.provider)?;
    let output = provider.sandboxes()?.logs(&super::sandbox(run.id), PROGRESS_OUTPUT).await.ok()?;
    let said: Vec<String> = output.lines().filter_map(assistant_text).collect();
    let latest = said.len().saturating_sub(PROGRESS_MESSAGES);
    (!said.is_empty()).then(|| hide(&said[latest..].join("\n\n"), &keys(state)))
}

/// The tokens a sandbox was given.
fn keys(state: &AppState) -> Vec<String> {
    [super::CLAUDE_SECRET, super::GIT_SECRET].iter().filter_map(|id| state.secrets.get(id)).collect()
}

/// `text` without any of `keys`: what a sandbox prints is kept and read by agents, so a token it prints must not be.
fn hide(text: &str, keys: &[String]) -> String {
    keys.iter().map(|key| key.trim()).filter(|key| !key.is_empty()).fold(text.to_owned(), |text, key| text.replace(key, HIDDEN))
}

/// How a finished sandbox's output reads.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Outcome {
    status: RunStatus,
    exit_code: Option<i32>,
    pushed: bool,
    commits: u32,
    report: String,
}

/// Reads a finished sandbox's output: the `HESTIA_RESULT` line and Claude's final `result` message.
fn read(output: &str, code: i32) -> Outcome {
    let summary: Option<Value> = output.lines().rev().find_map(|line| line.strip_prefix(RESULT_MARK)).and_then(|json| serde_json::from_str(json).ok());
    let report = output
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|message| message["type"] == "result")
        .and_then(|message| message["result"].as_str().map(str::to_owned));
    let stage = summary.as_ref().and_then(|summary| summary["stage"].as_str()).unwrap_or("unknown");
    let exit_code = summary.as_ref().and_then(|summary| summary["exit"].as_i64()).and_then(|exit| i32::try_from(exit).ok()).or(Some(code));
    let pushed = summary.as_ref().and_then(|summary| summary["pushed"].as_bool()).unwrap_or(false);
    let commits = summary.as_ref().and_then(|summary| summary["commits"].as_u64()).and_then(|commits| u32::try_from(commits).ok()).unwrap_or(0);
    let ok = stage == "done" && exit_code == Some(0);
    let report = report.unwrap_or_else(|| {
        let start = output.len().saturating_sub(TAIL);
        let start = (start..output.len()).find(|at| output.is_char_boundary(*at)).unwrap_or(output.len());
        let failed_at = match stage {
            "clone" => "Cloning the repository failed. Check the git token can read it. ",
            "branch" => "Making the branch failed. ",
            "decode" => "The task could not be read. ",
            _ => "",
        };
        format!("{failed_at}{}", output[start..].trim())
    });
    Outcome { status: if ok { RunStatus::Finished } else { RunStatus::Failed }, exit_code, pushed, commits, report }
}

/// The text of one of Claude's messages in `stream-json` output, if the line is one.
fn assistant_text(line: &str) -> Option<String> {
    let message: Value = serde_json::from_str(line).ok()?;
    if message["type"] != "assistant" {
        return None;
    }
    let text: Vec<&str> =
        message["message"]["content"].as_array()?.iter().filter(|part| part["type"] == "text").filter_map(|part| part["text"].as_str()).collect();
    (!text.is_empty()).then(|| text.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINISHED: &str = r#"{"type":"system","subtype":"init"}
{"type":"assistant","message":{"content":[{"type":"text","text":"Looking at the tests."}]}}
{"type":"result","subtype":"success","result":"Fixed two tests in parse.rs. cargo test passes."}
HESTIA_RESULT {"stage":"done","exit":0,"pushed":true,"branch":"hestia/agent-3","commits":2}
"#;

    #[test]
    fn a_finished_run_reads_its_report_and_push() {
        let outcome = read(FINISHED, 0);
        assert_eq!(outcome.status, RunStatus::Finished);
        assert!(outcome.pushed);
        assert_eq!(outcome.commits, 2);
        assert_eq!(outcome.report, "Fixed two tests in parse.rs. cargo test passes.");
    }

    #[test]
    fn a_token_a_sandbox_prints_is_not_kept() {
        let keys = ["sk-one".to_owned(), " ghp-two\n".to_owned(), String::new()];
        assert_eq!(hide("a sk-one b ghp-two c", &keys), "a [token hidden] b [token hidden] c");
        assert_eq!(hide("nothing here", &keys), "nothing here");
    }

    #[test]
    fn a_failed_clone_says_what_to_check() {
        let outcome =
            read("fatal: could not read Username\nHESTIA_RESULT {\"stage\":\"clone\",\"exit\":1,\"pushed\":false,\"branch\":\"b\",\"commits\":0}\n", 1);
        assert_eq!(outcome.status, RunStatus::Failed);
        assert!(outcome.report.starts_with("Cloning the repository failed"));
    }

    #[test]
    fn progress_is_what_claude_said() {
        let said: Vec<String> = FINISHED.lines().filter_map(assistant_text).collect();
        assert_eq!(said, vec!["Looking at the tests.".to_owned()]);
    }
}
