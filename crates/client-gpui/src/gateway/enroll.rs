//! Connections, Add a machine: asks the daemon for a one-time code and the two install lines that carry it, one for
//! Linux and macOS and one for Windows. The lines hold no key; the code does the rest on the machine.

use gpui::Context;
use hestia_proto::gateway::EnrollCode;

use crate::workspace::Workspace;

/// Add a machine's state.
#[derive(Default)]
pub struct Enroll {
    /// The lines just made.
    pub made: Option<EnrollCode>,
    /// True while the daemon makes them.
    pub busy: bool,
    /// Why the last ask failed.
    pub error: Option<String>,
}

impl Workspace {
    /// Asks the daemon for a new code and its install lines.
    pub fn make_install_line(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.gateway.enroll.busy = true;
        self.gateway.enroll.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { api.gateway_enroll() }).await;
            let _ = this.update(cx, |this, cx| {
                let enroll = &mut this.gateway.enroll;
                enroll.busy = false;
                match made {
                    Ok(made) => enroll.made = Some(made),
                    Err(error) => enroll.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
