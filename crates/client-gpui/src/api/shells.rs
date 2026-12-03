//! SSH logins: list them, make a key pair, test one, keep it, forget it. A login's secret goes to the daemon once, on
//! test and keep; no answer carries it back.

use hestia_proto::{AUTHORIZATION, NewKeyResponse, ShellInfo, ShellRequest, ShellTestResponse, ShellsResponse, routes};

use super::{ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// Every saved login, without secrets.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn shells(&self) -> Result<Vec<ShellInfo>, ClientError> {
        let response = self.agent.get(self.url(routes::SHELLS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<ShellsResponse>(response).map(|answer| answer.shells)
    }

    /// A key pair the daemon makes and holds; answers its id and the public line for `authorized_keys`.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn new_key(&self) -> Result<NewKeyResponse, ClientError> {
        read(self.agent.post(self.url(routes::SHELL_KEYS)).header(AUTHORIZATION, self.bearer()).send_empty().map_err(|_| self.unreachable())?)
    }

    /// Logs in without keeping anything, and answers the machine's host key.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the machine cannot be reached or refuses the login.
    pub fn test_shell(&self, request: &ShellRequest) -> Result<ShellTestResponse, ClientError> {
        read(self.device_call(routes::SHELL_TEST).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Keeps a login after the daemon tests it with the trusted host key.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the test fails.
    pub fn add_shell(&self, request: &ShellRequest) -> Result<ShellInfo, ClientError> {
        read(self.device_call(routes::SHELLS).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Forgets a login and its secret.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn remove_shell(&self, id: &str) -> Result<(), ClientError> {
        let route = routes::SHELL.replace("{id}", id);
        read_empty(self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }
}
