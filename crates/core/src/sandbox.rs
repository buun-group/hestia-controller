//! Sandboxes: a throwaway box on a machine Hestia manages, started to do one piece of work and removed after, such
//! as a Claude agent working on a branch. A provider that can start them answers [`Provider::sandboxes`]; the daemon
//! picks the machine with [`place`] and never needs to know whether the box is a container, a VM clone or a pod.
//!
//! [`Provider::sandboxes`]: crate::Provider::sandboxes

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::Result;

/// The name every sandbox Hestia starts begins with, so adapters can tell them apart from the owner's own.
pub const SANDBOX_PREFIX: &str = "hestia-agent-";

/// What to start.
#[derive(Debug, Clone, PartialEq)]
pub struct SandboxSpec {
    /// The box's name, which starts with [`SANDBOX_PREFIX`].
    pub name: String,
    /// The image to start, such as `hestia-agent:1`.
    pub image: String,
    /// The most CPU cores it may use.
    pub cpus: f32,
    /// The most memory it may use, in MiB.
    pub memory_mib: u32,
    /// The environment, secrets included. An adapter must never put these on a command line another user could read.
    pub env: Vec<(String, String)>,
    /// The longest it may run, in seconds, before the machine stops it.
    pub max_seconds: u64,
    /// Shared memory for it, in MiB, or zero for the machine's default. A browser draws through shared memory and
    /// crashes on the little a container gets by default.
    pub shm_mib: u32,
    /// True to hand it the machine's graphics cards, when the machine has any it can hand to a box. A machine
    /// without one starts it all the same.
    pub gpu: bool,
}

/// How a sandbox is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxState {
    /// Still working.
    Running,
    /// Finished, with its exit code.
    Exited(i32),
    /// Gone: removed, or never started.
    Missing,
}

/// How much room a machine has for sandboxes now.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Room {
    /// Cores the machine has.
    pub cores: f32,
    /// CPU in use now, as a percentage of the whole machine.
    pub cpu_used: f64,
    /// Memory free now, in MiB.
    pub memory_free_mib: u64,
}

/// A machine that can start sandboxes.
#[async_trait]
pub trait Sandboxes: Send + Sync {
    /// How much room the machine has now.
    async fn room(&self) -> Result<Room>;

    /// Makes sure `image` is on the machine, building it from `dockerfile` (with `files` beside it, by name) when it
    /// is missing. Slow the first time; quick after.
    async fn prepare(&self, image: &str, dockerfile: &str, files: &[(&str, &str)]) -> Result<()>;

    /// Starts a sandbox and leaves it running.
    async fn start(&self, spec: &SandboxSpec) -> Result<()>;

    /// How the sandbox called `name` is doing.
    async fn state(&self, name: &str) -> Result<SandboxState>;

    /// The last `bytes` of what the sandbox printed.
    async fn logs(&self, name: &str, bytes: usize) -> Result<String>;

    /// Stops and removes the sandbox. Removing one already gone is not an error.
    async fn remove(&self, name: &str) -> Result<()>;

    /// Opens a terminal of `cols` by `rows` on the interactive session inside sandbox `name`, for the owner to watch
    /// and type to. Answers the two halves: one reads what the session draws, one sends keys and sizes.
    async fn attach(&self, name: &str, cols: u16, rows: u16) -> Result<(Box<dyn TermReader>, Box<dyn TermWriter>)>;
}

/// What a terminal sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermOutput {
    /// Bytes to draw: text and escape sequences.
    Data(Vec<u8>),
    /// It ended, and why, in words.
    Closed(String),
}

/// The half of a terminal that reads.
#[async_trait]
pub trait TermReader: Send {
    /// The next thing it sends; [`TermOutput::Closed`] once it has ended.
    async fn next(&mut self) -> TermOutput;
}

/// The half of a terminal that writes.
#[async_trait]
pub trait TermWriter: Send + Sync {
    /// Sends keys.
    async fn send(&self, bytes: &[u8]) -> Result<()>;
    /// Tells it its new size.
    async fn resize(&self, cols: u16, rows: u16) -> Result<()>;
    /// Hangs up.
    async fn close(self: Box<Self>);
}

/// A machine the daemon may place a sandbox on.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// The provider id.
    pub provider: String,
    /// Its room now, or none when it did not answer.
    pub room: Option<Room>,
    /// Sandboxes Hestia has running there now.
    pub running: u32,
    /// The most the owner allows there at once.
    pub max: u32,
}

/// What a sandbox needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Need {
    /// Cores.
    pub cpus: f32,
    /// Memory, in MiB.
    pub memory_mib: u32,
}

/// Picks the machine with the most free CPU that has room for `need` and is under its cap; none when no machine fits.
/// A machine asked for by name is the only candidate. Ties go to the one with fewer sandboxes running.
#[must_use]
pub fn place<'a>(candidates: &'a [Candidate], need: Need, asked: Option<&str>) -> Option<&'a Candidate> {
    candidates
        .iter()
        .filter(|candidate| asked.is_none_or(|asked| candidate.provider == asked))
        .filter(|candidate| candidate.running < candidate.max)
        .filter_map(|candidate| {
            let room = candidate.room?;
            let free_cores = f64::from(room.cores) * (100.0 - room.cpu_used).max(0.0) / 100.0;
            let fits = free_cores >= f64::from(need.cpus) && room.memory_free_mib >= u64::from(need.memory_mib);
            fits.then_some((candidate, free_cores))
        })
        .max_by(|(a, a_free), (b, b_free)| a_free.total_cmp(b_free).then(b.running.cmp(&a.running)))
        .map(|(candidate, _)| candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(provider: &str, cores: f32, cpu_used: f64, memory_free_mib: u64, running: u32) -> Candidate {
        Candidate { provider: provider.to_owned(), room: Some(Room { cores, cpu_used, memory_free_mib }), running, max: 2 }
    }

    const NEED: Need = Need { cpus: 2.0, memory_mib: 4096 };

    #[test]
    fn the_idlest_machine_that_fits_wins() {
        let machines = [machine("busy", 16.0, 90.0, 32_000, 0), machine("idle", 8.0, 10.0, 16_000, 0)];
        assert_eq!(place(&machines, NEED, None).map(|chosen| chosen.provider.as_str()), Some("idle"));
    }

    #[test]
    fn a_full_machine_or_one_at_its_cap_is_passed_over() {
        let machines = [machine("small", 8.0, 0.0, 1_000, 0), machine("capped", 8.0, 0.0, 16_000, 2)];
        assert_eq!(place(&machines, NEED, None), None);
    }

    #[test]
    fn a_machine_asked_for_is_the_only_candidate() {
        let machines = [machine("a", 32.0, 0.0, 64_000, 0), machine("b", 8.0, 50.0, 16_000, 0)];
        assert_eq!(place(&machines, NEED, Some("b")).map(|chosen| chosen.provider.as_str()), Some("b"));
        assert_eq!(place(&machines, NEED, Some("c")), None);
    }

    #[test]
    fn a_machine_that_did_not_answer_is_never_chosen() {
        let machines = [Candidate { provider: "away".to_owned(), room: None, running: 0, max: 4 }];
        assert_eq!(place(&machines, NEED, None), None);
    }
}
