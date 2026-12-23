//! The window's state and what changes it: polling the daemon, choosing a resource, running an action. The views in
//! `views/` only draw this state and call its methods.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Context, FocusHandle, Task, Window};
use hestia_core::{ActionSpec, Resource, ResourceId};
use hestia_proto::{AuditEntry, ProviderSnapshot, Snapshot};

pub use crate::actions::{Actions, Notice};
use crate::agents::Agents;
use crate::api::{ApiClient, ClientError};
use crate::chrome::Chrome;
use crate::connections::Connections;
use crate::theme::Theme;

/// How often the window asks the daemon for a fresh snapshot.
const REFRESH: Duration = Duration::from_secs(2);
/// How often the window asks through a gateway: each ask is billed on the owner's Cloudflare plan.
const REFRESH_REMOTE: Duration = Duration::from_secs(10);
/// Failed polls in a row before the window says the daemon stopped answering, so one slow answer never flashes it.
const OFFLINE_AFTER: u8 = 2;
/// The startup loader shows at least this long, so it plays once through rather than flashing.
const SPLASH_MIN: Duration = Duration::from_millis(1600);
/// A manual refresh shows its motion at least this long, one cycle of `Motion::Refreshing`.
const REFRESH_MIN: Duration = Duration::from_millis(1200);

/// Where the window stands with the daemon.
pub enum Link {
    /// Before the first answer.
    Connecting,
    /// The last request worked.
    Online,
    /// The last request failed, with why.
    Offline(ClientError),
}

/// What the main pane shows.
#[derive(Clone, PartialEq, Eq)]
pub enum Selection {
    /// The whole lab.
    Overview,
    /// One resource.
    Resource(ResourceId),
    /// AI agents and their approvals.
    Agents,
    /// The devices the daemon connects to.
    Connections,
    /// Saved credentials, picked when adding a connection.
    Credentials,
    /// What the daemon noticed: open and recently resolved alerts.
    Alerts,
    /// Every resource doing work now, such as a busy CI runner.
    Jobs,
    /// The owner's dashboards, written in YAML.
    Dashboards,
    /// Interactive Claude sessions on lent machines, and agents working alone.
    Sessions,
    /// An open terminal, by its id.
    Terminal(u64),
}

/// The whole window.
pub struct Workspace {
    pub(crate) api: Option<Arc<ApiClient>>,
    /// Where the window stands with the daemon.
    pub link: Link,
    /// The last snapshot, kept while offline so the window does not go blank.
    pub snapshot: Snapshot,
    /// The newest audit entries.
    pub audit: Vec<AuditEntry>,
    /// What the main pane shows.
    pub selection: Selection,
    /// The selected resource's actions.
    pub actions: Actions,
    /// An action waiting for the person to confirm it.
    pub confirming: Option<(ResourceId, ActionSpec)>,
    /// The reveal code field of that question, once the daemon asked for the code.
    pub confirm_code: Option<gpui::Entity<crate::input::TextInput>>,
    /// Why the daemon asked for the code.
    pub confirm_problem: Option<String>,
    /// The setup guide, while open.
    pub guide: Option<crate::guide::Open>,
    /// True while an action runs.
    pub running: bool,
    /// True while a refresh the person asked for runs.
    pub refreshing: bool,
    started: Instant,
    /// The last action's outcome.
    pub notice: Option<Notice>,
    /// The sidebar, settings, theme and folds.
    pub chrome: Chrome,
    /// AI agents and approvals.
    pub agents: Agents,
    /// Connections and the add form.
    pub connections: Connections,
    /// The open machine's link, when it is a reporter's machine.
    pub links: crate::links::Links,
    /// The manifest being imported, while its card is open.
    pub import: Option<crate::import::Import>,
    /// Saved SSH logins and their form.
    pub shells: crate::shells::Shells,
    /// Saved credentials and their form.
    pub credentials: crate::credentials::Credentials,
    /// Open terminals.
    pub terminals: crate::terminal::Terminals,
    /// The connection or SSH login whose icon picker is open.
    pub picking: Option<hestia_proto::Saved>,
    /// The reveal code prompt, the secret on screen, and the settings form.
    pub reveal: crate::reveal::Reveal,
    /// Updates: the last check, the download, the toast.
    pub updates: crate::updater::Updates,
    /// The open resource's charts.
    pub history: crate::history::History,
    /// The command palette, while open.
    pub palette: Option<crate::palette::Palette>,
    /// Alerts: the page's list, and which open ones are known.
    pub alerts: crate::alerts::Alerts,
    /// Notification channels and the add form.
    pub notifications: crate::notifications::Notifications,
    /// Compute agents: the settings section's state.
    pub fleet: crate::fleet::Fleet,
    /// The Sessions page.
    pub sessions: crate::sessions::Sessions,
    /// Remote access through the Hestia Gateway.
    pub gateway: crate::gateway::Gateway,
    /// The sidebar name being edited, after a double click.
    pub renaming: Option<crate::rename::Renaming>,
    /// The Dashboards page.
    pub dashboards: crate::dashboards::Dashboards,
    /// True once this window has tried to start a daemon, so it tries once.
    launched: bool,
    /// Polls that failed in a row since the last one that answered.
    misses: u8,
    /// Holds keyboard focus, so the window's shortcuts work before anything is clicked.
    pub focus: FocusHandle,
    _refresh: Task<()>,
    _activation: gpui::Subscription,
}

impl Workspace {
    /// A workspace that starts polling the daemon at once.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (api, link) = match ApiClient::from_env() {
            Ok(api) => (Some(Arc::new(api)), Link::Connecting),
            Err(error) => (None, Link::Offline(error)),
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let chrome = Chrome::load();
        cx.set_global(Theme::resolve(chrome.prefs.theme));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SPLASH_MIN).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
        crate::agents::watch(cx);
        let mut chrome = chrome;
        chrome.active = window.is_window_active();
        // Desktop notifications show only while the window is behind others, so it watches its own activation.
        let activation = cx.observe_window_activation(window, |this, window, _| this.chrome.active = window.is_window_active());
        let refresh = cx.spawn(async move |this, cx| {
            loop {
                let Ok(api) = this.update(cx, Self::connection) else { return };
                if let Some(api) = api {
                    let fetched = cx.background_executor().spawn(async move { api.snapshot().and_then(|snapshot| Ok((snapshot, api.audit()?))) }).await;
                    if this.update(cx, |this, cx| this.take_poll(fetched, cx)).is_err() {
                        return;
                    }
                }
                cx.background_executor().timer(if crate::gateway::active() { REFRESH_REMOTE } else { REFRESH }).await;
            }
        });
        Self {
            api,
            link,
            snapshot: Snapshot::default(),
            audit: Vec::new(),
            selection: Selection::Overview,
            actions: Actions::Ready(Vec::new()),
            confirming: None,
            confirm_code: None,
            confirm_problem: None,
            guide: None,
            running: false,
            refreshing: false,
            started: Instant::now(),
            notice: None,
            chrome,
            agents: Agents::default(),
            connections: Connections::default(),
            links: crate::links::Links::default(),
            import: None,
            shells: crate::shells::Shells::default(),
            credentials: crate::credentials::Credentials::default(),
            terminals: crate::terminal::Terminals::default(),
            picking: None,
            launched: false,
            misses: 0,
            reveal: crate::reveal::Reveal::default(),
            updates: crate::updater::Updates::default(),
            history: crate::history::History::default(),
            palette: None,
            alerts: crate::alerts::Alerts::default(),
            notifications: crate::notifications::Notifications::default(),
            fleet: crate::fleet::Fleet::default(),
            sessions: crate::sessions::Sessions::default(),
            gateway: crate::gateway::Gateway::default(),
            renaming: None,
            dashboards: crate::dashboards::Dashboards::default(),
            focus,
            _refresh: refresh,
            _activation: activation,
        }
    }

    /// True while the startup loader shows: before the daemon's first answer, and for at least `SPLASH_MIN`.
    pub fn splash(&self) -> bool {
        self.snapshot.providers.is_empty() && (matches!(self.link, Link::Connecting) || self.started.elapsed() < SPLASH_MIN)
    }

    /// Has the daemon poll every device now and shows what they answer, rather than waiting for the next tick.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
        let Some(api) = self.connection(cx) else { return };
        self.refreshing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            // The fetch runs while the timer counts, so the motion plays once through even when the daemon answers at once.
            let fetching = executor.spawn(async move { api.refresh().and_then(|snapshot| Ok((snapshot, api.audit()?))) });
            executor.timer(REFRESH_MIN).await;
            let fetched = fetching.await;
            let _ = this.update(cx, |this, cx| {
                this.refreshing = false;
                this.take_poll(fetched, cx);
            });
        })
        .detach();
    }

    /// Starts the daemon installed beside this window, once, when none answers. The next poll picks it up.
    fn launch_daemon(&mut self, cx: &mut Context<Self>) {
        if self.launched {
            return;
        }
        self.launched = true;
        cx.background_executor().spawn(async { crate::launch::start_daemon() }).detach();
    }

    /// The daemon's address, for the offline state.
    pub fn daemon_url(&self) -> String {
        crate::gateway::url().unwrap_or_else(|| self.api.as_deref().map_or_else(crate::api::configured_url, |api| api.base().to_owned()))
    }

    /// The client to poll with. Without one (no token yet, or the last was refused) it looks again, so a daemon started
    /// after the window, or one that made a new token, is picked up on the next tick.
    fn connection(&mut self, cx: &mut Context<Self>) -> Option<Arc<ApiClient>> {
        if self.api.is_none() {
            match ApiClient::from_env() {
                Ok(api) => self.api = Some(Arc::new(api)),
                Err(error) => {
                    self.link = Link::Offline(error);
                    self.launch_daemon(cx);
                    cx.notify();
                }
            }
        }
        self.api.clone()
    }

    fn take_poll(&mut self, fetched: Result<(Snapshot, Vec<AuditEntry>), ClientError>, cx: &mut Context<Self>) {
        match fetched {
            Ok((snapshot, audit)) => {
                self.snapshot = snapshot;
                self.audit = audit;
                self.notice_alerts(cx);
                if !matches!(self.link, Link::Online) {
                    self.refresh_shells(cx);
                }
                self.link = Link::Online;
                self.misses = 0;
                self.check_updates_when_due(cx);
                self.refresh_history_when_due(cx);
                self.refresh_link(cx);
                self.refresh_dashboard_history(cx);
                self.refresh_group_history(cx);
            }
            Err(error) => {
                if matches!(error, ClientError::Unauthorized) {
                    self.api = None;
                }
                self.misses = self.misses.saturating_add(1);
                // A daemon that answered before gets one more poll's grace: a single slow answer is not an outage.
                let grace = matches!(self.link, Link::Online) && self.misses < OFFLINE_AFTER && !matches!(error, ClientError::Unauthorized);
                if !grace {
                    if matches!(error, ClientError::Unreachable { .. }) {
                        self.launch_daemon(cx);
                    }
                    self.link = Link::Offline(error);
                }
            }
        }
        cx.notify();
    }

    /// Puts `text` on the clipboard and says so in a toast, for the copy buttons beside values the window shows.
    pub fn copy_text(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
        self.toast(crate::updater::Toast { text: crate::copy::COPIED.to_owned(), detail: Some(text), ok: true }, cx);
    }

    /// Shows the overview.
    pub fn select_overview(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection::Overview;
        self.notice = None;
        cx.notify();
    }

    /// Finds a resource and the provider that owns it in the last snapshot.
    pub fn find(&self, id: &ResourceId) -> Option<(&ProviderSnapshot, &Resource)> {
        self.snapshot.providers.iter().find_map(|provider| provider.resources.iter().find(|resource| &resource.id == id).map(|resource| (provider, resource)))
    }
}

/// The theme in effect, for views.
pub fn theme(cx: &App) -> Theme {
    *cx.global::<Theme>()
}
