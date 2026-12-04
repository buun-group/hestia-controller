//! Readings a machine sent: `hestia-reporter` runs the same script on the machine and the daemon's report route drops
//! its output here, by connection id, for that connection's provider to read on its next poll. Only the latest
//! report of each machine is kept.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use hestia_core::{ProviderError, Result};

use crate::SILENT_AFTER;
use crate::parse::{self, Reading};

/// The latest report of each machine, by connection id, with when it came.
static REPORTS: Mutex<BTreeMap<String, (Instant, String)>> = Mutex::new(BTreeMap::new());

/// Keeps `output`, the script's output a reporter sent, as connection `id`'s latest report.
pub fn deliver(id: &str, output: String) {
    REPORTS.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_owned(), (Instant::now(), output));
}

/// Connection `id`'s latest report and when it came; none before the first.
pub(crate) fn latest(id: &str) -> Option<(Instant, String)> {
    REPORTS.lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned()
}

/// Forgets connection `id`'s reports, for when it is removed.
pub fn forget(id: &str) {
    REPORTS.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
}

impl crate::HostProvider {
    /// The latest report a reporter sent, and the one before it. Before the first, the machine shows by its name with
    /// nothing read yet; a report older than [`SILENT_AFTER`] is an error that says so.
    pub(crate) fn pushed_reading(&self) -> Result<(Arc<Reading>, Option<Arc<Reading>>)> {
        let mut readings = self.readings.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((at, output)) = latest(&self.info.id) else {
            let waiting = Reading { hostname: self.info.label.clone(), ..Reading::default() };
            return Ok((Arc::new(waiting), None));
        };
        let age = at.elapsed();
        if age > SILENT_AFTER {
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
        assert_eq!(latest("inbox-test").map(|(_, output)| output).as_deref(), Some("second"));
        forget("inbox-test");
        assert!(latest("inbox-test").is_none());
    }
}
