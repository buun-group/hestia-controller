//! Sign in with GitHub for compute agents: asks the daemon to start GitHub's device flow, opens GitHub's page with the
//! code already on the clipboard, and watches until the owner approves there. The token stays on the daemon; the window
//! only ever sees the code, the login and the organisations.

use std::time::Duration;

use gpui::Context;
use hestia_proto::GithubLink;

use crate::copy;
use crate::updater::Toast;
use crate::workspace::Workspace;

/// How often the window asks whether the owner approved on GitHub.
const POLL: Duration = Duration::from_secs(3);

impl Workspace {
    /// Starts signing in: the daemon asks GitHub for a code, which goes on the clipboard while GitHub's page opens.
    pub fn github_sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let started = cx.background_executor().spawn(async move { api.start_github() }).await;
            let _ = this.update(cx, |this, cx| {
                match started {
                    Ok(link) => {
                        if let Some(code) = &link.waiting {
                            crate::web::open(&code.verification_uri, cx);
                            this.copy_text(code.user_code.clone(), cx);
                        }
                        this.fleet.problem = None;
                        this.set_github(link, cx);
                        this.follow_github(cx);
                    }
                    Err(error) => this.fleet.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Signs out, or stops a sign-in waiting: the daemon forgets the token and the account.
    pub fn github_sign_out(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let ended = cx.background_executor().spawn(async move { api.sign_out_github() }).await;
            let _ = this.update(cx, |this, cx| {
                match ended {
                    Ok(link) => this.set_github(link, cx),
                    Err(error) => this.fleet.problem = Some(error.to_string()),
                }
                this.load_fleet(cx);
            });
        })
        .detach();
    }

    /// Asks every [`POLL`] where a waiting sign-in stands, until it ends; then reloads the section. One watch at a time.
    pub fn follow_github(&mut self, cx: &mut Context<Self>) {
        if self.fleet.watching {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.fleet.watching = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let asker = api.clone();
                let link = cx.background_executor().spawn(async move { asker.github_link() }).await;
                let more = this.update(cx, |this, cx| {
                    let more = match link {
                        Ok(link) => {
                            let waiting = link.waiting.is_some();
                            let signed_in = link.account.is_some();
                            this.set_github(link, cx);
                            if !waiting && signed_in {
                                this.toast(Toast { text: copy::FLEET_GITHUB_DONE.to_owned(), detail: None, ok: true }, cx);
                            }
                            waiting
                        }
                        Err(error) => {
                            this.fleet.problem = Some(error.to_string());
                            false
                        }
                    };
                    if !more {
                        this.fleet.watching = false;
                        this.load_fleet(cx);
                    }
                    more
                });
                if !more.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    fn set_github(&mut self, link: GithubLink, cx: &mut Context<Self>) {
        if let Some(loaded) = &mut self.fleet.loaded {
            loaded.github = Some(link);
        }
        cx.notify();
    }
}
