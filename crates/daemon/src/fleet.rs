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
//! - `environments.rs`: each repository's setup command, variables and whether its sandboxes get graphics tools.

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
/// The graphics tools (Chromium and Blender), joined into the Dockerfile for a sandbox that asks for them.
const GRAPHICS: &str = include_str!("../../../deploy/agent/graphics.dockerfile");
/// Where the graphics tools join the Dockerfile: above its entrypoint, so a changed script rebuilds no tools.
const ENTRYPOINT_MARK: &str = "# The entrypoint goes in last";
/// Shared memory for a sandbox with graphics, in MiB: a browser draws through it and crashes on Docker's 64 MiB.
pub const GRAPHICS_SHM_MIB: u32 = 2048;
/// The entrypoint's name beside the Dockerfile.
const ENTRYPOINT_NAME: &str = "hestia-agent.sh";
/// The image's name; its tag follows the files, so a changed image is rebuilt.
const IMAGE_NAME: &str = "hestia-agent";
/// The name of the image with the graphics tools.
const GRAPHICS_IMAGE_NAME: &str = "hestia-agent-graphics";
/// FNV-1a, for the image tag.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;
/// The base64 alphabet.
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The connections that can start sandboxes now, by provider id: the ones the owner may lend.
#[must_use]
pub fn lendable(state: &crate::api::AppState) -> Vec<String> {
    state.providers.current().iter().filter(|provider| provider.sandboxes().is_some()).map(|provider| provider.info().id).collect()
}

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

/// The Dockerfile a sandbox is built from, with the graphics tools joined in when `graphics` is set.
#[must_use]
pub fn dockerfile(graphics: bool) -> String {
    if graphics { DOCKERFILE.replacen(ENTRYPOINT_MARK, &format!("{GRAPHICS}\n{ENTRYPOINT_MARK}"), 1) } else { DOCKERFILE.to_owned() }
}

/// The image, tagged with a hash of its files. The one with graphics tools has its own name.
#[must_use]
pub fn image(graphics: bool) -> String {
    let dockerfile = dockerfile(graphics);
    let hash =
        [dockerfile.as_str(), ENTRYPOINT].iter().flat_map(|text| text.bytes()).fold(FNV_OFFSET, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME));
    format!("{}:{hash:016x}", if graphics { GRAPHICS_IMAGE_NAME } else { IMAGE_NAME })
}

/// The files beside the Dockerfile.
#[must_use]
pub fn image_files() -> [(&'static str, &'static str); 1] {
    [(ENTRYPOINT_NAME, ENTRYPOINT)]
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
        assert!(image(false).starts_with("hestia-agent:"));
        assert_eq!(image(false), image(false));
        assert_eq!(sandbox(7), "hestia-agent-7");
    }

    #[test]
    fn graphics_tools_join_above_the_entrypoint_as_their_own_image() {
        assert_eq!(dockerfile(false), DOCKERFILE);
        let joined = dockerfile(true);
        let (tools, entrypoint) = (joined.find("blender").unwrap_or(usize::MAX), joined.find("COPY hestia-agent.sh").unwrap_or(0));
        assert!(tools < entrypoint, "the tools must be built before the entrypoint is copied in");
        assert!(joined.ends_with(DOCKERFILE.rsplit(ENTRYPOINT_MARK).next().unwrap_or_default()));
        assert!(image(true).starts_with("hestia-agent-graphics:"));
        assert_ne!(image(true).rsplit(':').next(), image(false).rsplit(':').next());
    }
}
