//! AI agents and their approvals, as the window holds them: the agents allowed in, the token just made (shown once),
//! and the destructive actions agents asked for, waiting for the person. Polled beside the snapshot; every call runs
//! on the background executor through `api.rs`.

use std::time::Duration;

use gpui::{AppContext, ClipboardItem, Context, Entity};
use hestia_proto::{AgentInfo, Approval, ApprovalStatus, NewAgentResponse};

use crate::input::TextInput;
use crate::workspace::{Selection, Workspace};

/// How often the window asks for approvals and agents.
const POLL: Duration = Duration::from_secs(2);

/// The kinds of agent the page offers to connect, each with its own setup snippet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Claude Code, through `claude mcp add`.
    ClaudeCode,
    /// Claude Desktop, through its config file.
    ClaudeDesktop,
    /// Any other MCP client.
    Other,
}

impl Kind {
    /// Every kind, in the page's order.
    pub const ALL: [Self; 3] = [Self::ClaudeCode, Self::ClaudeDesktop, Self::Other];

    /// The brand whose logo marks it on the agents page, as `art::Logo::for_brand` reads it.
    #[must_use]
    pub fn brand(self) -> &'static str {
        match self {
            Self::ClaudeCode | Self::ClaudeDesktop => "claude",
            Self::Other => "mcp",
        }
    }

    /// The brand for an agent already allowed in, read from its name, since the daemon keeps no kind: Claude's when
    /// the name says Claude, the MCP mark otherwise.
    #[must_use]
    pub fn brand_of(name: &str) -> &'static str {
        if name.to_ascii_lowercase().contains("claude") { Self::ClaudeCode.brand() } else { Self::Other.brand() }
    }
}

/// The setup that connects an agent: a command or config, with its token. Syntax for another program, not words for
/// the person, so it lives here rather than in `copy.rs`.
#[must_use]
pub fn snippet(kind: Kind, endpoint: &str, token: &str) -> String {
    match kind {
        Kind::ClaudeCode => format!("claude mcp add --transport http hestia {endpoint} --header \"Authorization: Bearer {token}\""),
        Kind::ClaudeDesktop => format!(
            "{{\n  \"mcpServers\": {{\n    \"hestia\": {{\n      \"command\": \"npx\",\n      \"args\": [\"-y\", \"mcp-remote\", \"{endpoint}\", \"--allow-http\", \"--header\", \"Authorization:${{HESTIA_AUTH}}\"],\n      \"env\": {{ \"HESTIA_AUTH\": \"Bearer {token}\" }}\n    }}\n  }}\n}}"
        ),
        Kind::Other => format!(
            "{{\n  \"mcpServers\": {{\n    \"hestia\": {{\n      \"type\": \"http\",\n      \"url\": \"{endpoint}\",\n      \"headers\": {{ \"Authorization\": \"Bearer {token}\" }}\n    }}\n  }}\n}}"
        ),
    }
}

/// A token just made, with the snippet that connects it. The daemon never shows the token again.
pub struct Issued {
    /// What it was made for.
    pub kind: Kind,
    /// The agent, its token and the endpoint.
    pub made: NewAgentResponse,
    /// True once the snippet was copied.
    pub copied: bool,
}

/// The agents page's state.
#[derive(Default)]
pub struct Agents {
    /// True once the first fetch has answered, so the view shows skeletons until then.
    pub loaded: bool,
    /// Agents allowed in, oldest first.
    pub list: Vec<AgentInfo>,
    /// The MCP endpoint, once the daemon said.
    pub endpoint: String,
    /// Pending approvals first, then the latest decided.
    pub approvals: Vec<Approval>,
    /// The token just made.
    pub issued: Option<Issued>,
    /// The agent whose Revoke was pressed once; a second press revokes.
    pub arming: Option<i64>,
    /// Approvals being decided, so their buttons do nothing twice.
    pub deciding: Vec<i64>,
    /// The reveal code field, while an approval waits.
    pub code: Option<Entity<TextInput>>,
    /// The approval whose whole content is on screen.
    pub reading: Option<i64>,
    /// Why the last answer to an approval was not taken.
    pub refused: Option<String>,
    /// The last thing that went wrong here.
    pub error: Option<String>,
}

impl Agents {
    /// The approvals waiting for the person.
    pub fn pending(&self) -> impl Iterator<Item = &Approval> {
        self.approvals.iter().filter(|approval| approval.status == ApprovalStatus::Pending)
    }
}

/// Starts polling agents and approvals for as long as the window lives.
pub fn watch(cx: &mut Context<Workspace>) {
    cx.spawn(async move |this, cx| {
        loop {
            let Ok(api) = this.update(cx, |this, _| this.api.clone()) else { return };
            if let Some(api) = api {
                let fetched = cx.background_executor().spawn(async move { Ok::<_, crate::api::ClientError>((api.agents()?, api.approvals()?)) }).await;
                if let Ok((agents, approvals)) = fetched {
                    let updated = this.update(cx, |this, cx| {
                        this.agents.list = agents.agents;
                        this.agents.loaded = true;
                        this.agents.endpoint = agents.endpoint;
                        this.agents.approvals = approvals;
                        if this.agents.pending().next().is_none() {
                            this.agents.code = None;
                            this.agents.refused = None;
                        } else if this.agents.code.is_none() {
                            this.agents.code = Some(cx.new(|cx| TextInput::new(crate::copy::ENTER_CODE, true, cx)));
                        }
                        cx.notify();
                    });
                    if updated.is_err() {
                        return;
                    }
                }
            }
            cx.background_executor().timer(POLL).await;
        }
    })
    .detach();
}

impl Workspace {
    /// Shows the agents page.
    pub fn select_agents(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection::Agents;
        self.notice = None;
        cx.notify();
    }

    /// Allows a new agent in, and keeps its token to show once.
    pub fn connect_agent(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let base = crate::copy::agent_kind(kind);
        let taken = self.agents.list.iter().filter(|agent| agent.name == base || agent.name.starts_with(&format!("{base} "))).count();
        let name = crate::copy::agent_name(base, taken + 1);
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { api.new_agent(&name) }).await;
            let _ = this.update(cx, |this, cx| {
                match made {
                    Ok(made) => {
                        this.agents.list.push(made.agent.clone());
                        this.agents.issued = Some(Issued { kind, made, copied: false });
                        this.agents.error = None;
                    }
                    Err(error) => this.agents.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Copies the just-made token's setup snippet.
    pub fn copy_snippet(&mut self, cx: &mut Context<Self>) {
        if let Some(issued) = &mut self.agents.issued {
            cx.write_to_clipboard(ClipboardItem::new_string(snippet(issued.kind, &issued.made.endpoint, &issued.made.token)));
            issued.copied = true;
            cx.notify();
        }
    }

    /// Hides the just-made token for good.
    pub fn dismiss_issued(&mut self, cx: &mut Context<Self>) {
        self.agents.issued = None;
        cx.notify();
    }

    /// Revokes an agent on the second press.
    pub fn revoke_agent(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.agents.arming != Some(id) {
            self.agents.arming = Some(id);
            cx.notify();
            return;
        }
        self.agents.arming = None;
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let revoked = cx.background_executor().spawn(async move { api.revoke_agent(id) }).await;
            let _ = this.update(cx, |this, cx| {
                match revoked {
                    Ok(()) => this.agents.list.retain(|agent| agent.id != id),
                    Err(error) => this.agents.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows or hides the whole content of what an approval would run.
    pub fn read_approval(&mut self, id: i64, cx: &mut Context<Self>) {
        self.agents.reading = if self.agents.reading == Some(id) { None } else { Some(id) };
        cx.notify();
    }

    /// Approves (and so runs) or denies an agent's request. Approving sends the digest of what is on screen, so what
    /// runs is what was read, and the reveal code typed, which is then emptied.
    pub fn decide(&mut self, id: i64, approve: bool, cx: &mut Context<Self>) {
        if self.agents.deciding.contains(&id) {
            return;
        }
        let Some(digest) = self.agents.approvals.iter().find(|kept| kept.id == id).map(|kept| kept.digest.clone()) else { return };
        let code = self.agents.code.as_ref().map(|field| field.read(cx).text().trim().to_owned()).filter(|code| approve && !code.is_empty());
        if approve && code.is_none() {
            self.agents.refused = Some(crate::copy::APPROVE_NEEDS_CODE.to_owned());
            cx.notify();
            return;
        }
        let Some(api) = self.api.clone() else { return };
        if let Some(field) = self.agents.code.clone().filter(|_| approve) {
            field.update(cx, TextInput::clear);
        }
        self.agents.deciding.push(id);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let decided = cx.background_executor().spawn(async move { api.decide(id, approve, digest, code) }).await;
            let _ = this.update(cx, |this, cx| {
                this.agents.deciding.retain(|deciding| *deciding != id);
                match decided {
                    Ok(approval) => {
                        if let Some(kept) = this.agents.approvals.iter_mut().find(|kept| kept.id == id) {
                            *kept = approval;
                        }
                        this.agents.refused = None;
                    }
                    Err(error) => this.agents.refused = Some(error.to_string()),
                }
                cx.notify();
            });
            this.update(cx, Workspace::refresh).ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_named_for_claude_wears_its_logo() {
        assert_eq!(Kind::brand_of("Claude Code 2"), "claude");
        assert_eq!(Kind::brand_of("Cursor"), "mcp");
        for kind in Kind::ALL {
            assert!(crate::art::Logo::for_brand(kind.brand()).is_some(), "{kind:?} has no logo");
        }
    }
}
