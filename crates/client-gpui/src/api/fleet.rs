//! Compute agents: read the limits, the runs and whether the keys are set; change the limits; send a key once; stop a
//! run. A key goes to the daemon and no answer carries it back.

use hestia_proto::{
    AUTHORIZATION, AgentRun, EnvironmentRequest, FleetEnvironment, FleetKeyRequest, FleetResponse, FleetSettings, GithubLink, SessionRequest, routes,
};

use super::{ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// The limits, the keys set and the latest runs.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn fleet(&self) -> Result<FleetResponse, ClientError> {
        read(self.agent.get(self.url(routes::FLEET)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Keeps the limits.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses them, saying why.
    pub fn set_fleet(&self, settings: &FleetSettings) -> Result<FleetSettings, ClientError> {
        read(self.agent.put(self.url(routes::FLEET)).header(AUTHORIZATION, self.bearer()).send_json(settings).map_err(|_| self.unreachable())?)
    }

    /// Keeps a key, or forgets it when the value is empty.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn set_fleet_key(&self, request: &FleetKeyRequest) -> Result<(), ClientError> {
        read_empty(self.agent.put(self.url(routes::FLEET_KEYS)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Stops a run.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the run already ended.
    pub fn cancel_run(&self, id: i64) -> Result<AgentRun, ClientError> {
        let route = routes::FLEET_CANCEL.replace("{id}", &id.to_string());
        read(self.agent.post(self.url(&route)).header(AUTHORIZATION, self.bearer()).send_empty().map_err(|_| self.unreachable())?)
    }

    /// Starts an interactive session.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or no machine has room, saying why.
    pub fn start_session(&self, request: &SessionRequest) -> Result<AgentRun, ClientError> {
        read(self.agent.post(self.url(routes::FLEET_SESSIONS)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Keeps or removes a repository's environment; answers them all.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses it, saying why.
    pub fn set_environment(&self, request: &EnvironmentRequest) -> Result<Vec<FleetEnvironment>, ClientError> {
        read(self.agent.put(self.url(routes::FLEET_ENVIRONMENTS)).header(AUTHORIZATION, self.bearer()).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Where GitHub sign-in stands.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn github_link(&self) -> Result<GithubLink, ClientError> {
        read(self.agent.get(self.url(routes::FLEET_GITHUB)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Starts signing in to GitHub; the answer carries the code to enter there.
    ///
    /// # Errors
    /// When the daemon cannot be reached, has no OAuth client id, or GitHub will not start one.
    pub fn start_github(&self) -> Result<GithubLink, ClientError> {
        read(self.agent.post(self.url(routes::FLEET_GITHUB)).header(AUTHORIZATION, self.bearer()).send_empty().map_err(|_| self.unreachable())?)
    }

    /// Signs out of GitHub, or stops a sign-in waiting.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn sign_out_github(&self) -> Result<GithubLink, ClientError> {
        read(self.agent.delete(self.url(routes::FLEET_GITHUB)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }
}
