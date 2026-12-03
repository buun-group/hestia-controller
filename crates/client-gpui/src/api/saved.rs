//! What the owner sets on a connection or SSH login after it is kept: its icon, and the reveal code that lets a kept
//! secret be shown. A revealed secret is held by the caller only as long as it is on screen.

use hestia_proto::{AUTHORIZATION, IconRequest, RevealCodeRequest, RevealRequest, RevealResponse, RevealStatus, routes};

use super::{ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// Sets or clears the icon a connection or SSH login shows.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn set_icon(&self, request: &IconRequest) -> Result<(), ClientError> {
        read_empty(self.agent.put(self.url(routes::ICONS)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Whether a reveal code is set, and how long it stays locked.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn reveal_status(&self) -> Result<RevealStatus, ClientError> {
        read(self.agent.get(self.url(routes::REVEAL)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Sets the reveal code, or changes it with the current one.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or refuses the code or the current one.
    pub fn set_reveal_code(&self, request: &RevealCodeRequest) -> Result<(), ClientError> {
        read_empty(self.agent.put(self.url(routes::REVEAL)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// A kept secret, for the reveal code.
    ///
    /// # Errors
    /// When the daemon cannot be reached, the code is wrong or locked, or nothing is kept.
    pub fn reveal_secret(&self, request: &RevealRequest) -> Result<String, ClientError> {
        read::<RevealResponse>(self.device_call(routes::REVEAL_SECRET).send_json(request).map_err(|_| self.unreachable())?).map(|answer| answer.secret)
    }
}
