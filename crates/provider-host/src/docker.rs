//! Sandboxes on a Linux machine: Docker containers Hestia starts for one piece of work, such as a Claude agent, and
//! removes after. Every command is a script sent on standard input to `sh -s`, so the secrets in a sandbox's
//! environment never sit on a command line another user on the machine could read with `ps`.

use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::Duration;

use async_trait::async_trait;
use hestia_core::{ProviderError, Result, Room, SANDBOX_PREFIX, SandboxSpec, SandboxState, Sandboxes, TermReader, TermWriter};

use crate::{HostProvider, Source, keyprint, map, probe};

/// How long a quick Docker command may take.
const QUICK: Duration = Duration::from_secs(30);
/// How long building the image may take the first time.
const BUILD: Duration = Duration::from_mins(30);
/// The most of a command's output kept.
const OUTPUT_LIMIT: usize = 256 * 1024;
/// Ends a file written by a heredoc. A file holding this line is refused rather than cut short.
const END_MARK: &str = "HESTIA_END_OF_FILE";
/// The network sandboxes share: they reach out through it, but not one another, nor the machine's other containers.
const NETWORK: &str = "hestia-sandboxes";
/// What a sandbox may not do: no Linux capability but the two its entrypoint changes user with, no way to gain more
/// from a set-user-id program, and a bound on processes so a fork bomb stays inside.
const LIMITS: &str = "--cap-drop ALL --cap-add SETUID --cap-add SETGID --security-opt no-new-privileges --pids-limit 4096";
/// Hands a sandbox the machine's graphics cards, for drawing and for compute.
const GPU: &str = " --gpus all -e NVIDIA_DRIVER_CAPABILITIES=all";
/// Bytes in a MiB.
const MIB: f64 = 1024.0 * 1024.0;

/// What a script did.
struct Done {
    output: String,
    errors: String,
    ok: bool,
}

impl HostProvider {
    /// Runs `script` with `sh -s` on the machine and waits up to `timeout`.
    async fn script(&self, script: String, timeout: Duration) -> Result<Done> {
        let provider = self.info.id.clone();
        match &self.source {
            Source::Local => {
                let ran = tokio::time::timeout(timeout, tokio::task::spawn_blocking(move || local(&script))).await;
                match ran {
                    Ok(Ok(Ok(done))) => Ok(done),
                    Ok(Ok(Err(error))) => Err(ProviderError::Unsupported { provider, what: format!("running Docker here needs a POSIX shell: {error}") }),
                    Ok(Err(error)) => Err(ProviderError::Protocol { provider, reason: error.to_string() }),
                    Err(_) => Err(ProviderError::Protocol { provider, reason: "the Docker command ran too long".to_owned() }),
                }
            }
            Source::Pushed => Err(ProviderError::Unsupported { provider, what: "sandboxes on a machine that only sends its readings".to_owned() }),
            Source::Ssh(target) => {
                // On Windows the script runs in WSL, which passes standard input through.
                let shell = if self.windows { format!("{} sh -s", probe::WSL) } else { "sh -s".to_owned() };
                let finished = hestia_ssh::run_with(target, &shell, Some(script.as_bytes()), OUTPUT_LIMIT, timeout).await;
                if let Ok(finished) = &finished
                    && let Some(seen) = keyprint::to_hex(&finished.ran.fingerprint)
                {
                    self.trust.saw(seen);
                }
                let finished = finished.map_err(|error| self.failed(&error))?;
                Ok(Done { output: finished.ran.output, errors: finished.errors, ok: finished.status == Some(0) })
            }
        }
    }

    /// Runs `script` and fails with what Docker printed when it does not exit cleanly.
    async fn docker(&self, script: String, timeout: Duration) -> Result<String> {
        let done = self.script(script, timeout).await?;
        if done.ok {
            return Ok(done.output);
        }
        let said = done.errors.trim();
        let reason = if said.is_empty() { "Docker failed and said nothing".to_owned() } else { said.lines().last().unwrap_or(said).to_owned() };
        Err(ProviderError::Protocol {
            provider: self.info.id.clone(),
            reason: format!("{reason}. Is Docker installed, and is the SSH user in the docker group?"),
        })
    }

    fn invalid(&self, reason: String) -> ProviderError {
        ProviderError::Protocol { provider: self.info.id.clone(), reason }
    }
}

#[async_trait]
impl Sandboxes for HostProvider {
    async fn room(&self) -> Result<Room> {
        let (now, then) = self.reading().await?;
        let cpu_used = map::cpu_percent(&now, then.as_deref()).unwrap_or(100.0);
        #[expect(clippy::cast_precision_loss, reason = "a machine has far fewer than 2^24 threads")]
        let cores = now.cpus as f32;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "free memory in MiB fits a u64 and is never negative")]
        let memory_free_mib = (now.memory.available / MIB).max(0.0) as u64;
        Ok(Room { cores, cpu_used, memory_free_mib })
    }

    async fn prepare(&self, image: &str, dockerfile: &str, files: &[(&str, &str)]) -> Result<()> {
        if !safe_image(image) {
            return Err(self.invalid(format!("{image:?} is not an image name Hestia will use")));
        }
        let mut script =
            format!("set -e\nif docker image inspect {image} >/dev/null 2>&1; then exit 0; fi\nd=$(mktemp -d)\ntrap 'rm -rf \"$d\"' EXIT\ncd \"$d\"\n");
        for (name, body) in std::iter::once(&("Dockerfile", dockerfile)).chain(files) {
            if !safe_file(name) || body.lines().any(|line| line == END_MARK) {
                return Err(self.invalid(format!("{name:?} cannot be sent to the machine")));
            }
            let _ = write!(script, "cat > {name} <<'{END_MARK}'\n{body}\n{END_MARK}\n");
        }
        let _ = writeln!(script, "docker build -q -t {image} . >/dev/null");
        self.docker(script, BUILD).await.map(drop)
    }

    async fn start(&self, spec: &SandboxSpec) -> Result<()> {
        if !safe_name(&spec.name) || !safe_image(&spec.image) {
            return Err(self.invalid(format!("{:?} or {:?} is not a name Hestia will use", spec.name, spec.image)));
        }
        for (key, value) in &spec.env {
            if !safe_key(key) || value.contains(['\n', '\r']) || value == END_MARK {
                return Err(self.invalid(format!("the environment value for {key} cannot be sent; send it encoded")));
            }
        }
        self.docker(start_script(spec), QUICK).await.map(drop)
    }

    async fn state(&self, name: &str) -> Result<SandboxState> {
        if !safe_name(name) {
            return Err(self.invalid(format!("{name:?} is not a sandbox")));
        }
        let done = self.script(format!("docker inspect -f '{{{{.State.Status}}}} {{{{.State.ExitCode}}}}' {name}\n"), QUICK).await?;
        Ok(if done.ok { read_state(&done.output) } else { SandboxState::Missing })
    }

    async fn logs(&self, name: &str, bytes: usize) -> Result<String> {
        if !safe_name(name) {
            return Err(self.invalid(format!("{name:?} is not a sandbox")));
        }
        let done = self.script(format!("docker logs {name} 2>&1 | tail -c {bytes}\n"), QUICK).await?;
        Ok(done.output)
    }

    async fn remove(&self, name: &str) -> Result<()> {
        if !safe_name(name) {
            return Err(self.invalid(format!("{name:?} is not a sandbox")));
        }
        self.script(format!("docker rm -f {name} >/dev/null 2>&1 || true\n"), QUICK).await.map(drop)
    }

    async fn attach(&self, name: &str, cols: u16, rows: u16) -> Result<(Box<dyn TermReader>, Box<dyn TermWriter>)> {
        self.open_session(name, cols, rows).await
    }
}

/// The script that starts `spec`'s container, its names and values already checked.
fn start_script(spec: &SandboxSpec) -> String {
    let env = spec.env.iter().fold(String::new(), |mut env, (key, value)| {
        let _ = writeln!(env, "{key}={value}");
        env
    });
    let shm = if spec.shm_mib > 0 { format!(" --shm-size {}m", spec.shm_mib) } else { String::new() };
    let run = |extra: &str| {
        format!(
            "docker run -d --name {name} --label hestia.sandbox=1 --network {NETWORK} {LIMITS} --cpus {cpus} --memory {memory}m{shm}{extra} \
             --env-file \"$f\" -e HESTIA_MAX_SECONDS={max} {image} >/dev/null",
            name = spec.name,
            cpus = spec.cpus,
            memory = spec.memory_mib,
            max = spec.max_seconds,
            image = spec.image,
        )
    };
    // Docker refuses the graphics cards on a machine that has none to hand over, and leaves the name taken: the
    // sandbox then starts without them.
    let start = if spec.gpu { format!("{} 2>/dev/null || {{ docker rm -f {} >/dev/null 2>&1; {}; }}", run(GPU), spec.name, run("")) } else { run("") };
    // Two starts at once may both find no network; the one that loses finds it on the second look.
    format!(
        "umask 077\nf=$(mktemp)\ntrap 'rm -f \"$f\"' EXIT\ncat > \"$f\" <<'{END_MARK}'\n{env}{END_MARK}\n\
         docker network inspect {NETWORK} >/dev/null 2>&1 \
         || docker network create -o com.docker.network.bridge.enable_icc=false {NETWORK} >/dev/null \
         || docker network inspect {NETWORK} >/dev/null || exit 1\n\
         {start}\n"
    )
}

/// Runs `script` with `sh -s` on this machine.
fn local(script: &str) -> std::io::Result<Done> {
    let mut child = Command::new("sh").arg("-s").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(script.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    let cut = |bytes: &[u8]| String::from_utf8_lossy(&bytes[..bytes.len().min(OUTPUT_LIMIT)]).into_owned();
    Ok(Done { output: cut(&output.stdout), errors: cut(&output.stderr), ok: output.status.success() })
}

/// Docker's `Status ExitCode`, as a state.
fn read_state(text: &str) -> SandboxState {
    let mut words = text.split_whitespace();
    match (words.next(), words.next().and_then(|code| code.parse().ok())) {
        (Some("running" | "created" | "restarting"), _) => SandboxState::Running,
        (Some(_), Some(code)) => SandboxState::Exited(code),
        _ => SandboxState::Missing,
    }
}

/// A sandbox name Hestia made: the prefix, then lowercase letters, digits and dashes.
pub(crate) fn safe_name(name: &str) -> bool {
    name.strip_prefix(SANDBOX_PREFIX).is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
}

/// An image reference: letters, digits and `._:/-` only, so it is safe unquoted in a script.
fn safe_image(image: &str) -> bool {
    !image.is_empty() && !image.starts_with('-') && image.chars().all(|c| c.is_ascii_alphanumeric() || "._:/-@".contains(c))
}

/// A file name beside the Dockerfile: letters, digits and `._-`, no folders.
fn safe_file(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// An environment variable name.
fn safe_key(key: &str) -> bool {
    key.chars().next().is_some_and(|c| c.is_ascii_uppercase() || c == '_') && key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_states_read_as_sandbox_states() {
        assert_eq!(read_state("running 0\n"), SandboxState::Running);
        assert_eq!(read_state("exited 3\n"), SandboxState::Exited(3));
        assert_eq!(read_state(""), SandboxState::Missing);
    }

    #[test]
    fn a_sandbox_starts_with_no_more_than_it_needs() {
        let spec = SandboxSpec {
            name: "hestia-agent-1".to_owned(),
            image: "hestia-agent:1".to_owned(),
            cpus: 2.0,
            memory_mib: 4096,
            env: vec![("GH_TOKEN".to_owned(), "kept-off-the-command-line".to_owned())],
            max_seconds: 60,
            shm_mib: 0,
            gpu: false,
        };
        let script = start_script(&spec);
        let run = script.lines().find(|line| line.starts_with("docker run")).unwrap_or_default();
        for wanted in ["--cap-drop ALL", "--security-opt no-new-privileges", "--pids-limit", "--network hestia-sandboxes", "--memory 4096m"] {
            assert!(run.contains(wanted), "{wanted} is missing from {run}");
        }
        assert!(!run.contains("kept-off-the-command-line"));
        assert!(!run.contains("--privileged") && !run.contains("--network host"));
        assert!(!run.contains("--gpus") && !run.contains("--shm-size"));

        // With graphics: more shared memory, the cards when the machine has them, and the same limits either way.
        let script = start_script(&SandboxSpec { shm_mib: 2048, gpu: true, ..spec });
        let run = script.lines().find(|line| line.starts_with("docker run")).unwrap_or_default();
        let (with, without) = run.split_once("||").unwrap_or_default();
        assert!(with.contains("--gpus all") && with.contains("--shm-size 2048m"), "{with}");
        assert!(without.contains("docker rm -f hestia-agent-1") && !without.contains("--gpus") && without.contains("--shm-size 2048m"), "{without}");
        for half in [with, without] {
            assert!(half.contains("--cap-drop ALL") && half.contains("--security-opt no-new-privileges") && !half.contains("--privileged"), "{half}");
            assert!(!half.contains("kept-off-the-command-line"));
        }
    }

    #[test]
    fn only_names_hestia_made_pass() {
        assert!(safe_name("hestia-agent-12-fix-tests"));
        assert!(!safe_name("hestia-agent-"));
        assert!(!safe_name("hestia-agent-x;rm -rf /"));
        assert!(!safe_name("postgres"));
        assert!(safe_image("hestia-agent:1"));
        assert!(!safe_image("x $(id)"));
        assert!(!safe_image("--privileged"));
        assert!(safe_key("CLAUDE_CODE_OAUTH_TOKEN"));
        assert!(!safe_key("bad key"));
        assert!(!safe_file("../etc"));
    }
}
