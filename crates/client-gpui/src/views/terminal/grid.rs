//! A terminal's grid, painted: the cells read from alacritty into runs of one style, then each run shaped and painted
//! at its own column, so a glyph from a fallback font never pushes the rest of the line out of the grid.

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use gpui::{
    App, BorderStyle, Bounds, Font, FontStyle, FontWeight, Hsla, Pixels, SharedString, Size, StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window,
    fill, font, outline, point, px, size,
};

use crate::terminal::Listener;
use crate::theme::{FONT_MONO, Theme};

/// The terminal's text size.
pub const FONT_SIZE: f32 = 13.0;
/// A line's height, as a multiple of the text size.
const LINE_RATIO: f32 = 1.4;
/// A beam or underline cursor's thickness.
const CURSOR_THIN: f32 = 2.0;
/// An underline's thickness.
const UNDERLINE: f32 = 1.0;
/// The cell flags that change how a run's text is drawn.
const LOOK: Flags = Flags::BOLD.union(Flags::ITALIC).union(Flags::ALL_UNDERLINES).union(Flags::STRIKEOUT);

/// One run of cells that share a style.
#[derive(Debug, Clone, PartialEq)]
struct Run {
    column: usize,
    cells: usize,
    text: String,
    ink: Hsla,
    wash: Option<Hsla>,
    /// Bold, italic, underline and strikeout, as the cell's own flags.
    look: Flags,
}

/// What to paint: each row's runs (a focused block cursor is one of them), and any other cursor's cell and shape.
pub struct Frame {
    rows: Vec<Vec<Run>>,
    cursor: Option<(usize, usize, CursorShape)>,
    cursor_ink: Hsla,
    focused: bool,
}

/// One cell's size, from the mono face.
pub fn cell(window: &Window) -> Size<Pixels> {
    let system = window.text_system();
    let id = system.resolve_font(&font(FONT_MONO));
    let width = system.advance(id, px(FONT_SIZE), 'm').map_or(px(FONT_SIZE * 0.6), |advance| advance.width);
    size(width, px((FONT_SIZE * LINE_RATIO).round()))
}

impl Frame {
    /// Reads what `term` shows now, coloured by `theme`.
    pub fn of(term: &Term<Listener>, theme: &Theme, focused: bool) -> Self {
        let content = term.renderable_content();
        let offset = i32::try_from(content.display_offset).unwrap_or_default();
        let ground = Color::Named(NamedColor::Background);
        let cursor_ink = theme.terminal_colour(Color::Named(NamedColor::Cursor), content.colors);
        let shown = content.mode.contains(TermMode::SHOW_CURSOR) && content.display_offset == 0 && content.cursor.shape != CursorShape::Hidden;
        let block = (shown && focused && content.cursor.shape == CursorShape::Block).then_some(content.cursor.point);
        let mut rows: Vec<Vec<Run>> = vec![Vec::new(); term.grid().screen_lines()];
        for indexed in content.display_iter {
            let flags = indexed.cell.flags;
            if flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            let Some(row) = usize::try_from(indexed.point.line.0 + offset).ok().and_then(|row| rows.get_mut(row)) else { continue };
            let (mut fore, mut back) = (indexed.cell.fg, indexed.cell.bg);
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fore, &mut back);
                if back == ground {
                    back = Color::Named(NamedColor::Foreground);
                }
                if fore == Color::Named(NamedColor::Foreground) {
                    fore = ground;
                }
            }
            let mut ink = theme.terminal_colour(fore, content.colors);
            if flags.contains(Flags::DIM) {
                ink = Theme::terminal_dim(ink);
            }
            let mut wash = (back != ground).then(|| theme.terminal_colour(back, content.colors));
            if flags.contains(Flags::HIDDEN) {
                ink = wash.unwrap_or_else(|| theme.terminal_ground());
            }
            if content.selection.is_some_and(|range| range.contains(indexed.point)) {
                wash = Some(theme.terminal_selection());
            }
            if block == Some(indexed.point) {
                ink = theme.terminal_ground();
                wash = Some(cursor_ink);
            }
            let mut text = indexed.cell.c.to_string();
            if let Some(extra) = indexed.cell.zerowidth() {
                text.extend(extra);
            }
            let cells = if flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
            let column = indexed.point.column.0;
            let run = Run { column, cells, text, ink, wash, look: flags & LOOK };
            match row.last_mut() {
                Some(last) if last.joins(&run) => {
                    last.cells += run.cells;
                    last.text.push_str(&run.text);
                }
                _ => row.push(run),
            }
        }
        let cursor = usize::try_from(content.cursor.point.line.0 + offset)
            .ok()
            .filter(|_| shown && block.is_none())
            .map(|row| (row, content.cursor.point.column.0, content.cursor.shape));
        Self { rows, cursor, cursor_ink, focused }
    }

    /// Paints the frame from the top left of `bounds`, in cells of `cell`.
    pub fn paint(self, bounds: Bounds<Pixels>, cell: Size<Pixels>, window: &mut Window, cx: &mut App) {
        let base = font(FONT_MONO);
        let at = |row: usize, column: usize| {
            // Rows and columns are bounded by the grid's u16 size, so they fit an f32 exactly.
            #[allow(clippy::cast_precision_loss)]
            let (row, column) = (row as f32, column as f32);
            point(bounds.origin.x + cell.width * column, bounds.origin.y + cell.height * row)
        };
        let span = |cells: usize| {
            #[allow(clippy::cast_precision_loss)]
            let cells = cells as f32;
            cell.width * cells
        };
        for (row, runs) in self.rows.iter().enumerate() {
            for run in runs {
                if let Some(wash) = run.wash {
                    window.paint_quad(fill(Bounds::new(at(row, run.column), size(span(run.cells), cell.height)), wash));
                }
            }
        }
        for (row, runs) in self.rows.iter().enumerate() {
            for run in runs.iter().filter(|run| !run.text.trim().is_empty() || run.look.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT)) {
                let face = Font {
                    weight: if run.look.contains(Flags::BOLD) { FontWeight::BOLD } else { FontWeight::NORMAL },
                    style: if run.look.contains(Flags::ITALIC) { FontStyle::Italic } else { FontStyle::Normal },
                    ..base.clone()
                };
                let style = TextRun {
                    len: run.text.len(),
                    font: face,
                    color: run.ink,
                    background_color: None,
                    underline: run.look.intersects(Flags::ALL_UNDERLINES).then_some(UnderlineStyle {
                        thickness: px(UNDERLINE),
                        color: Some(run.ink),
                        wavy: false,
                    }),
                    strikethrough: run.look.contains(Flags::STRIKEOUT).then_some(StrikethroughStyle { thickness: px(UNDERLINE), color: Some(run.ink) }),
                };
                let shaped = window.text_system().shape_line(SharedString::from(run.text.clone()), px(FONT_SIZE), &[style], None);
                let _ = shaped.paint(at(row, run.column), cell.height, TextAlign::Left, None, window, cx);
            }
        }
        if let Some((row, column, shape)) = self.cursor {
            let origin = at(row, column);
            match (shape, self.focused) {
                (CursorShape::Beam, _) => window.paint_quad(fill(Bounds::new(origin, size(px(CURSOR_THIN), cell.height)), self.cursor_ink)),
                (CursorShape::Underline, _) => window.paint_quad(fill(
                    Bounds::new(point(origin.x, origin.y + cell.height - px(CURSOR_THIN)), size(cell.width, px(CURSOR_THIN))),
                    self.cursor_ink,
                )),
                _ => window.paint_quad(outline(Bounds::new(origin, cell), self.cursor_ink, BorderStyle::Solid)),
            }
        }
    }
}

impl Run {
    /// True when `next` carries straight on from this run in the same style. Wide and non-ASCII cells stand alone, so
    /// each lands on its own column whatever font draws it.
    fn joins(&self, next: &Self) -> bool {
        self.column + self.cells == next.column
            && self.text.is_ascii()
            && next.text.is_ascii()
            && next.cells == 1
            && self.cells == self.text.len()
            && (self.ink, self.wash, self.look) == (next.ink, next.wash, next.look)
    }
}
