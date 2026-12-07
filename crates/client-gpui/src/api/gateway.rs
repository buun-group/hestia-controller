//! Remote access through the Hestia Gateway, as the daemon sees it: whether its link is up, the paired apps, a
//! one-time pairing code (for the reveal code), unpairing an app, and setting the gateway up or turning it off.

use hestia_proto::gateway::{EnrollCode, GatewaySetup, GatewayStatus, PairCode};
use hestia_proto::{AUTHORIZATION, TERMINAL_CODE, routes};

use super::{ApiClient, ClientError, TEST_TIMEOUT, read, read_empty};

impl ApiClient {
    /// The gateway link and the paired apps.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn gateway_status(&self) -> Result<GatewayStatus, ClientError> {
        read(self.agent.get(self.url(routes::GATEWAY)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Sets the gateway up on the daemon. The daemon dials it once with the daemon token before keeping anything, so
    /// this may take a few seconds.
    ///
    /// # Errors
    /// When the gateway refuses the token or cannot be reached, `config.toml` sets the gateway, or the daemon cannot
    /// be reached.
    pub fn gateway_set_up(&self, setup: &GatewaySetup) -> Result<(), ClientError> {
        let call = self.agent.put(self.url(routes::GATEWAY)).config().timeout_global(Some(TEST_TIMEOUT)).build();
        read_empty(call.header(AUTHORIZATION, self.bearer()).send_json(setup).map_err(|_| self.unreachable())?)
    }

    /// Turns off a gateway set up in the app.
    ///
    /// # Errors
    /// When `config.toml` sets the gateway, or the daemon cannot be reached.
    pub fn gateway_turn_off(&self) -> Result<(), ClientError> {
        read_empty(self.agent.delete(self.url(routes::GATEWAY)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// A one-time code for Add a machine, with the install lines that carry it.
    ///
    /// # Errors
    /// When no gateway with a client token is set up, or the daemon cannot be reached.
    pub fn gateway_enroll(&self) -> Result<EnrollCode, ClientError> {
        read(self.agent.post(self.url(routes::GATEWAY_ENROLL)).header(AUTHORIZATION, self.bearer()).send_empty().map_err(|_| self.unreachable())?)
    }

    /// A pairing code for one more app, for the reveal code `code`.
    ///
    /// # Errors
    /// When no gateway is set up, the code is wrong or locked, or the daemon cannot be reached.
    pub fn gateway_pair(&self, code: &str) -> Result<PairCode, ClientError> {
        read(
            self.agent
                .post(self.url(routes::GATEWAY_PAIR))
                .header(AUTHORIZATION, self.bearer())
                .header(TERMINAL_CODE, code)
                .send_empty()
                .map_err(|_| self.unreachable())?,
        )
    }

    /// Unpairs the app with Noise key `key`; its sessions close at once.
    ///
    /// # Errors
    /// When the daemon cannot be reached or knows no such app.
    pub fn gateway_unpair(&self, key: &str) -> Result<(), ClientError> {
        let route = routes::GATEWAY_DEVICE.replace("{key}", key);
        read_empty(self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }
}
