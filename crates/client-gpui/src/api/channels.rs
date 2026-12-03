//! Notification channels: list them, test one, add one, remove one. A channel's URL goes to the daemon once, on test
//! and add; no answer carries it back.

use hestia_proto::{AUTHORIZATION, ChannelInfo, ChannelRequest, ChannelTestRequest, ChannelTestResponse, ChannelsResponse, routes};

use super::{ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// Every notification channel.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn channels(&self) -> Result<Vec<ChannelInfo>, ClientError> {
        let response = self.agent.get(self.url(routes::CHANNELS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<ChannelsResponse>(response).map(|answer| answer.channels)
    }

    /// Sends a test message through a kept channel, or one not added yet.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn test_channel(&self, request: &ChannelTestRequest) -> Result<ChannelTestResponse, ClientError> {
        let response =
            self.agent.post(self.url(routes::CHANNEL_TEST)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?;
        read(response)
    }

    /// Adds a channel; the daemon seals its URL.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn add_channel(&self, request: &ChannelRequest) -> Result<ChannelInfo, ClientError> {
        let response = self.agent.post(self.url(routes::CHANNELS)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?;
        read(response)
    }

    /// Removes a channel and its sealed URL.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn remove_channel(&self, id: &str) -> Result<(), ClientError> {
        let route = routes::CHANNEL.replace("{id}", id);
        read_empty(self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }
}
