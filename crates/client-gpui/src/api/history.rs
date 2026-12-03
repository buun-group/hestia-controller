//! A resource's readings over time, for the charts on its page.

use std::time::Duration;

use hestia_core::ResourceId;
use hestia_proto::{AUTHORIZATION, HistoryRequest, HistoryResponse, routes};

use super::{ApiClient, ClientError, read};

/// How long a history read may take: the daemon reads it from its own database.
const HISTORY_TIMEOUT: Duration = Duration::from_secs(15);

impl ApiClient {
    /// Every reading `resource` has, each with its samples over the last `hours`.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn history(&self, resource: &ResourceId, hours: u64) -> Result<HistoryResponse, ClientError> {
        let call = self.agent.post(self.url(routes::HISTORY)).config().timeout_global(Some(HISTORY_TIMEOUT)).build();
        read(call.header(AUTHORIZATION, self.bearer()).send_json(HistoryRequest { resource: resource.clone(), hours }).map_err(|_| self.unreachable())?)
    }
}
