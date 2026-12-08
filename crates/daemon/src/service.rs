//! `controllerd --install-service`: runs the daemon now and from then on, as the user, with the default config: at
//! boot where the system allows it, else at login. On Windows a scheduled task at startup (S4U, after one admin
//! prompt), with a Run key at login if admin is refused; on Linux a systemd user unit with lingering turned on; on
//! macOS a launch agent, at login. `--uninstall-service` undoes it.
//! The window calls the first when it finds no daemon on this machine; the platform's own tools do the rest.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::DaemonError;
use crate::paths;

/// The service's name: the systemd unit, the launch agent label's end, the Run value.
const NAME: &str = "controllerd";
/// The LaunchAgent's label.
#[cfg(target_os = "macos")]
const LABEL: &str = "com.buungroup.hestia.controllerd";
/// The unit a `.deb` or `.rpm` installs for every user.
#[cfg(target_os = "linux")]
const PACKAGED_UNIT: &str = "/usr/lib/systemd/user/controllerd.service";
/// The Run key Windows starts programs from at login.
#[cfg(target_os = "windows")]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
/// The Run value's name.
#[cfg(target_os = "windows")]
const RUN_VALUE: &str = "HestiaControllerd";
/// The scheduled task that starts the daemon with Windows.
#[cfg(any(target_os = "windows", test))]
const TASK: &str = "Hestia controllerd";
/// The window installed beside controllerd, which can start it with no console.
#[cfg(target_os = "windows")]
const WINDOW: &str = "hestia.exe";
/// The window's flag for that, as `launch.rs` in the client names it.
#[cfg(target_os = "windows")]
const START_FLAG: &str = "--start-daemon";

/// Registers and starts the service.
///
/// # Errors
/// When the platform's service tool is missing or refuses, or a file cannot be written.
pub fn install() -> Result<(), DaemonError> {
    let exe = stable_exe()?;
    register(&exe)?;
    tracing::info!(exe = %exe.display(), "controllerd runs at login");
    Ok(())
}

/// Stops the service and removes it.
///
/// # Errors
/// When the platform's service tool refuses, or a file cannot be removed.
pub fn uninstall() -> Result<(), DaemonError> {
    unregister()?;
    tracing::info!("controllerd no longer runs at login");
    Ok(())
}

/// This binary's path, or a copy in the data folder when it runs from an `AppImage`, whose mount goes away.
fn stable_exe() -> Result<PathBuf, DaemonError> {
    let exe = std::env::current_exe().map_err(|source| DaemonError::Storage { path: PathBuf::from(NAME), source })?;
    if std::env::var_os("APPIMAGE").is_none() {
        return Ok(exe);
    }
    let folder = paths::data_dir().ok_or_else(|| DaemonError::Invalid("there is no home folder to copy controllerd into.".to_owned()))?.join("bin");
    let copy = folder.join(NAME);
    let failed = |source| DaemonError::Storage { path: copy.clone(), source };
    std::fs::create_dir_all(&folder).map_err(failed)?;
    std::fs::copy(&exe, &copy).map_err(failed)?;
    Ok(copy)
}

/// Runs a platform tool; an error names the command and what it said.
fn run(program: &str, args: &[&str]) -> Result<(), DaemonError> {
    let output = hestia_provider_host::no_window(&mut Command::new(program))
        .args(args)
        .output()
        .map_err(|error| DaemonError::Invalid(format!("cannot run {program}: {error}.")))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(DaemonError::Invalid(format!("{program} {} failed: {}", args.join(" "), said.trim())))
}

fn write(path: &Path, text: &str) -> Result<(), DaemonError> {
    let failed = |source| DaemonError::Storage { path: path.to_owned(), source };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    std::fs::write(path, text).map_err(failed)
}

fn remove(path: &Path) -> Result<(), DaemonError> {
    match std::fs::remove_file(path) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(DaemonError::Storage { path: path.to_owned(), source }),
        _ => Ok(()),
    }
}

/// The systemd user unit for `exe`.
#[cfg(any(target_os = "linux", test))]
fn unit(exe: &Path) -> String {
    format!(
        "[Unit]\nDescription=Hestia controllerd, the home lab controller daemon\nDocumentation=https://github.com/buun-group/hestia-controller\nAfter=network-online.target\n\n[Service]\nExecStart=\"{}\"\nRestart=always\nRestartSec=5\nUMask=0077\n\n[Install]\nWantedBy=default.target\n",
        exe.display()
    )
}

#[cfg(target_os = "linux")]
fn user_unit() -> Result<PathBuf, DaemonError> {
    paths::config_dir()
        .and_then(|dir| dir.parent().map(Path::to_path_buf))
        .map(|config| config.join("systemd/user").join(format!("{NAME}.service")))
        .ok_or_else(|| DaemonError::Invalid("there is no home folder for the systemd unit.".to_owned()))
}

#[cfg(target_os = "linux")]
fn register(exe: &Path) -> Result<(), DaemonError> {
    let packaged = Path::new(PACKAGED_UNIT).exists() && exe.starts_with("/usr");
    if !packaged {
        write(&user_unit()?, &unit(exe))?;
    }
    run("systemctl", &["--user", "daemon-reload"])?;
    run("systemctl", &["--user", "enable", "--now", &format!("{NAME}.service")])?;
    // Lingering starts this user's services at boot, logged in or not. Most systems let a user turn it on for
    // themselves; where one does not, the daemon still starts at login.
    let user = std::env::var("USER").unwrap_or_default();
    if run("loginctl", &["enable-linger", &user]).is_err() {
        tracing::warn!("controllerd starts at login only: run sudo loginctl enable-linger $USER to start it at boot");
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn unregister() -> Result<(), DaemonError> {
    let disabled = run("systemctl", &["--user", "disable", "--now", &format!("{NAME}.service")]);
    remove(&user_unit()?)?;
    let _ = run("systemctl", &["--user", "daemon-reload"]);
    disabled
}

/// The launch agent for `exe`, logging to `log`.
#[cfg(any(target_os = "macos", test))]
fn launch_agent(label: &str, exe: &Path, log: &Path) -> String {
    let escape = |text: String| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{label}</string>\n  <key>ProgramArguments</key><array><string>{}</string></array>\n  <key>RunAtLoad</key><true/>\n  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>\n  <key>StandardErrorPath</key><string>{}</string>\n</dict>\n</plist>\n",
        escape(exe.display().to_string()),
        escape(log.display().to_string())
    )
}

#[cfg(target_os = "macos")]
fn agent_path() -> Result<PathBuf, DaemonError> {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/LaunchAgents").join(format!("{LABEL}.plist")))
        .ok_or_else(|| DaemonError::Invalid("there is no home folder for the LaunchAgent.".to_owned()))
}

#[cfg(target_os = "macos")]
fn gui_domain() -> Result<String, DaemonError> {
    let output = Command::new("id").arg("-u").output().map_err(|error| DaemonError::Invalid(format!("cannot run id: {error}.")))?;
    Ok(format!("gui/{}", String::from_utf8_lossy(&output.stdout).trim()))
}

#[cfg(target_os = "macos")]
fn register(exe: &Path) -> Result<(), DaemonError> {
    let log = paths::data_dir().ok_or_else(|| DaemonError::Invalid("there is no home folder for the log.".to_owned()))?.join("controllerd.log");
    let agent = agent_path()?;
    write(&agent, &launch_agent(LABEL, exe, &log))?;
    let domain = gui_domain()?;
    let agent_text = agent.display().to_string();
    let _ = run("launchctl", &["bootout", &domain, &agent_text]);
    run("launchctl", &["bootstrap", &domain, &agent_text])
}

#[cfg(target_os = "macos")]
fn unregister() -> Result<(), DaemonError> {
    let agent = agent_path()?;
    let _ = run("launchctl", &["bootout", &gui_domain()?, &agent.display().to_string()]);
    remove(&agent)
}

/// The PowerShell that registers `exe` to start with Windows and at logon, as this user with no password kept (S4U,
/// which never shows a window), restarting it after a failure, and starts it.
#[cfg(any(target_os = "windows", test))]
fn boot_task(exe: &Path) -> String {
    let exe = exe.display().to_string().replace('\'', "''");
    format!(
        "$ErrorActionPreference = 'Stop'; \
         $user = \"$env:USERDOMAIN\\$env:USERNAME\"; \
         $action = New-ScheduledTaskAction -Execute '{exe}'; \
         $triggers = @((New-ScheduledTaskTrigger -AtStartup), (New-ScheduledTaskTrigger -AtLogOn -User $user)); \
         $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType S4U -RunLevel Limited; \
         $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable \
           -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew; \
         Register-ScheduledTask -TaskName '{TASK}' -Action $action -Trigger $triggers -Principal $principal -Settings $settings -Force | Out-Null"
    )
}

/// Asks for admin once (the UAC prompt) and runs `--install-service` again with it, to register the boot task.
#[cfg(target_os = "windows")]
fn elevate(exe: &Path) -> bool {
    let exe = exe.display().to_string().replace('\'', "''");
    let ask = format!("Start-Process -FilePath '{exe}' -ArgumentList '--install-service' -Verb RunAs -Wait -WindowStyle Hidden");
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &ask]).is_ok() && run("schtasks", &["/Query", "/TN", TASK]).is_ok()
}

#[cfg(target_os = "windows")]
fn register(exe: &Path) -> Result<(), DaemonError> {
    use std::os::windows::process::CommandExt;
    /// Starts the daemon with no console window, apart from the caller.
    const DETACHED: u32 = 0x0000_0008 | 0x0800_0000;
    let admin = run("net", &["session"]).is_ok();
    let task = run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &boot_task(exe)]).is_ok() || (!admin && elevate(exe));
    if task {
        // The boot task replaces the login entry, so the daemon never starts twice.
        let _ = run("reg", &["delete", RUN_KEY, "/v", RUN_VALUE, "/f"]);
        return run("schtasks", &["/Run", "/TN", TASK]);
    }
    tracing::warn!("controllerd starts at login only: Windows did not allow the boot task without admin");
    // The window beside controllerd starts it with no console (`hestia --start-daemon`); controllerd alone opens one.
    let window = exe.with_file_name(WINDOW);
    let quoted = if window.is_file() { format!("\"{}\" {START_FLAG}", window.display()) } else { format!("\"{}\"", exe.display()) };
    run("reg", &["add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d", &quoted, "/f"])?;
    Command::new(exe).creation_flags(DETACHED).spawn().map(drop).map_err(|source| DaemonError::Storage { path: exe.to_owned(), source })
}

#[cfg(target_os = "windows")]
fn unregister() -> Result<(), DaemonError> {
    let _ = run("schtasks", &["/End", "/TN", TASK]);
    let task = run("schtasks", &["/Delete", "/F", "/TN", TASK]);
    let _ = run("taskkill", &["/IM", "controllerd.exe", "/F"]);
    let key = run("reg", &["delete", RUN_KEY, "/v", RUN_VALUE, "/f"]);
    // Installed one way or the other: only when neither was there is there nothing to undo.
    if task.is_ok() { Ok(()) } else { key }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn register(_exe: &Path) -> Result<(), DaemonError> {
    Err(DaemonError::Invalid("this system has no login service Hestia knows. Start controllerd yourself.".to_owned()))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn unregister() -> Result<(), DaemonError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_and_agent_name_the_binary() {
        let exe = Path::new("/opt/hestia & co/controllerd");
        assert!(unit(exe).contains("ExecStart=\"/opt/hestia & co/controllerd\""));
        let agent = launch_agent("com.example", exe, Path::new("/tmp/log"));
        assert!(agent.contains("<string>/opt/hestia &amp; co/controllerd</string>"));
        assert!(agent.contains("<key>RunAtLoad</key><true/>"));
    }

    #[test]
    fn the_boot_task_starts_with_windows_as_this_user_and_quotes_the_path() {
        let task = boot_task(Path::new(r"C:\Users\o'neil\controllerd.exe"));
        assert!(task.contains("-AtStartup"));
        assert!(task.contains("-LogonType S4U"));
        assert!(task.contains("o''neil"));
        assert!(task.contains(TASK));
    }
}
