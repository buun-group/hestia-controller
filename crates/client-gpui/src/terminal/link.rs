//! The link to the daemon for one terminal: open the stream, then read it on the background executor until it ends,
//! handing every frame back to the window. Part of `terminal.rs`.

use gpui::{AppContext, Context};

use super::Stage;
use crate::api::{ClientError, Incoming};
use crate::input::TextInput;
use crate::workspace::Workspace;

impl Workspace {
    /// Asks the daemon to log in and open the stream, then reads it until it ends.
    pub(crate) fn connect_terminal(&mut self, id: u64, code: Option<String>, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let Some(session) = self.terminal_mut(id) else { return };
        session.stage = Stage::Opening;
        let (shell, run, grid, wsl) = (session.shell.id.clone(), session.run, session.grid, session.wsl.clone());
        let asked = code.is_some();
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move {
                    match run {
                        Some(run) => api.open_run_terminal(run, grid.cols, grid.rows, code.as_deref()),
                        None => api.open_terminal(&shell, grid.cols, grid.rows, code.as_deref(), wsl.as_deref()),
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
                Err(ClientError::Locked(why)) => {
                    let _ = this.update(cx, |this, cx| this.lock_terminal(id, asked.then_some(why), cx));
                    return;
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

    /// Terminals are locked: terminal `id` asks for the code, saying why the last one failed when one was sent.
    fn lock_terminal(&mut self, id: u64, why: Option<String>, cx: &mut Context<Self>) {
        let field =
            self.terminal(id).and_then(|session| session.code.clone()).unwrap_or_else(|| cx.new(|cx| TextInput::new(crate::copy::ENTER_CODE, true, cx)));
        let Some(session) = self.terminal_mut(id) else { return };
        session.code = Some(field);
        session.stage = Stage::Locked(why);
        cx.notify();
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
