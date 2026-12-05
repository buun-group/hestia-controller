//! Readings a machine sent: `hestia-reporter` runs the same script on the machine and the daemon's report route drops
//! its output here, by connection id, for that connection's provider to read on its next poll. Only the latest
//! report of each machine is kept.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use hestia_core::{ProviderError, Result};

use crate::SILENT_AFTER;
use crate::parse::{self, Reading};

/// The most patience a reporter can ask for: one that says it sends at least this often.
const LONGEST_SILENCE: Duration = Duration::from_mins(30);
/// How many of its own longest waits a reporter may miss before it counts as silent.
const MISSED_SENDS: u32 = 3;

/// One machine's latest report: when it came, the script's output, and how long it may go quiet.
type Report = (Instant, String, Duration);

/// The latest report of each machine, by connection id.
static REPORTS: Mutex<BTreeMap<String, Report>> = Mutex::new(BTreeMap::new());

/// Keeps `output`, the script's output a reporter sent, as connection `id`'s latest report.
pub fn deliver(id: &str, output: String) {
    deliver_every(id, output, None);
}

/// Keeps `output` as connection `id`'s latest report, from a reporter that sends at least every `every` seconds: one
/// that sends only when something changes counts as silent after missing a few of those, not after a minute.
pub fn deliver_every(id: &str, output: String, every: Option<u64>) {
    let quiet = every.map_or(SILENT_AFTER, |every| (Duration::from_secs(every) * MISSED_SENDS).clamp(SILENT_AFTER, LONGEST_SILENCE));
    REPORTS.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_owned(), (Instant::now(), output, quiet));
}

/// Connection `id`'s latest report; none before the first.
pub(crate) fn latest(id: &str) -> Option<Report> {
    REPORTS.lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned()
}

/// Forgets connection `id`'s reports, for when it is removed.
pub fn forget(id: &str) {
    REPORTS.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
}

impl crate::HostProvider {
    /// The latest report a reporter sent, and the one before it. Before the first, the machine shows by its name with
    /// nothing read yet; a report older than the reporter's own patience is an error that says so.
    pub(crate) fn pushed_reading(&self) -> Result<(Arc<Reading>, Option<Arc<Reading>>)> {
        let mut readings = self.readings.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((at, output, quiet)) = latest(&self.info.id) else {
            let waiting = Reading { hostname: self.info.label.clone(), ..Reading::default() };
            return Ok((Arc::new(waiting), None));
        };
        let age = at.elapsed();
        if age > quiet {
            return Err(ProviderError::Protocol {
                provider: self.info.id.clone(),
                reason: format!("hestia-reporter has sent nothing for {} seconds. Is the machine on, and the reporter running?", age.as_secs()),
            });
        }
        // A report counts once: a new one moves the last into the start of the interval CPU and network are read over.
        let fresh = readings.now.as_ref().is_none_or(|(seen, _)| *seen != at);
        if fresh {
            readings.then = readings.now.take().map(|(_, now)| now);
            readings.now = Some((at, Arc::new(parse::reading(&output))));
        }
        let now = readings.now.as_ref().map(|(_, now)| Arc::clone(now)).unwrap_or_default();
        Ok((now, readings.then.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_report_is_kept() {
        deliver("inbox-test", "first".to_owned());
        deliver("inbox-test", "second".to_owned());
        assert_eq!(latest("inbox-test").map(|(_, output, _)| output).as_deref(), Some("second"));
        forget("inbox-test");
        assert!(latest("inbox-test").is_none());
    }
}
