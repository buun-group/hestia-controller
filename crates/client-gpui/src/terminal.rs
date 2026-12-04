//! Open terminals, as the window holds them: each an alacritty grid fed by a stream from the daemon, which logged in to
//! the machine with the login's kept secret. The window never holds a key. A terminal connects once its view has
//! measured itself, so the shell starts at the size it is shown at. Reading the stream blocks, so it runs on the
//! background executor; every frame lands back here to be parsed.

use std::sync::{Arc, Mutex, PoisonError};

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::Config;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use gpui::{Bounds, Context, Entity, FocusHandle, Pixels, Size, Window};
use hestia_proto::{QuickCommand, ShellInfo};

use crate::input::TextInput;

use crate::api::TerminalWriter;

mod dock;
mod input;
mod link;
mod monitor;
mod quick;

use crate::workspace::{Selection, Workspace};
pub use monitor::{Install, InstallStage};

/// Lines kept above the screen.
const SCROLLBACK: usize = 10_000;
/// The fewest columns and rows a terminal is given, however small its pane.
const MIN_CELLS: u16 = 2;

/// A terminal's size in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
}

impl Dimensions for Grid {
    fn total_lines(&self) -> usize {
        usize::from(self.rows)
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.rows)
    }

    fn columns(&self) -> usize {
        usize::from(self.cols)
    }
}

/// What the grid asked for while parsing: replies for the shell (such as the cursor's position) and a new title.
#[derive(Default)]
struct Heard {
    replies: Vec<u8>,
    title: Option<String>,
}

/// Collects what the grid asks for; shared with the grid.
#[derive(Clone, Default)]
pub struct Listener(Arc<Mutex<Heard>>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let mut heard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match event {
            Event::PtyWrite(text) => heard.replies.extend_from_slice(text.as_bytes()),
            Event::Title(title) => heard.title = Some(title),
            Event::ResetTitle => heard.title = None,
            _ => {}
        }
    }
}

/// Where a terminal stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// Waiting for its view to measure it.
    Waiting,
    /// The daemon is logging in.
    Opening,
    /// The shell is running.
    Open,
    /// It ended, and why.
    Ended(String),
    /// Terminals are locked: it waits for the reveal code, with why the last one failed.
    Locked(Option<String>),
}

/// One terminal.
pub struct Session {
    /// Its id in this window.
    pub id: u64,
    /// The login it opened; for a session, one made up to name it.
    pub shell: ShellInfo,
    /// The session it attaches to, when it is one rather than a login.
    pub run: Option<i64>,
    /// On a Windows machine, the WSL distribution it opens in place of PowerShell.
    pub wsl: Option<String>,
    /// The grid: screen, scrollback, cursor, modes.
    pub term: Term<Listener>,
    parser: Processor<StdSyncHandler>,
    listener: Listener,
    writer: Option<TerminalWriter>,
    /// Where it stands.
    pub stage: Stage,
    /// Its size.
    pub grid: Grid,
    /// The title the shell set, when it set one.
    pub title: Option<String>,
    /// Where its grid was last laid out, and one cell's size, for turning a click into a cell.
    pub layout: Option<(Bounds<Pixels>, Size<Pixels>)>,
    /// Takes the keyboard while it is shown.
    pub focus: FocusHandle,
    /// The code field while it is locked; emptied once sent, never kept.
    pub code: Option<Entity<TextInput>>,
}

/// Every open terminal.
pub struct Terminals {
    /// Open terminals, oldest first.
    pub sessions: Vec<Session>,
    /// True while the shown terminal fills the window.
    pub full: bool,
    /// The terminal in the panel at the foot of the window, while one is there.
    pub docked: Option<u64>,
    /// True while the panel is folded down to its bar.
    pub collapsed: bool,
    /// The panel's height, as dragged.
    pub height: f32,
    /// True while the panel's top edge is being dragged.
    pub resizing: bool,
    /// The page shown before a terminal took the main pane, to go back to when it moves to the panel.
    pub back: Option<Selection>,
    /// The quick commands, once loaded.
    pub quick: Vec<QuickCommand>,
    /// The terminal whose quick command menu is open.
    pub menu: Option<u64>,
    /// The menu's tab: none for the owner's own commands, else a built-in set in `copy::PRESET_GROUPS`.
    pub group: Option<usize>,
    /// The new quick command form, while open.
    pub form: Option<QuickForm>,
    /// Why the last quick command change failed.
    pub quick_error: Option<String>,
    /// The Install monitoring card, while open over a terminal.
    pub install: Option<Install>,
    next: u64,
}

/// The new quick command form: its name, its line, and the icon chosen.
pub struct QuickForm {
    /// The name the menu shows.
    pub label: Entity<TextInput>,
    /// The line it types.
    pub command: Entity<TextInput>,
    /// The chosen icon, as `icon:<glyph>` or `logo:<brand>`.
    pub icon: Option<String>,
}

impl Session {
    fn new(id: u64, shell: ShellInfo, focus: FocusHandle) -> Self {
        let listener = Listener::default();
        let grid = Grid { cols: 80, rows: 24 };
        let config = Config { scrolling_history: SCROLLBACK, ..Config::default() };
        let term = Term::new(config, &grid, listener.clone());
        Self {
            id,
            shell,
            run: None,
            wsl: None,
            term,
            parser: Processor::new(),
            listener,
            writer: None,
            stage: Stage::Waiting,
            grid,
            title: None,
            layout: None,
            focus,
            code: None,
        }
    }

    pub(crate) fn send(&mut self, bytes: &[u8]) {
        if let Some(writer) = &mut self.writer
            && writer.send(bytes).is_err()
        {
            self.writer = None;
            self.stage = Stage::Ended(crate::copy::TERMINAL_LOST.to_owned());
        }
    }

    /// Parses what the shell printed, then answers what the grid asked for.
    fn take(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        let (replies, title) = {
            let mut heard = self.listener.0.lock().unwrap_or_else(PoisonError::into_inner);
            (std::mem::take(&mut heard.replies), heard.title.clone())
        };
        self.title = title;
        if !replies.is_empty() {
            self.send(&replies);
        }
    }
}

impl Workspace {
    /// Opens a terminal on `shell`, or shows the one already open on it.
    pub fn open_terminal(&mut self, shell: ShellInfo, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tab(shell, None, None, window, cx);
    }

    /// Opens a terminal on `shell`'s Windows machine straight into WSL distribution `distro`, or shows the one open.
    pub fn open_wsl_terminal(&mut self, shell: ShellInfo, distro: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tab(shell, None, Some(distro), window, cx);
    }

    /// Opens a terminal attached to session `run`, named by `shell`, or shows the one already open on it.
    pub fn open_run_terminal(&mut self, shell: ShellInfo, run: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tab(shell, Some(run), None, window, cx);
    }

    fn open_tab(&mut self, shell: ShellInfo, run: Option<i64>, wsl: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let live =
            self.terminals.sessions.iter().find(|session| session.shell.id == shell.id && session.wsl == wsl && !matches!(session.stage, Stage::Ended(_)));
        let id = if let Some(session) = live {
            session.id
        } else {
            self.terminals.next += 1;
            let id = self.terminals.next;
            let mut session = Session::new(id, shell, cx.focus_handle());
            session.run = run;
            session.wsl = wsl;
            self.terminals.sessions.push(session);
            id
        };
        self.show_terminal(id, window, cx);
    }

    /// Shows terminal `id` and gives it the keyboard.
    pub fn show_terminal(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.selection, Selection::Terminal(_)) {
            self.terminals.back = Some(self.selection.clone());
        }
        if self.terminals.docked == Some(id) {
            self.terminals.docked = None;
        }
        self.selection = Selection::Terminal(id);
        self.notice = None;
        if let Some(session) = self.terminal(id) {
            window.focus(&session.focus, cx);
        }
        cx.notify();
    }

    /// Terminal `id`.
    pub fn terminal(&self, id: u64) -> Option<&Session> {
        self.terminals.sessions.iter().find(|session| session.id == id)
    }

    pub(crate) fn terminal_mut(&mut self, id: u64) -> Option<&mut Session> {
        self.terminals.sessions.iter_mut().find(|session| session.id == id)
    }

    /// The view laid terminal `id` out in `bounds`, with cells of `cell`: resizes it, and connects it the first time.
    pub fn size_terminal(&mut self, id: u64, bounds: Bounds<Pixels>, cell: Size<Pixels>, cx: &mut Context<Self>) {
        let Some(session) = self.terminal_mut(id) else { return };
        session.layout = Some((bounds, cell));
        if matches!(session.stage, Stage::Locked(_)) {
            return;
        }
        let fit = |length: Pixels, step: Pixels| {
            let cells = (f32::from(length) / f32::from(step).max(1.0)).floor().clamp(f32::from(MIN_CELLS), f32::from(u16::MAX));
            // Clamped to a u16's range just above, so the cast cannot truncate or wrap.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let cells = cells as u16;
            cells
        };
        let grid = Grid { cols: fit(bounds.size.width, cell.width), rows: fit(bounds.size.height, cell.height) };
        if session.grid == grid && session.stage != Stage::Waiting {
            return;
        }
        session.grid = grid;
        session.term.resize(grid);
        if let Some(writer) = &mut session.writer {
            let _ = writer.resize(grid.cols, grid.rows);
        }
        if session.stage == Stage::Waiting {
            self.connect_terminal(id, None, cx);
        }
        cx.notify();
    }

    /// Opens the same login again in terminal `id`, keeping what it showed.
    pub fn reconnect_terminal(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(session) = self.terminal_mut(id)
            && matches!(session.stage, Stage::Ended(_))
        {
            session.stage = Stage::Waiting;
            self.connect_terminal(id, None, cx);
        }
    }

    /// Closes terminal `id`, hanging up.
    pub fn close_terminal(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.terminal(id)
            && let Some(writer) = &session.writer
        {
            writer.close();
        }
        self.terminals.sessions.retain(|session| session.id != id);
        if self.terminals.docked == Some(id) {
            self.terminals.docked = None;
        }
        if self.terminals.menu == Some(id) {
            self.terminals.menu = None;
        }
        if self.selection == Selection::Terminal(id) {
            self.leave_full_screen(window);
            self.selection = Selection::Overview;
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Fills the window, and the screen, with the shown terminal; or gives them back.
    pub fn toggle_terminal_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.terminals.full = !self.terminals.full;
        if self.terminals.full != window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        if let Selection::Terminal(id) = self.selection
            && let Some(session) = self.terminal(id)
        {
            window.focus(&session.focus, cx);
        }
        cx.notify();
    }

    fn leave_full_screen(&mut self, window: &mut Window) {
        if self.terminals.full {
            self.terminals.full = false;
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
        }
    }
}
