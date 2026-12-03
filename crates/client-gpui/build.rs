//! Builds Hestia's icon into `hestia.exe` on Windows (`packaging/hestia.rc`), so Explorer, the desktop and Start
//! shortcuts, the taskbar and the window show it. Without it Windows draws a blank program. Elsewhere it does nothing:
//! macOS and Linux take the icon from the installer.

// Build scripts talk to Cargo by printing to standard output.
#![allow(clippy::print_stdout)]

use std::path::Path;
use std::process::ExitCode;

/// The resource script, from this crate's folder.
const RESOURCE: &str = "../../packaging/hestia.rc";
/// Where the script finds `hestia.ico`.
const INCLUDE: &str = "../../packaging";
/// The icon, rebuilt into the program when it changes.
const ICON: &str = "../../packaging/hestia.ico";

fn main() -> ExitCode {
    println!("cargo:rerun-if-changed={RESOURCE}");
    println!("cargo:rerun-if-changed={ICON}");
    // A Windows build that cannot compile the icon fails, rather than shipping a program with no icon.
    match embed_resource::compile(Path::new(RESOURCE), embed_resource::ParamsIncludeDirs([INCLUDE])).manifest_required() {
        Ok(()) => ExitCode::SUCCESS,
        Err(failed) => {
            eprintln!("hestia: cannot build the icon into hestia.exe: {failed}. Install the Windows SDK's rc.exe (with Visual Studio's C++ tools).");
            ExitCode::FAILURE
        }
    }
}
