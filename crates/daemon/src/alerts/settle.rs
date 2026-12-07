//! What the alerts remember between polls so they ring only for changes that last: when each problem was first seen,
//! when each open alert's problem went missing, and which alerts came back soon after they resolved. Those flap, as a
//! crash-looping pod does, and are reopened and resolved without a word until they stay gone.

use std::collections::{HashMap, HashSet};

use hestia_proto::Alert;

use super::rules::Problem;

/// How long a problem must last before its alert opens, and how long it must be gone before its alert resolves, in
/// milliseconds: a pod that restarts every minute, or a reading over its limit for one poll, does not ring the bell.
pub const SETTLE_MS: u64 = 2 * 60 * 1000;
/// How long after an alert resolves its problem coming back counts as the same trouble, in milliseconds: the alert
/// reopens quietly instead of ringing again.
pub const FLAP_MS: u64 = 30 * 60 * 1000;

/// When each problem was first seen, and when each open alert's problem was first missing, kept between polls so an
/// alert opens and resolves only once the change has lasted.
#[derive(Debug)]
pub struct Settle {
    /// How long a change must last, in milliseconds.
    hold_ms: u64,
    /// How long after resolving a returning problem reopens its alert quietly, in milliseconds.
    pub(super) flap_ms: u64,
    /// Problem subjects, and when each was first seen in an unbroken row of polls.
    seen: HashMap<String, u64>,
    /// Open alert subjects whose problem is missing, and since when.
    pub(super) gone: HashMap<String, u64>,
    /// Alerts reopened because their problem came back soon after they resolved; they resolve without a word.
    pub(super) quiet: HashSet<String>,
}

impl Default for Settle {
    fn default() -> Self {
        Self::new(SETTLE_MS, FLAP_MS)
    }
}

impl Settle {
    /// Waits `hold_ms` before opening or resolving, and reopens quietly a problem back within `flap_ms` of resolving.
    #[must_use]
    pub fn new(hold_ms: u64, flap_ms: u64) -> Self {
        Self { hold_ms, flap_ms, seen: HashMap::new(), gone: HashMap::new(), quiet: HashSet::new() }
    }

    /// Notes the problems seen at `at`, and keeps those that have lasted, or whose alert is already open.
    pub(super) fn ready(&mut self, now: Vec<Problem>, open: &[Alert], at: u64) -> Vec<Problem> {
        self.seen.retain(|subject, _| now.iter().any(|problem| &problem.subject == subject));
        let hold = self.hold_ms;
        now.into_iter()
            .filter(|problem| {
                self.gone.remove(&problem.subject);
                let first = *self.seen.entry(problem.subject.clone()).or_insert(at);
                at.saturating_sub(first) >= hold || open.iter().any(|alert| alert.subject == problem.subject)
            })
            .collect()
    }

    /// True when the open alert `subject`, whose problem is missing at `at`, has been missing long enough to resolve.
    pub(super) fn ended(&mut self, subject: &str, at: u64) -> bool {
        let first = *self.gone.entry(subject.to_owned()).or_insert(at);
        let ended = at.saturating_sub(first) >= self.hold_ms;
        if ended {
            self.gone.remove(subject);
        }
        ended
    }
}
