//! An installed window starts its own daemon. When no controllerd answers on this machine, the window runs the
//! `controllerd` installed beside it with `--install-service`, so it runs now and at every login; if the platform has
//! no service tool it starts the daemon directly. Never in a debug build, never when `HESTIA_URL` points elsewhere,
//! and never with `HESTIA_NO_AUTOSTART` set, so `pnpm dev` keeps running its own. On Windows the Run key starts
//! `hestia --start-daemon`, which starts controllerd with no console and exits, since controllerd is a console program.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The daemon's file name beside the window's.
const DAEMON: &str = if cfg!(target_os = "windows") { "controllerd.exe" } else { "controllerd" };
/// The flag the Windows Run key passes: start the daemon beside this program and exit. Matches `service.rs`.
pub const START_FLAG: &str = "--start-daemon";
/// Windows: no console window, apart from the caller (`DETACHED_PROCESS | CREATE_NO_WINDOW`).
#[cfg(windows)]
const NO_CONSOLE: u32 = 0x0000_0008 | 0x0800_0000;
/// Set to anything to keep the window from starting a daemon.
const OPT_OUT: &str = "HESTIA_NO_AUTOSTART";
/// The folder under the platform's data folder, as controllerd's `paths.rs` names it.
const APP_FOLDER: &str = "hestia";
/// Where an installed daemon keeps its token, under the data folder.
const TOKEN_FILE: &str = "data/api-token";
/// Where downloaded installers go, under the data folder.
const UPDATES_FOLDER: &str = "updates";
/// How the Windows setup program's file name ends.
const SETUP_SUFFIX: &str = "-setup.exe";
/// The setup program's flags for an update: a progress bar only, then open the new version.
const QUIET_INSTALL: [&str; 2] = ["/P", "/R"];

/// The token file an installed daemon writes: `api-token` in its data folder.
#[must_use]
pub fn installed_token_file() -> Option<PathBuf> {
    data_folder().map(|folder| folder.join(TOKEN_FILE))
}

/// Where this window keeps an installer it downloaded and checked.
pub fn updates_folder() -> Option<PathBuf> {
    data_folder().map(|folder| folder.join(UPDATES_FOLDER))
}

/// Hestia's folder in the platform's data folder.
fn data_folder() -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    };
    base.map(|base| base.join(APP_FOLDER))
}

/// The daemon installed beside this window, when this window may start it.
fn daemon() -> Option<PathBuf> {
    if cfg!(debug_assertions) || std::env::var_os("HESTIA_URL").is_some() || std::env::var_os(OPT_OUT).is_some() {
        return None;
    }
    beside()
}

/// The `controllerd` installed beside this program.
fn beside() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let daemon = exe.parent()?.join(DAEMON);
    daemon.is_file().then_some(daemon)
}

/// Starts the daemon beside this program, detached: `hestia --start-daemon`.
pub fn start_detached() -> bool {
    beside().is_some_and(|daemon| detached(&daemon))
}

/// Runs a downloaded Windows setup program the way an app updates itself: `/P` shows only a progress bar, with nothing
/// to click, and `/R` opens the new version when it is done. The setup closes this window and the daemon before it
/// copies, and it installs for this user only, so Windows asks for no admin rights. Answers false when `path` is not a
/// Windows setup program or it would not start, so the caller can open it the ordinary way.
pub fn install_quietly(path: &Path) -> bool {
    if !cfg!(windows) || !path.to_string_lossy().ends_with(SETUP_SUFFIX) {
        return false;
    }
    quiet(Command::new(path).args(QUIET_INSTALL)).spawn().is_ok()
}

/// Keeps a child from opening a console window on Windows.
pub(crate) fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(NO_CONSOLE);
    }
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

/// Starts the daemon as a login service, or directly when that fails. Blocks briefly; call it off the window's
/// thread. Answers whether a daemon was started.
pub fn start_daemon() -> bool {
    let Some(daemon) = daemon() else { return false };
    let installed = quiet(Command::new(&daemon).arg("--install-service")).status();
    if installed.is_ok_and(|status| status.success()) {
        return true;
    }
    detached(&daemon)
}

/// Starts `daemon` in its own process group (on Windows with no console), so it outlives the window.
fn detached(daemon: &std::path::Path) -> bool {
    let mut command = Command::new(daemon);
    quiet(&mut command);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installed_token_sits_in_the_daemon_data_folder() {
        // Every test machine has a home folder (or LOCALAPPDATA), so there is always an answer.
        let path = installed_token_file();
        assert!(path.is_some_and(|path| path.ends_with("hestia/data/api-token")));
    }

    #[test]
    fn a_debug_build_never_starts_a_daemon() {
        // Tests are debug builds, as `pnpm dev` is: the window must leave the dev daemon to pnpm.
        assert!(daemon().is_none());
        assert!(!start_daemon());
    }

    #[test]
    fn only_a_windows_setup_program_installs_quietly() {
        // A disk image or an AppImage is opened the ordinary way, never run with setup flags.
        assert!(!install_quietly(Path::new("Hestia_0.3.0_aarch64.dmg")));
        assert!(!install_quietly(Path::new("hestia_0.3.0_x86_64.AppImage")));
    }
}
