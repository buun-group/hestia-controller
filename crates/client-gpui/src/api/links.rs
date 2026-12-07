//! Links: a reporter's machine whose own SSH server the daemon reaches through the gateway. Whether one is linked and
//! online, a one-time link code (for the reveal code) to run on the machine, and unlinking.

use hestia_proto::{AUTHORIZATION, LinkCode, LinkStatus, TERMINAL_CODE, routes};

use super::{ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// Whether connection `id`'s machine is linked, and whether its link is open now.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn link_status(&self, id: &str) -> Result<LinkStatus, ClientError> {
        let path = routes::CONNECTION_LINK.replace("{id}", id);
        read(self.agent.get(self.url(&path)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// A one-time code that links connection `id`'s machine, for the reveal code `code`.
    ///
    /// # Errors
    /// When no gateway with a client token is set up, it is not a reporter machine, the code is wrong or locked, or
    /// the daemon cannot be reached.
    pub fn link_code(&self, id: &str, code: &str) -> Result<LinkCode, ClientError> {
        let path = routes::CONNECTION_LINK.replace("{id}", id);
        read(self.agent.post(self.url(&path)).header(AUTHORIZATION, self.bearer()).header(TERMINAL_CODE, code).send_empty().map_err(|_| self.unreachable())?)
    }

    /// Unlinks connection `id`'s machine; its link closes at once.
    ///
    /// # Errors
    /// When it was not linked, or the daemon cannot be reached.
    pub fn unlink(&self, id: &str) -> Result<(), ClientError> {
        let path = routes::CONNECTION_LINK.replace("{id}", id);
        read_empty(self.agent.delete(self.url(&path)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }
}
