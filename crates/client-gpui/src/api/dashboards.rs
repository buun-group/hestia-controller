//! Dashboards on the daemon: the list, one dashboard with its YAML, making, replacing and removing one. The daemon
//! checks the YAML; an error from it says what to fix and where.

use hestia_proto::{AUTHORIZATION, Dashboard, DashboardDoc, DashboardSource, DashboardsResponse, routes};

use super::{ApiClient, ClientError, read, read_empty};

impl ApiClient {
    /// Every dashboard, by name.
    ///
    /// # Errors
    /// When the daemon cannot be reached.
    pub fn dashboards(&self) -> Result<DashboardsResponse, ClientError> {
        read(self.agent.get(self.url(routes::DASHBOARDS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Dashboard `id`, with its YAML and what it parses to.
    ///
    /// # Errors
    /// When the daemon cannot be reached or has no such dashboard.
    pub fn dashboard(&self, id: &str) -> Result<DashboardDoc, ClientError> {
        let route = routes::DASHBOARD.replace("{id}", id);
        read(self.agent.get(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Makes a dashboard from `source`.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or refuses the YAML with what to fix.
    pub fn create_dashboard(&self, source: &str) -> Result<DashboardDoc, ClientError> {
        let request = self.agent.post(self.url(routes::DASHBOARDS)).header(AUTHORIZATION, self.bearer());
        read(request.send_json(DashboardSource { source: source.to_owned(), dashboard: None }).map_err(|_| self.unreachable())?)
    }

    /// Replaces dashboard `id` with `dashboard`, as built in the editor; the daemon writes its YAML.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or refuses the dashboard with what to fix.
    pub fn update_dashboard(&self, id: &str, dashboard: &Dashboard) -> Result<DashboardDoc, ClientError> {
        let route = routes::DASHBOARD.replace("{id}", id);
        let request = self.agent.put(self.url(&route)).header(AUTHORIZATION, self.bearer());
        let body = DashboardSource { source: String::new(), dashboard: Some(dashboard.clone()) };
        read(request.send_json(body).map_err(|_| self.unreachable())?)
    }

    /// Removes dashboard `id`.
    ///
    /// # Errors
    /// When the daemon cannot be reached or has no such dashboard.
    pub fn remove_dashboard(&self, id: &str) -> Result<(), ClientError> {
        let route = routes::DASHBOARD.replace("{id}", id);
        read_empty(self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }
}
