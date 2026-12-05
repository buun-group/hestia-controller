//! Saved credentials: list them, keep one, forget one. A credential's key goes to the daemon once, when it is kept; no
//! answer carries it back, and a connection that uses one sends only its id.

use hestia_proto::{AUTHORIZATION, CredentialInfo, CredentialRequest, CredentialsResponse, routes};

use super::{ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// Every saved credential, without keys.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn credentials(&self) -> Result<Vec<CredentialInfo>, ClientError> {
        let response = self.agent.get(self.url(routes::CREDENTIALS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<CredentialsResponse>(response).map(|answer| answer.credentials)
    }

    /// Keeps a credential; its key goes to the daemon and is sealed there.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses, such as for an empty name or key.
    pub fn add_credential(&self, request: &CredentialRequest) -> Result<CredentialInfo, ClientError> {
        let call = self.agent.post(self.url(routes::CREDENTIALS)).header(AUTHORIZATION, self.bearer());
        read(call.send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Forgets a credential and its key.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn remove_credential(&self, id: &str) -> Result<(), ClientError> {
        let route = routes::CREDENTIAL.replace("{id}", id);
        read_empty(self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }
}
