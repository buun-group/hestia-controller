//! Reading the machine this code runs on, for the daemon's own machine and for `hestia-reporter`.

use std::process::Command;

use crate::probe;

/// Windows: the child gets a console of its own that is never shown (`CREATE_NO_WINDOW`). Without it, a console
/// program started by a process with no console, such as the daemon or the reporter's task, opens a window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Keeps `command` from opening a console window on Windows; on other systems it changes nothing. Every console
/// program the daemon and the reporter run goes through this.
pub fn no_window(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Reads the machine this runs on: the Windows script on Windows, the POSIX one elsewhere. Answers what it printed,
/// cut at the output limit. Blocks; `hestia-reporter` sends this to the daemon.
///
/// # Errors
/// When the shell cannot be started.
pub fn read_here() -> std::io::Result<String> {
    let output = if cfg!(windows) { local_windows()? } else { Command::new("sh").arg("-c").arg(probe::SCRIPT).output()? };
    Ok(String::from_utf8_lossy(&output.stdout[..output.stdout.len().min(probe::OUTPUT_LIMIT)]).into_owned())
}

/// Runs the Windows script here, feeding it on standard input as OpenSSH would.
fn local_windows() -> std::io::Result<std::process::Output> {
    use std::io::Write;
    use std::process::Stdio;
    let mut words = probe::WINDOWS_COMMAND.split_whitespace();
    let program = words.next().unwrap_or_default();
    let mut child = no_window(&mut Command::new(program)).args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(probe::WINDOWS_SCRIPT.as_bytes())?;
    }
    child.wait_with_output()
}
