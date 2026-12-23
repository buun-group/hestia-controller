//! AI agents over MCP: the tokens allowed in, and the approvals they file for the owner to answer.

use hestia_proto::{ACTOR, AUTHORIZATION, AgentsResponse, Approval, ApprovalsResponse, DecideRequest, NewAgentRequest, NewAgentResponse, routes};

use super::{ACTOR_NAME, ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// The agents allowed in, and the MCP endpoint they connect to.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn agents(&self) -> Result<AgentsResponse, ClientError> {
        read(self.agent.get(self.url(routes::AGENTS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Allows a new agent in. The answer holds its token, which the daemon never shows again.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses the name.
    pub fn new_agent(&self, name: &str) -> Result<NewAgentResponse, ClientError> {
        let body = NewAgentRequest { name: name.to_owned() };
        read(self.agent.post(self.url(routes::AGENTS)).header(AUTHORIZATION, self.bearer()).send_json(&body).map_err(|_| self.unreachable())?)
    }

    /// Revokes an agent; its token stops working at once.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn revoke_agent(&self, id: i64) -> Result<(), ClientError> {
        let route = routes::AGENT.replace("{id}", &id.to_string());
        let response = self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read_empty(response)
    }

    /// Approvals: pending first, then the latest decided.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn approvals(&self) -> Result<Vec<Approval>, ClientError> {
        let response = self.agent.get(self.url(routes::APPROVALS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<ApprovalsResponse>(response).map(|answer| answer.approvals)
    }

    /// Approves (and so runs) or denies an agent's request. Approving is the person's confirmation: `digest` names the
    /// content they read, and `code` is their reveal code, which an agent with the API token does not have.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the approval was already decided or has lapsed.
    pub fn decide(&self, id: i64, approve: bool, digest: String, code: Option<String>) -> Result<Approval, ClientError> {
        let route = routes::APPROVAL_DECIDE.replace("{id}", &id.to_string());
        read(
            self.agent
                .post(self.url(&route))
                .header(AUTHORIZATION, self.bearer())
                .header(ACTOR, ACTOR_NAME)
                .send_json(DecideRequest { approve, digest, code })
                .map_err(|_| self.unreachable())?,
        )
    }
}
