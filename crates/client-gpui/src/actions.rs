//! Running actions from the window: the selected resource's actions, the confirmation a destructive one waits for, and
//! the outcome shown under them. Every call runs on the background executor through `api.rs`.

use gpui::Context;
use hestia_core::{ActionSpec, ResourceId};

use crate::workspace::{Selection, Workspace};

/// The actions of the selected resource.
pub enum Actions {
    /// Being fetched.
    Loading,
    /// Fetched.
    Ready(Vec<ActionSpec>),
    /// The fetch failed.
    Failed(String),
}

/// The outcome of the last action, shown under the actions.
pub struct Notice {
    /// Whether it worked.
    pub ok: bool,
    /// What happened.
    pub text: String,
}

impl Workspace {
    /// Shows one resource and fetches its actions.
    pub fn select(&mut self, resource: ResourceId, cx: &mut Context<Self>) {
        if self.selection == Selection::Resource(resource.clone()) {
            return;
        }
        self.selection = Selection::Resource(resource.clone());
        self.notice = None;
        self.load_history(resource.clone(), cx);
        self.load_actions(resource, cx);
    }

    fn load_actions(&mut self, resource: ResourceId, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.actions = Actions::Loading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let wanted = resource.clone();
            let fetched = cx.background_executor().spawn(async move { api.actions(&resource) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.selection != Selection::Resource(wanted) {
                    return;
                }
                this.actions = match fetched {
                    Ok(actions) => Actions::Ready(actions),
                    Err(error) => Actions::Failed(error.to_string()),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs an action, asking first when it is destructive.
    pub fn request(&mut self, resource: ResourceId, spec: ActionSpec, cx: &mut Context<Self>) {
        if spec.destructive {
            self.confirming = Some((resource, spec));
            cx.notify();
        } else {
            self.run(resource, spec, false, cx);
        }
    }

    /// Runs the action waiting for confirmation.
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        if let Some((resource, spec)) = self.confirming.take() {
            self.run(resource, spec, true, cx);
        }
    }

    /// Drops the action waiting for confirmation.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.confirming = None;
        cx.notify();
    }

    fn run(&mut self, resource: ResourceId, spec: ActionSpec, confirmed: bool, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.running = true;
        self.notice = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let target = resource.clone();
            let outcome =
                cx.background_executor().spawn(async move { api.execute(&target, &spec.id, confirmed).and_then(|done| Ok((done, api.snapshot()?))) }).await;
            let _ = this.update(cx, |this, cx| {
                this.running = false;
                this.notice = Some(match outcome {
                    Ok((done, snapshot)) => {
                        this.snapshot = snapshot;
                        Notice { ok: done.result.ok, text: done.result.message }
                    }
                    Err(error) => Notice { ok: false, text: error.to_string() },
                });
                this.load_actions(resource, cx);
            });
        })
        .detach();
    }
}
