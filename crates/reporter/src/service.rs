//! Starting the reporter with the user's session, so it runs without a window: a scheduled task at logon on Windows
//! (it runs as the user, so it sees their WSL distributions and Docker Desktop), a systemd user unit on Linux. Both
//! use tools the system already has.

use std::path::Path;
use std::process::Command;

use crate::ReporterError;

/// The scheduled task's name on Windows.
#[cfg(windows)]
const TASK: &str = "Hestia Reporter";
/// The systemd unit's name elsewhere.
#[cfg(not(windows))]
const UNIT: &str = "hestia-reporter.service";

/// Runs `program` with `args`, failing with what it printed.
fn run(program: &str, args: &[&str]) -> Result<(), ReporterError> {
    let output = Command::new(program).args(args).output().map_err(|source| ReporterError::Tool { tool: program.to_owned(), reason: source.to_string() })?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(ReporterError::Tool { tool: program.to_owned(), reason: if said.is_empty() { output.status.to_string() } else { said } })
}

/// Registers `exe run` to start at logon, and starts it now.
///
/// # Errors
/// When the system tool refuses.
#[cfg(windows)]
pub fn install(exe: &Path) -> Result<(), ReporterError> {
    // conhost --headless keeps a console program from opening a window at every logon.
    let action = format!("conhost.exe --headless \"{}\" run", exe.display());
    run("schtasks", &["/Create", "/F", "/TN", TASK, "/SC", "ONLOGON", "/RL", "LIMITED", "/TR", &action])?;
    run("schtasks", &["/Run", "/TN", TASK])
}

/// Stops it and forgets the registration.
///
/// # Errors
/// When the system tool refuses.
#[cfg(windows)]
pub fn uninstall() -> Result<(), ReporterError> {
    let _ = run("schtasks", &["/End", "/TN", TASK]);
    run("schtasks", &["/Delete", "/F", "/TN", TASK])
}

/// The systemd user unit that runs `exe run`.
#[cfg(not(windows))]
fn unit(exe: &Path) -> String {
    format!(
        "[Unit]\nDescription=Hestia reporter: sends this machine's readings to the Hestia daemon\nAfter=network-online.target\n\n[Service]\nExecStart=\"{}\" run\nRestart=always\nRestartSec=10\n\n[Install]\nWantedBy=default.target\n",
        exe.display()
    )
}

/// Registers `exe run` as a systemd user unit, and starts it now.
///
/// # Errors
/// When the unit cannot be written or systemd refuses.
#[cfg(not(windows))]
pub fn install(exe: &Path) -> Result<(), ReporterError> {
    let folder = crate::settings::path()?.parent().and_then(Path::parent).map(|config| config.join("systemd").join("user")).ok_or(ReporterError::NoHome)?;
    let path = folder.join(UNIT);
    std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, unit(exe))).map_err(|source| ReporterError::Write { path, source })?;
    run("systemctl", &["--user", "daemon-reload"])?;
    run("systemctl", &["--user", "enable", "--now", UNIT])
}

/// Stops it and forgets the unit.
///
/// # Errors
/// When systemd refuses.
#[cfg(not(windows))]
pub fn uninstall() -> Result<(), ReporterError> {
    run("systemctl", &["--user", "disable", "--now", UNIT])
}
