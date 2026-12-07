//! Connections added in the app: the adapters on offer, testing, adding, trusting a renewed certificate, renaming,
//! removing, and importing a manifest. A key goes on test and add only, and is never kept here.

use hestia_proto::{
    ACTOR, AUTHORIZATION, AdapterSpec, AdaptersResponse, ConnectionInfo, ConnectionRequest, ConnectionsResponse, ImportReport, ImportRequest, RenameRequest,
    TestResponse, TrustRequest, routes,
};

use super::{ACTOR_NAME, ApiClient, ClientError, IMPORT_TIMEOUT, read, read_empty};

impl ApiClient {
    /// The adapters the app can connect, with the words for the add form.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn adapters(&self) -> Result<Vec<AdapterSpec>, ClientError> {
        let response = self.agent.get(self.url(routes::ADAPTERS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<AdaptersResponse>(response).map(|answer| answer.adapters)
    }

    /// Every connection, without keys.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn connections(&self) -> Result<ConnectionsResponse, ClientError> {
        let response = self.agent.get(self.url(routes::CONNECTIONS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<ConnectionsResponse>(response)
    }

    /// Tries a connection without keeping it, and answers the certificate the device showed.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the device cannot be reached or refuses the key.
    pub fn test_connection(&self, request: &ConnectionRequest) -> Result<TestResponse, ClientError> {
        read(self.device_call(routes::CONNECTION_TEST).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Adds a connection after the daemon tests it with the trusted certificate. The key is not kept here.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the test fails.
    pub fn add_connection(&self, request: &ConnectionRequest) -> Result<ConnectionInfo, ClientError> {
        read(self.device_call(routes::CONNECTIONS).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Pins a renewed certificate on a connection added in the app.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the device does not answer with that certificate.
    pub fn trust_connection(&self, id: &str, fingerprint: &str) -> Result<ConnectionInfo, ClientError> {
        let route = routes::CONNECTION_TRUST.replace("{id}", id);
        read(self.device_call(&route).send_json(TrustRequest { fingerprint: fingerprint.to_owned() }).map_err(|_| self.unreachable())?)
    }

    /// Renames a connection added in the app.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or refuses the name or the connection (one from `config.toml`).
    pub fn rename_connection(&self, id: &str, label: &str) -> Result<ConnectionInfo, ClientError> {
        let route = routes::CONNECTION.replace("{id}", id);
        let request = self.agent.patch(self.url(&route)).header(AUTHORIZATION, self.bearer());
        read(request.send_json(RenameRequest { label: label.to_owned() }).map_err(|_| self.unreachable())?)
    }

    /// Removes a connection added in the app; the daemon forgets its key.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn remove_connection(&self, id: &str) -> Result<(), ClientError> {
        let route = routes::CONNECTION.replace("{id}", id);
        read_empty(self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Plans a manifest, or applies it when `request.apply` is true.
    ///
    /// # Errors
    /// See [`ClientError`].
    pub fn import(&self, request: &ImportRequest) -> Result<ImportReport, ClientError> {
        let call = self.agent.post(self.url(routes::IMPORT)).config().timeout_global(Some(IMPORT_TIMEOUT)).build();
        read(call.header(AUTHORIZATION, self.bearer()).header(ACTOR, ACTOR_NAME).send_json(request).map_err(|_| self.unreachable())?)
    }
}
