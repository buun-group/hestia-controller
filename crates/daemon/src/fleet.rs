//! Compute agents: Claude agents the owner's own Claude starts on other machines over MCP, each in a sandbox that
//! clones a repository, works on its own branch, pushes it and reports. The machine is the idlest one the owner lent
//! that has room ([`hestia_core::place`]); the sandbox image is built on it from `deploy/agent/` the first time.
//!
//! - `runs.rs`: the tables.
//! - `spawn.rs`: placing and starting a run, and stopping one.
//! - `watch.rs`: following runs to their end and reading their reports.
//! - `tools.rs`: the MCP tools.
//! - `routes.rs`: the owner's API for the limits and the keys.
//! - `github.rs`: signing in to GitHub (device flow) for the git token.
//! - `place.rs`: which machines may take a run.
//! - `attach.rs`: the owner's interactive sessions and their terminal stream.
//! - `environments.rs`: each repository's setup command and variables.

pub mod account;
pub mod attach;
pub mod environments;
pub mod github;
mod oauth;
mod place;
pub mod routes;
pub mod runs;
pub mod spawn;
pub mod tools;
pub mod watch;

use hestia_core::SANDBOX_PREFIX;

/// The kept Claude token (from `claude setup-token`) and git token, in `secrets.json`.
pub const CLAUDE_SECRET: &str = "fleet:claude";
pub const GIT_SECRET: &str = "fleet:git";
/// What the audit rows for these settings are about.
const AUDITED: (&str, &str) = ("settings", "compute-agents");
/// The sandbox image's files, sent to a machine to build it there.
const DOCKERFILE: &str = include_str!("../../../deploy/agent/Dockerfile");
const ENTRYPOINT: &str = include_str!("../../../deploy/agent/hestia-agent.sh");
/// The entrypoint's name beside the Dockerfile.
const ENTRYPOINT_NAME: &str = "hestia-agent.sh";
/// The image's name; its tag follows the files, so a changed image is rebuilt.
const IMAGE_NAME: &str = "hestia-agent";
/// FNV-1a, for the image tag.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;
/// The base64 alphabet.
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The branch run `id` works on.
#[must_use]
pub fn branch(id: i64) -> String {
    format!("hestia/agent-{id}")
}

/// The sandbox run `id` runs in.
#[must_use]
pub fn sandbox(id: i64) -> String {
    format!("{SANDBOX_PREFIX}{id}")
}

/// The image, tagged with a hash of its files.
#[must_use]
pub fn image() -> String {
    let hash = [DOCKERFILE, ENTRYPOINT].iter().flat_map(|text| text.bytes()).fold(FNV_OFFSET, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME));
    format!("{IMAGE_NAME}:{hash:016x}")
}

/// The files beside the Dockerfile.
#[must_use]
pub fn image_files() -> (&'static str, [(&'static str, &'static str); 1]) {
    (DOCKERFILE, [(ENTRYPOINT_NAME, ENTRYPOINT)])
}

/// `text` as standard base64, for the task, which an env file can only hold on one line.
#[must_use]
pub fn base64(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = chunk.iter().enumerate().fold(0u32, |acc, (at, byte)| acc | (u32::from(*byte) << (16 - 8 * at)));
        for at in 0..4 {
            if at <= chunk.len() {
                let index = (triple >> (18 - 6 * at)) & 0x3f;
                out.push(char::from(BASE64[index as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(""), "");
        assert_eq!(base64("f"), "Zg==");
        assert_eq!(base64("fo"), "Zm8=");
        assert_eq!(base64("foo"), "Zm9v");
        assert_eq!(base64("Fix the\ntests"), "Rml4IHRoZQp0ZXN0cw==");
    }

    #[test]
    fn the_image_tag_follows_its_files() {
        assert!(image().starts_with("hestia-agent:"));
        assert_eq!(image(), image());
        assert_eq!(sandbox(7), "hestia-agent-7");
    }
}
