//! The link to the daemon for one terminal: open the stream, then read it on the background executor until it ends,
//! handing every frame back to the window. Part of `terminal.rs`.

use gpui::Context;

use super::Stage;
use crate::api::Incoming;
use crate::workspace::Workspace;

impl Workspace {
    /// Asks the daemon to log in and open the stream, then reads it until it ends.
    pub(crate) fn connect_terminal(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let Some(session) = self.terminal_mut(id) else { return };
        session.stage = Stage::Opening;
        let (shell, run, grid) = (session.shell.id.clone(), session.run, session.grid);
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move {
                    match run {
                        Some(run) => api.open_run_terminal(run, grid.cols, grid.rows),
                        None => api.open_terminal(&shell, grid.cols, grid.rows),
                    }
                })
                .await;
            let mut reader = match opened {
                Ok((reader, writer)) => {
                    let kept = this.update(cx, |this, cx| {
                        let session = this.terminal_mut(id)?;
                        session.writer = Some(writer);
                        session.stage = Stage::Open;
                        cx.notify();
                        Some(())
                    });
                    if !matches!(kept, Ok(Some(()))) {
                        return;
                    }
                    reader
                }
                Err(error) => {
                    let _ = this.update(cx, |this, cx| this.take_output(id, Incoming::Closed(error.to_string()), cx));
                    return;
                }
            };
            loop {
                let (back, incoming) = cx
                    .background_executor()
                    .spawn(async move {
                        let incoming = reader.next();
                        (reader, incoming)
                    })
                    .await;
                reader = back;
                let ended = matches!(incoming, Incoming::Closed(_));
                if this.update(cx, |this, cx| this.take_output(id, incoming, cx)).is_err() || ended {
                    return;
                }
            }
        })
        .detach();
    }

    fn take_output(&mut self, id: u64, incoming: Incoming, cx: &mut Context<Self>) {
        let Some(session) = self.terminal_mut(id) else { return };
        match incoming {
            Incoming::Data(bytes) => session.take(&bytes),
            Incoming::Closed(why) => {
                session.writer = None;
                session.stage = Stage::Ended(why);
            }
        }
        cx.notify();
    }
}
