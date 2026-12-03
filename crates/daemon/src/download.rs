//! `POST /v1/updates/download`: fetches this machine's installer for a release and checks it against the release's
//! `SHA256SUMS` before saving it, so the window opens only the file the release workflow built. The file goes to
//! `updates/` in the data folder. Which file: the setup `.exe` on Windows, the `.dmg` on macOS, and on Linux the
//! `.deb` or `.rpm` when Hestia was installed from one (it runs from `/usr/bin`), else the `AppImage`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::Json;
use axum::http::StatusCode;
use hestia_net::{Client, NetError, Pin, Trust};
use hestia_proto::{UpdateDownload, UpdateDownloadRequest};
use ring::digest;

use crate::api::ApiError;
use crate::{paths, seal, updates};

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
/// The folder under the data folder.
const FOLDER: &str = "updates";
/// A file's version text in a release's file names, as `x.y.z` or `x.y.z-beta.n`, never longer.
const VERSION_MAX: usize = 32;

/// How Hestia was installed on Linux, which decides the file that replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Linux {
    Deb,
    Rpm,
    AppImage,
}

/// `POST /v1/updates/download`.
pub async fn route(Json(request): Json<UpdateDownloadRequest>) -> Result<Json<UpdateDownload>, ApiError> {
    let version = request.version.trim().trim_start_matches('v').to_owned();
    let valid = !version.is_empty() && version.len() <= VERSION_MAX && version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if !valid {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("{version} is not a release version, such as 0.3.0.")));
    }
    tokio::task::spawn_blocking(move || fetch(&version))
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("the download stopped: {error}.")))?
        .map(Json)
}

fn fetch(version: &str) -> Result<UpdateDownload, ApiError> {
    let gateway = |error: NetError| ApiError(StatusCode::BAD_GATEWAY, format!("cannot download the update: {error}."));
    let answer = updates::release(version).map_err(gateway)?;
    let names: Vec<&str> = answer.assets.iter().map(|asset| asset.name.as_str()).collect();
    let wanted = pick(&names, std::env::consts::OS, std::env::consts::ARCH, linux_install())
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("v{version} has no installer for this system. Download it from the release page.")))?;
    let url = |name: &str| answer.assets.iter().find(|asset| asset.name == name).map(|asset| asset.browser_download_url.clone());
    let site = Client::new(SITE, Trust::new(Pin::Public)).map_err(gateway)?.header("User-Agent", "hestia-controller");
    let get = |name: &str, max: u64| -> Result<Vec<u8>, ApiError> {
        let link = url(name).ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("v{version} has no {name}.")))?;
        let route = link
            .strip_prefix(SITE)
            .filter(|route| route.starts_with(&format!("{}/releases/download/", hestia_proto::REPOSITORY.trim_start_matches(SITE))))
            .ok_or_else(|| ApiError(StatusCode::BAD_GATEWAY, format!("{name} does not come from Hestia's releases.")))?;
        site.download(route, max, TIMEOUT).map_err(gateway)
    };
    let sums = String::from_utf8_lossy(&get(SUMS, MAX_SUMS)?).into_owned();
    let expected = expected_sum(&sums, wanted).ok_or_else(|| ApiError(StatusCode::BAD_GATEWAY, format!("{SUMS} does not list {wanted}.")))?;
    let bytes = get(wanted, MAX_INSTALLER)?;
    if seal::to_hex(digest::digest(&digest::SHA256, &bytes).as_ref()) != expected {
        return Err(ApiError(
            StatusCode::BAD_GATEWAY,
            format!("{wanted} does not match its checksum, so it was not saved. Try again, or download it from the release page."),
        ));
    }
    let path = save(wanted, &bytes)?;
    tracing::info!(path = %path.display(), "downloaded and checked an update");
    Ok(UpdateDownload { path: path.display().to_string(), opens: !wanted.ends_with(".AppImage") })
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
    ends.iter().find_map(|end| names.iter().copied().find(|name| name.ends_with(end.as_str())))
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

/// Saves the checked file in `updates/` in the data folder; an `AppImage` is made runnable.
fn save(name: &str, bytes: &[u8]) -> Result<PathBuf, ApiError> {
    let folder =
        paths::data_dir().ok_or_else(|| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "there is no home folder to save the update in.".to_owned()))?.join(FOLDER);
    let path = folder.join(name);
    let failed = |error: std::io::Error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("cannot save {}: {error}.", path.display()));
    std::fs::create_dir_all(&folder).map_err(failed)?;
    std::fs::write(&path, bytes).map_err(failed)?;
    #[cfg(unix)]
    if name.ends_with(".AppImage") {
        use std::os::unix::fs::PermissionsExt;
        /// Runnable by its owner only.
        const RUNNABLE: u32 = 0o700;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(RUNNABLE)).map_err(failed)?;
    }
    Ok(path)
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
    }

    #[test]
    fn the_checksum_is_read_for_the_right_file() {
        let sums = "AB12  hestia_0.3.0_amd64.deb\ncd34 *hestia_0.3.0_x64-setup.exe\n";
        assert_eq!(expected_sum(sums, "hestia_0.3.0_amd64.deb").as_deref(), Some("ab12"));
        assert_eq!(expected_sum(sums, "hestia_0.3.0_x64-setup.exe").as_deref(), Some("cd34"));
        assert_eq!(expected_sum(sums, "hestia_0.3.0_arm64.deb"), None);
    }
}
