//! This machine's installer for a release: fetched from the release on GitHub, checked against the release's
//! `SHA256SUMS`, and only then saved. Whoever is to open the file fetches it here itself, so no program opens a path
//! another one named. Which file: the setup `.exe` on Windows, the `.dmg` on macOS, and on Linux the `.deb` or `.rpm`
//! when Hestia was installed from one (it runs from `/usr/bin`), else the `AppImage`.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ring::digest;
use serde::Deserialize;
use thiserror::Error;

use crate::{Client, NetError, Pin, Trust};

/// GitHub's API.
const API: &str = "https://api.github.com";
/// Where release files download from.
const SITE: &str = "https://github.com";
/// The checksums every release carries.
const SUMS: &str = "SHA256SUMS";
/// The largest installer read.
const MAX_INSTALLER: u64 = 256 * 1024 * 1024;
/// The largest checksum file read.
const MAX_SUMS: u64 = 64 * 1024;
/// How long one download may take.
const TIMEOUT: Duration = Duration::from_mins(10);
/// The longest version text, as `x.y.z` or `x.y.z-beta.n`.
const VERSION_MAX: usize = 32;
/// The rank of a stable release against betas of the same version.
const STABLE_RANK: u8 = 1;

/// Why there is no installer to open.
#[derive(Debug, Error)]
pub enum InstallerError {
    /// The version is not one a release has.
    #[error("{0} is not a release version, such as 0.3.0.")]
    BadVersion(String),
    /// The release lacks the file.
    #[error("v{version} has no {what}. Download it from the release page.")]
    Missing {
        /// The release.
        version: String,
        /// The file, or what it is for.
        what: String,
    },
    /// A file is not where this project's release files are, or not what its checksum says.
    #[error("{0}")]
    Untrusted(String),
    /// GitHub could not be read.
    #[error("cannot download the update: {0}.")]
    Net(#[from] NetError),
    /// The file could not be kept.
    #[error("cannot save {path}: {source}.")]
    Save {
        /// Where it was to go.
        path: PathBuf,
        /// Why not.
        source: std::io::Error,
    },
}

/// An installer that matched its checksum when it was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    /// Where it was saved.
    pub path: PathBuf,
    /// True when the system opens it; an `AppImage` is only put in place.
    pub opens: bool,
    sum: String,
}

impl Installer {
    /// Whether the file on disk is still the one that was checked. Ask just before running it.
    #[must_use]
    pub fn intact(&self) -> bool {
        std::fs::read(&self.path).is_ok_and(|bytes| sha256(&bytes) == self.sum)
    }
}

/// How Hestia was installed on Linux, which decides the file that replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Linux {
    Deb,
    Rpm,
    AppImage,
}

/// One release as GitHub describes it.
#[derive(Deserialize)]
struct Answer {
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// One file of a release.
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Downloads `repository`'s installer for release `version` and this machine into `folder`, once it matches the
/// release's checksum. `repository` is its `https://github.com/owner/name` address.
///
/// # Errors
/// See [`InstallerError`]. Nothing is saved then.
pub fn fetch(repository: &str, version: &str, folder: &Path) -> Result<Installer, InstallerError> {
    let version = version.trim().trim_start_matches('v');
    if version.is_empty() || version.len() > VERSION_MAX || !version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err(InstallerError::BadVersion(version.chars().take(VERSION_MAX).collect()));
    }
    let project = repository.strip_prefix(SITE).ok_or_else(|| InstallerError::Untrusted(format!("{repository} is not on GitHub.")))?;
    let github = Client::new(API, Trust::new(Pin::Public))?.header("Accept", "application/vnd.github+json").header("User-Agent", "hestia-controller");
    let answer: Answer = serde_json::from_value(github.get(&format!("/repos{project}/releases/tags/v{version}"))?)
        .map_err(|error| InstallerError::Net(NetError::Unreadable(error.to_string())))?;
    if answer.draft || !answer.html_url.starts_with(repository) {
        return Err(InstallerError::Untrusted(format!("v{version} is not a published Hestia release.")));
    }
    let missing = |what: &str| InstallerError::Missing { version: version.to_owned(), what: what.to_owned() };
    let names: Vec<&str> = answer.assets.iter().map(|asset| asset.name.as_str()).collect();
    let wanted = pick(&names, std::env::consts::OS, std::env::consts::ARCH, linux_install()).ok_or_else(|| missing("installer for this system"))?;
    let site = Client::new(SITE, Trust::new(Pin::Public))?.header("User-Agent", "hestia-controller");
    let get = |name: &str, max: u64| -> Result<Vec<u8>, InstallerError> {
        let link = answer.assets.iter().find(|asset| asset.name == name).map(|asset| asset.browser_download_url.as_str()).ok_or_else(|| missing(name))?;
        let route = route(link, project).ok_or_else(|| InstallerError::Untrusted(format!("{name} does not come from Hestia's releases.")))?;
        Ok(site.download(route, max, TIMEOUT)?)
    };
    let sums = String::from_utf8_lossy(&get(SUMS, MAX_SUMS)?).into_owned();
    let expected = expected_sum(&sums, wanted).ok_or_else(|| InstallerError::Untrusted(format!("{SUMS} does not list {wanted}.")))?;
    keep(folder, wanted, &get(wanted, MAX_INSTALLER)?, expected)
}

/// True when `candidate` is a later version than `current`. A stable release is later than a beta of the same
/// version (`0.3.0` after `0.3.0-beta.2`), so someone on a beta is told once it ships.
#[must_use]
pub fn newer(candidate: &str, current: &str) -> bool {
    matches!((rank(candidate), rank(current)), (Some(later), Some(now)) if later > now)
}

/// A version's place in release order: `major.minor.patch`, then a stable release after its betas, then the beta
/// number (`0.3.0-beta.1` < `0.3.0-beta.2` < `0.3.0`). None when it is not a version.
#[must_use]
pub fn rank(version: &str) -> Option<(u64, u64, u64, u8, u64)> {
    let version = version.trim_start_matches('v');
    let (core, suffix) = version.split_once('-').map_or((version, None), |(core, suffix)| (core, Some(suffix)));
    let core = core.split('+').next()?;
    let mut numbers = core.split('.').map(str::parse::<u64>);
    let (major, minor, patch) = (numbers.next()?.ok()?, numbers.next().unwrap_or(Ok(0)).ok()?, numbers.next().unwrap_or(Ok(0)).ok()?);
    let beta = suffix.map(|suffix| suffix.rsplit('.').next().and_then(|number| number.parse().ok()).unwrap_or(0));
    Some((major, minor, patch, if beta.is_some() { 0 } else { STABLE_RANK }, beta.unwrap_or(0)))
}

/// The path on GitHub of a release file's link, when it is one of `project`'s (`/owner/name`) release files.
fn route<'a>(link: &'a str, project: &str) -> Option<&'a str> {
    link.strip_prefix(SITE).filter(|route| route.starts_with(&format!("{project}/releases/download/")) && !route.contains(".."))
}

/// The installer for this system among a release's files.
fn pick<'a>(names: &[&'a str], os: &str, arch: &str, linux: Linux) -> Option<&'a str> {
    let arm = arch == "aarch64";
    let ends: Vec<String> = match os {
        "windows" => vec![if arm { "_arm64-setup.exe" } else { "_x64-setup.exe" }.to_owned()],
        "macos" => vec![if arm { "_aarch64.dmg" } else { "_x86_64.dmg" }.to_owned()],
        "linux" => {
            let image = if arm { "_aarch64.AppImage" } else { "_x86_64.AppImage" }.to_owned();
            let package = match linux {
                Linux::Deb => Some(if arm { "_arm64.deb" } else { "_amd64.deb" }),
                Linux::Rpm => Some(if arm { ".aarch64.rpm" } else { ".x86_64.rpm" }),
                Linux::AppImage => None,
            };
            // A beta has no .rpm: the AppImage stands in.
            package.map(str::to_owned).into_iter().chain([image]).collect()
        }
        _ => Vec::new(),
    };
    // A name is a file in our folder, never a path.
    let plain = |name: &&str| !name.contains(['/', '\\', ':']);
    ends.iter().find_map(|end| names.iter().copied().filter(plain).find(|name| name.ends_with(end.as_str())))
}

/// How this Hestia was installed on Linux: from a package when it runs from `/usr`, else as an `AppImage`.
fn linux_install() -> Linux {
    let packaged = std::env::current_exe().is_ok_and(|exe| exe.starts_with("/usr")) && std::env::var_os("APPIMAGE").is_none();
    match (packaged, Path::new("/usr/bin/dpkg").exists(), Path::new("/usr/bin/rpm").exists()) {
        (true, true, _) => Linux::Deb,
        (true, false, true) => Linux::Rpm,
        _ => Linux::AppImage,
    }
}

/// The checksum `SHA256SUMS` lists for `name`, in `sha256sum`'s format.
fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| sum.to_ascii_lowercase())
    })
}

fn sha256(bytes: &[u8]) -> String {
    digest::digest(&digest::SHA256, bytes).as_ref().iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Saves `bytes` as `name` in `folder` when they match `expected`; an `AppImage` is made runnable.
fn keep(folder: &Path, name: &str, bytes: &[u8], expected: String) -> Result<Installer, InstallerError> {
    if sha256(bytes) != expected {
        return Err(InstallerError::Untrusted(format!(
            "{name} does not match its checksum, so it was not saved. Try again, or download it from the release page."
        )));
    }
    let path = folder.join(name);
    let failed = |source: std::io::Error| InstallerError::Save { path: path.clone(), source };
    std::fs::create_dir_all(folder).map_err(failed)?;
    std::fs::write(&path, bytes).map_err(failed)?;
    #[cfg(unix)]
    if name.ends_with(".AppImage") {
        use std::os::unix::fs::PermissionsExt;
        /// Runnable by its owner only.
        const RUNNABLE: u32 = 0o700;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(RUNNABLE)).map_err(failed)?;
    }
    Ok(Installer { opens: !name.ends_with(".AppImage"), path, sum: expected })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: [&str; 9] = [
        "hestia_0.3.0_amd64.deb",
        "hestia_0.3.0_arm64.deb",
        "hestia-0.3.0-1.x86_64.rpm",
        "hestia_0.3.0_x86_64.AppImage",
        "hestia_0.3.0_aarch64.AppImage",
        "Hestia_0.3.0_aarch64.dmg",
        "Hestia_0.3.0_x86_64.dmg",
        "hestia_0.3.0_x64-setup.exe",
        "hestia_0.3.0_arm64-setup.exe",
    ];

    #[test]
    fn each_system_gets_its_own_installer() {
        assert_eq!(pick(&FILES, "windows", "x86_64", Linux::AppImage), Some("hestia_0.3.0_x64-setup.exe"));
        assert_eq!(pick(&FILES, "windows", "aarch64", Linux::AppImage), Some("hestia_0.3.0_arm64-setup.exe"));
        assert_eq!(pick(&FILES, "macos", "aarch64", Linux::AppImage), Some("Hestia_0.3.0_aarch64.dmg"));
        assert_eq!(pick(&FILES, "linux", "x86_64", Linux::Deb), Some("hestia_0.3.0_amd64.deb"));
        assert_eq!(pick(&FILES, "linux", "x86_64", Linux::Rpm), Some("hestia-0.3.0-1.x86_64.rpm"));
        assert_eq!(pick(&FILES, "linux", "aarch64", Linux::AppImage), Some("hestia_0.3.0_aarch64.AppImage"));
        // A beta has no .rpm, so an RPM install falls back to the AppImage; an unknown system gets nothing.
        assert_eq!(pick(&FILES[3..], "linux", "x86_64", Linux::Rpm), Some("hestia_0.3.0_x86_64.AppImage"));
        assert_eq!(pick(&FILES, "freebsd", "x86_64", Linux::AppImage), None);
        assert_eq!(pick(&["../../x_x64-setup.exe", r"\\server\share\x_x64-setup.exe"], "windows", "x86_64", Linux::AppImage), None, "never a path");
    }

    #[test]
    fn the_checksum_is_read_for_the_right_file() {
        let sums = "AB12  hestia_0.3.0_amd64.deb\ncd34 *hestia_0.3.0_x64-setup.exe\n";
        assert_eq!(expected_sum(sums, "hestia_0.3.0_amd64.deb").as_deref(), Some("ab12"));
        assert_eq!(expected_sum(sums, "hestia_0.3.0_x64-setup.exe").as_deref(), Some("cd34"));
        assert_eq!(expected_sum(sums, "hestia_0.3.0_arm64.deb"), None);
    }

    #[test]
    fn a_file_comes_only_from_the_projects_releases() {
        let project = "/me/app";
        assert_eq!(route("https://github.com/me/app/releases/download/v1/x.deb", project), Some("/me/app/releases/download/v1/x.deb"));
        for other in [
            "https://github.com/you/app/releases/download/v1/x.deb",
            "https://github.com.example.com/me/app/releases/download/v1/x.deb",
            "http://github.com/me/app/releases/download/v1/x.deb",
            "https://github.com/me/app/releases/download/../../../you/app/x.deb",
            r"\\server\share\x.exe",
        ] {
            assert_eq!(route(other, project), None, "{other}");
        }
    }

    #[test]
    fn a_version_that_is_not_one_is_refused_before_any_call() {
        for version in ["", "../../x", "1.0/../..", "a version far too long to be a release's own"] {
            assert!(matches!(fetch("https://github.com/me/app", version, Path::new("unused")), Err(InstallerError::BadVersion(_))), "{version}");
        }
    }

    #[test]
    fn a_file_is_kept_only_when_it_matches_and_a_changed_one_is_noticed() -> Result<(), Box<dyn std::error::Error>> {
        let folder = std::env::temp_dir().join(format!("hestia-installer-{}", std::process::id()));
        let refused = keep(&folder, "x.deb", b"another file", sha256(b"the release's file"));
        assert!(matches!(refused, Err(InstallerError::Untrusted(_))) && !folder.join("x.deb").exists());
        let kept = keep(&folder, "x.deb", b"the release's file", sha256(b"the release's file"))?;
        assert!(kept.intact() && kept.opens);
        std::fs::write(&kept.path, b"swapped after the check")?;
        assert!(!kept.intact());
        std::fs::remove_dir_all(&folder)?;
        assert!(!kept.intact());
        Ok(())
    }

    #[test]
    fn only_a_later_version_counts() {
        assert!(newer("0.2.0", "0.1.0"));
        assert!(newer("v1.0", "0.9.9"));
        assert!(newer("0.1.10", "0.1.9"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
        assert!(!newer("nightly", "0.1.0"));
        assert!(newer("0.3.0", "0.3.0-beta.2"));
        assert!(newer("0.3.0-beta.3", "0.3.0-beta.2"));
        assert!(newer("0.3.0-beta.10", "0.3.0-beta.9"));
        assert!(!newer("0.3.0-beta.1", "0.3.0"));
        assert!(!newer("0.2.9", "0.3.0-beta.1"));
    }
}
