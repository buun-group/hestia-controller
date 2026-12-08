//! Running the reporter as a service that starts when the machine does, with nobody logged in, and comes back if it
//! stops. On Windows a scheduled task at startup and at logon, as the installing user with no password kept (S4U), so
//! it still sees their WSL distributions and Docker Desktop. On Linux, as root a system unit; as a user, a user unit
//! with lingering turned on so it starts at boot. Both use tools the system already has.

use std::path::Path;
use std::process::Command;

use crate::ReporterError;

/// The scheduled task's name on Windows.
#[cfg(windows)]
const TASK: &str = "Hestia Reporter";
/// The systemd unit's name elsewhere.
#[cfg(not(windows))]
const UNIT: &str = "hestia-reporter.service";
/// Where root's system unit goes.
#[cfg(not(windows))]
const SYSTEM_UNITS: &str = "/etc/systemd/system";

/// Runs `program` with `args`, failing with what it printed.
fn run(program: &str, args: &[&str]) -> Result<(), ReporterError> {
    let output = hestia_provider_host::no_window(&mut Command::new(program))
        .args(args)
        .output()
        .map_err(|source| ReporterError::Tool { tool: program.to_owned(), reason: source.to_string() })?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(ReporterError::Tool { tool: program.to_owned(), reason: if said.is_empty() { output.status.to_string() } else { said } })
}

/// The PowerShell that registers `exe run` at startup and at logon, restarting it after a failure, and starts it.
#[cfg(windows)]
fn register(exe: &Path) -> String {
    let exe = exe.display().to_string().replace('\'', "''");
    format!(
        "$ErrorActionPreference = 'Stop'; \
         $action = New-ScheduledTaskAction -Execute '{exe}' -Argument 'run'; \
         $triggers = @((New-ScheduledTaskTrigger -AtStartup), (New-ScheduledTaskTrigger -AtLogOn -User \"$env:USERDOMAIN\\$env:USERNAME\")); \
         $principal = New-ScheduledTaskPrincipal -UserId \"$env:USERDOMAIN\\$env:USERNAME\" -LogonType S4U -RunLevel Limited; \
         $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable \
           -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew; \
         Register-ScheduledTask -TaskName '{TASK}' -Action $action -Trigger $triggers -Principal $principal -Settings $settings -Force | Out-Null; \
         Start-ScheduledTask -TaskName '{TASK}'"
    )
}

/// Registers `exe run` to start with the machine, and starts it now.
///
/// # Errors
/// When the system tool refuses, as it does outside an admin PowerShell.
#[cfg(windows)]
pub fn install(exe: &Path) -> Result<&'static str, ReporterError> {
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &register(exe)])?;
    Ok("the reporter now starts when Windows does, before anyone logs in")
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

/// True when running as root.
#[cfg(not(windows))]
fn root() -> bool {
    Command::new("id").arg("-u").output().is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "0")
}

/// The systemd unit that runs `exe run`: for root a system unit, which needs `HOME` to find the settings.
#[cfg(not(windows))]
fn unit(exe: &Path, system: bool) -> String {
    let (environment, wanted) = if system {
        (format!("Environment=HOME={}\n", std::env::var("HOME").unwrap_or_else(|_| "/root".to_owned())), "multi-user.target")
    } else {
        (String::new(), "default.target")
    };
    format!(
        "[Unit]\nDescription=Hestia reporter: sends this machine's readings to the Hestia daemon\nWants=network-online.target\nAfter=network-online.target\n\n[Service]\nExecStart=\"{}\" run\n{environment}Restart=always\nRestartSec=10\n\n[Install]\nWantedBy={wanted}\n",
        exe.display()
    )
}

/// Registers `exe run` as a systemd unit that starts at boot, and starts it now.
///
/// # Errors
/// When the unit cannot be written or systemd refuses.
#[cfg(not(windows))]
pub fn install(exe: &Path) -> Result<&'static str, ReporterError> {
    if root() {
        let path = Path::new(SYSTEM_UNITS).join(UNIT);
        std::fs::write(&path, unit(exe, true)).map_err(|source| ReporterError::Write { path, source })?;
        run("systemctl", &["daemon-reload"])?;
        run("systemctl", &["enable", "--now", UNIT])?;
        return Ok("the reporter now starts at boot as a system service");
    }
    let folder = crate::settings::path()?.parent().and_then(Path::parent).map(|config| config.join("systemd").join("user")).ok_or(ReporterError::NoHome)?;
    let path = folder.join(UNIT);
    std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, unit(exe, false))).map_err(|source| ReporterError::Write { path, source })?;
    run("systemctl", &["--user", "daemon-reload"])?;
    run("systemctl", &["--user", "enable", "--now", UNIT])?;
    // Lingering starts this user's services at boot, logged in or not.
    let user = std::env::var("USER").unwrap_or_default();
    if run("loginctl", &["enable-linger", &user]).is_ok() {
        Ok("the reporter now starts at boot, logged in or not")
    } else {
        Ok("the reporter starts when you log in; to start it at boot, run: sudo loginctl enable-linger $USER")
    }
}

/// Stops it and forgets the unit.
///
/// # Errors
/// When systemd refuses.
#[cfg(not(windows))]
pub fn uninstall() -> Result<(), ReporterError> {
    if root() {
        run("systemctl", &["disable", "--now", UNIT])?;
        let _ = std::fs::remove_file(Path::new(SYSTEM_UNITS).join(UNIT));
        return run("systemctl", &["daemon-reload"]);
    }
    run("systemctl", &["--user", "disable", "--now", UNIT])
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn a_system_unit_starts_at_boot_and_knows_its_home() {
        let unit = unit(Path::new("/usr/local/bin/hestia-reporter"), true);
        assert!(unit.contains("WantedBy=multi-user.target"));
        assert!(unit.contains("Environment=HOME="));
        assert!(unit.contains("Restart=always"));
    }

    #[test]
    fn a_user_unit_needs_no_home() {
        let unit = unit(Path::new("/home/me/.local/bin/hestia-reporter"), false);
        assert!(unit.contains("WantedBy=default.target"));
        assert!(!unit.contains("Environment=HOME="));
    }
}
