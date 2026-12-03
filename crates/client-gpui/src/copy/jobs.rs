//! The Active jobs page: every resource doing work now, from any adapter.

use hestia_core::JobKind;

/// The page's name, in the sidebar, the palette and its heading.
pub const JOBS: &str = "Active jobs";
/// Under the heading.
pub const JOBS_LEAD: &str = "Everything running now: CI runners at work, runner pods and containers, batch jobs.";
/// Nothing running.
pub const JOBS_NONE: &str = "Nothing is running. Busy GitHub runners, runner pods on k3s and runner containers on a Linux machine show here.";
/// Before where a job runs.
pub const JOB_ON: &str = "On";
/// When the adapter gives no CPU or memory reading for a job.
pub const JOB_NO_READING: &str = "No reading";
/// When the adapter does not know when a job started.
pub const JOB_STARTED_UNKNOWN: &str = "Running";

/// A job's kind, as its pill.
#[must_use]
pub fn job_kind(kind: JobKind) -> &'static str {
    match kind {
        JobKind::Ci => "CI",
        JobKind::Batch => "Batch",
    }
}
