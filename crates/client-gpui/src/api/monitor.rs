//! Installing the reporter on a terminal's machine. The daemon does the install and keeps the new key; the answer
//! carries only the connection and what the install printed.

use std::time::Duration;

use hestia_proto::{AUTHORIZATION, ErrorBody, MonitorResponse, TERMINAL_CODE, routes};

use super::{ApiClient, ClientError, read};

/// How long the daemon may take: its own limit on the install, with room for the login and the connection.
const MONITOR_TIMEOUT: Duration = Duration::from_secs(360);

impl ApiClient {
    /// Installs the reporter on login `id`'s machine; `code` is the reveal code, sent while terminals are locked.
    ///
    /// # Errors
    /// [`ClientError::Locked`] when the code is missing or wrong, else when the daemon cannot be reached or the install
    /// fails.
    pub fn install_monitor(&self, id: &str, code: Option<&str>) -> Result<MonitorResponse, ClientError> {
        let route = routes::SHELL_MONITOR.replace("{id}", id);
        let mut call = self.agent.post(self.url(&route)).config().timeout_global(Some(MONITOR_TIMEOUT)).build().header(AUTHORIZATION, self.bearer());
        if let Some(code) = code {
            call = call.header(TERMINAL_CODE, code);
        }
        let mut response = call.send_empty().map_err(|_| self.unreachable())?;
        if response.status() == ureq::http::StatusCode::LOCKED {
            let why = response.body_mut().read_json::<ErrorBody>().map(|body| body.error).unwrap_or_default();
            return Err(ClientError::Locked(why));
        }
        read(response)
    }
}
