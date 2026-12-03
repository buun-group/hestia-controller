//! Input to an open terminal: keys, paste, copy, scrolling and selecting. Part of `terminal.rs`.

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection as Range, SelectionType};
use alacritty_terminal::term::TermMode;
use gpui::{ClipboardItem, Context};

use crate::workspace::Workspace;

/// A place in the window, in pixels.
type Spot = gpui::Point<gpui::Pixels>;

/// Bracketed paste's start and end, so a shell knows pasted text from typed.
const PASTE: (&str, &str) = ("\x1b[200~", "\x1b[201~");

impl Workspace {
    /// Sends keys to terminal `id`, scrolling it back to the bottom.
    pub fn terminal_keys(&mut self, id: u64, bytes: &[u8], cx: &mut Context<Self>) {
        let Some(session) = self.terminal_mut(id) else { return };
        session.term.scroll_display(Scroll::Bottom);
        session.term.selection = None;
        session.send(bytes);
        cx.notify();
    }

    /// Pastes `text`, bracketed when the shell asked for that, so it is not run line by line as typed.
    pub fn terminal_paste(&mut self, id: u64, text: &str, cx: &mut Context<Self>) {
        let Some(session) = self.terminal(id) else { return };
        let clean = text.replace('\x1b', "").replace("\r\n", "\r").replace('\n', "\r");
        let bytes = if session.term.mode().contains(TermMode::BRACKETED_PASTE) { format!("{}{clean}{}", PASTE.0, PASTE.1) } else { clean };
        self.terminal_keys(id, bytes.as_bytes(), cx);
    }

    /// Copies terminal `id`'s selection.
    pub fn terminal_copy(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(text) = self.terminal(id).and_then(|session| session.term.selection_to_string()).filter(|text| !text.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Scrolls terminal `id` by `lines` (up is positive); in a full-screen program it sends arrows instead.
    pub fn terminal_scroll(&mut self, id: u64, lines: i32, cx: &mut Context<Self>) {
        let Some(session) = self.terminal_mut(id) else { return };
        let mode = *session.term.mode();
        if mode.contains(TermMode::ALT_SCREEN) && mode.contains(TermMode::ALTERNATE_SCROLL) {
            let key = match (lines > 0, mode.contains(TermMode::APP_CURSOR)) {
                (true, true) => "\x1bOA",
                (true, false) => "\x1b[A",
                (false, true) => "\x1bOB",
                (false, false) => "\x1b[B",
            };
            session.send(key.repeat(lines.unsigned_abs() as usize).as_bytes());
        } else {
            session.term.scroll_display(Scroll::Delta(lines));
        }
        cx.notify();
    }

    /// Starts a selection at `point`, or carries it on to `point` when `extend`.
    pub fn terminal_select(&mut self, id: u64, point: Point, side: Side, extend: bool, cx: &mut Context<Self>) {
        let Some(session) = self.terminal_mut(id) else { return };
        match (&mut session.term.selection, extend) {
            (Some(range), true) => range.update(point, side),
            _ => session.term.selection = Some(Range::new(SelectionType::Simple, point, side)),
        }
        cx.notify();
    }

    /// The cell under `position` in terminal `id`, and which half of it, from where the grid was last laid out.
    pub fn terminal_point(&self, id: u64, position: Spot) -> Option<(Point, Side)> {
        let session = self.terminal(id)?;
        let (bounds, cell) = session.layout?;
        let x = f32::from(position.x - bounds.origin.x) / f32::from(cell.width).max(1.0);
        let y = f32::from(position.y - bounds.origin.y) / f32::from(cell.height).max(1.0);
        let last = |count: u16| f32::from(count.saturating_sub(1));
        // Clamped to the grid just above, so neither cast can wrap or truncate.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (column, row) = (x.clamp(0.0, last(session.grid.cols)) as usize, y.clamp(0.0, last(session.grid.rows)) as i32);
        let offset = i32::try_from(session.term.grid().display_offset()).unwrap_or_default();
        let side = if x.fract() > 0.5 { Side::Right } else { Side::Left };
        Some((Point::new(Line(row - offset), Column(column)), side))
    }
}
