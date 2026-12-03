//! Placing a sandbox: every machine lent to agents with its room now, and, when none fits, why, machine by machine.

use hestia_core::{Candidate, Need};
use hestia_proto::{AgentRun, FleetSettings};

use crate::api::AppState;

/// MiB in a GiB, for the words.
const MIB_PER_GIB: f64 = 1024.0;

/// Every machine lent to agents, with its room now and the runs Hestia has on it.
pub async fn candidates(state: &AppState, settings: &FleetSettings, live: &[AgentRun]) -> Vec<Candidate> {
    let mut out = Vec::with_capacity(settings.workers.len());
    for worker in &settings.workers {
        let running = u32::try_from(live.iter().filter(|run| run.provider == worker.provider).count()).unwrap_or(u32::MAX);
        let provider = state.providers.owner(&worker.provider);
        let room = match provider.as_ref().and_then(|provider| provider.sandboxes()) {
            Some(sandboxes) => sandboxes.room().await.ok(),
            None => None,
        };
        out.push(Candidate { provider: worker.provider.clone(), room, running, max: worker.max });
    }
    out
}

/// Why no machine took the ask, machine by machine.
pub fn no_room(candidates: &[Candidate], need: Need, asked: Option<&str>) -> String {
    let lines: Vec<String> = candidates
        .iter()
        .filter(|candidate| asked.is_none_or(|asked| candidate.provider == asked))
        .map(|candidate| match candidate.room {
            None => format!("{} did not answer or cannot start sandboxes", candidate.provider),
            Some(_) if candidate.running >= candidate.max => format!("{} already runs {} of its {}", candidate.provider, candidate.running, candidate.max),
            Some(room) => format!(
                "{} has {:.1} free cores and {:.1} GiB free",
                candidate.provider,
                f64::from(room.cores) * (100.0 - room.cpu_used).max(0.0) / 100.0,
                f64::from(u32::try_from(room.memory_free_mib).unwrap_or(u32::MAX)) / MIB_PER_GIB
            ),
        })
        .collect();
    let want = format!("Each agent needs {} cores and {:.1} GiB.", need.cpus, f64::from(need.memory_mib) / MIB_PER_GIB);
    if lines.is_empty() {
        return format!("No machine called {:?} is lent to agents. Call list_compute for the machines.", asked.unwrap_or_default());
    }
    format!("No machine has room now. {want} {}. Try again later, or ask for a smaller task.", lines.join("; "))
}
