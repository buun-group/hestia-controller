//! Updates: whether a newer Hestia is out on the person's channel. The daemon does the asking; the window fetches and
//! checks the installer itself (`updater.rs`).

use std::time::Duration;

use hestia_proto::{AUTHORIZATION, UpdateCheckRequest, UpdateStatus, routes};

use super::{ApiClient, ClientError, read};

/// How long a check may take: the daemon asks GitHub.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

impl ApiClient {
    /// The newest release on the stable channel, or with betas too, and whether it is newer.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or cannot reach GitHub.
    pub fn check_updates(&self, beta: bool) -> Result<UpdateStatus, ClientError> {
        let call = self.agent.post(self.url(routes::UPDATES_CHECK)).config().timeout_global(Some(CHECK_TIMEOUT)).build();
        read(call.header(AUTHORIZATION, self.bearer()).send_json(UpdateCheckRequest { beta }).map_err(|_| self.unreachable())?)
    }
}
