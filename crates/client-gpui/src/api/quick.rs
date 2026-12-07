//! The terminal lock and quick commands. The lock's code is sent once, for the change, and never kept.

use hestia_proto::{AUTHORIZATION, QuickCommand, QuickRequest, QuickResponse, TerminalLock, TerminalLockRequest, routes};

use super::{ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// Whether terminals ask for the reveal code.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn terminal_lock(&self) -> Result<TerminalLock, ClientError> {
        read(self.agent.get(self.url(routes::TERMINAL_LOCK)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Turns the terminal lock on or off, with the reveal code.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the code is wrong or locked.
    pub fn set_terminal_lock(&self, request: &TerminalLockRequest) -> Result<TerminalLock, ClientError> {
        read(self.agent.put(self.url(routes::TERMINAL_LOCK)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Every quick command.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn quick_commands(&self) -> Result<Vec<QuickCommand>, ClientError> {
        read::<QuickResponse>(self.agent.get(self.url(routes::QUICK)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
            .map(|answer| answer.commands)
    }

    /// Keeps a quick command.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses it.
    pub fn add_quick(&self, request: &QuickRequest) -> Result<QuickCommand, ClientError> {
        read(self.agent.post(self.url(routes::QUICK)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Forgets quick command `id`.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn remove_quick(&self, id: &str) -> Result<(), ClientError> {
        let route = routes::QUICK_ONE.replace("{id}", id);
        read_empty(self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }
}
