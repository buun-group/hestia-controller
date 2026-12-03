//! Alerts: the list with the latest resolved, and marking them seen.

use hestia_proto::{AUTHORIZATION, AckRequest, Alert, AlertsResponse, routes};

use super::{ApiClient, ClientError, read};

/// How many resolved alerts the alerts page shows.
const RESOLVED_LIMIT: u32 = 50;

impl ApiClient {
    /// Open alerts, then the latest resolved.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn alerts(&self) -> Result<Vec<Alert>, ClientError> {
        let response = self
            .agent
            .get(self.url(routes::ALERTS))
            .query("limit", RESOLVED_LIMIT.to_string())
            .header(AUTHORIZATION, self.bearer())
            .call()
            .map_err(|_| self.unreachable())?;
        read::<AlertsResponse>(response).map(|answer| answer.alerts)
    }

    /// Marks alert `id` seen, or every open alert when None; answers the open alerts.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn ack_alerts(&self, id: Option<i64>) -> Result<Vec<Alert>, ClientError> {
        let response =
            self.agent.post(self.url(routes::ALERTS_ACK)).header(AUTHORIZATION, self.bearer()).send_json(AckRequest { id }).map_err(|_| self.unreachable())?;
        read::<AlertsResponse>(response).map(|answer| answer.alerts)
    }
}
