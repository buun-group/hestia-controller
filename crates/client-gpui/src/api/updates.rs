//! Updates: whether a newer Hestia is out on the person's channel, and the checked installer for it. The daemon does
//! the asking and the downloading; the window only opens the file it names.

use std::time::Duration;

use hestia_proto::{AUTHORIZATION, UpdateCheckRequest, UpdateDownload, UpdateDownloadRequest, UpdateStatus, routes};

use super::{ApiClient, ClientError, read};

/// How long a check may take: the daemon asks GitHub.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a download may take: the daemon fetches the installer, up to its own ten minutes.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(11);

impl ApiClient {
    /// The newest release on the stable channel, or with betas too, and whether it is newer.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or cannot reach GitHub.
    pub fn check_updates(&self, beta: bool) -> Result<UpdateStatus, ClientError> {
        let call = self.agent.post(self.url(routes::UPDATES_CHECK)).config().timeout_global(Some(CHECK_TIMEOUT)).build();
        read(call.header(AUTHORIZATION, self.bearer()).send_json(UpdateCheckRequest { beta }).map_err(|_| self.unreachable())?)
    }

    /// Downloads this machine's installer for `version`, checked against the release's checksums.
    ///
    /// # Errors
    /// When the daemon cannot be reached, the release has no installer for this system, or the file does not match.
    pub fn download_update(&self, version: &str) -> Result<UpdateDownload, ClientError> {
        let call = self.agent.post(self.url(routes::UPDATES_DOWNLOAD)).config().timeout_global(Some(DOWNLOAD_TIMEOUT)).build();
        read(call.header(AUTHORIZATION, self.bearer()).send_json(UpdateDownloadRequest { version: version.to_owned() }).map_err(|_| self.unreachable())?)
    }
}
