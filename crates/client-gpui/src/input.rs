//! A one-line text field, built on GPUI's input handler so typing, IME, selection and the clipboard work as the
//! platform expects. A masked field shows dots and refuses copy and cut, for keys and passwords. The line itself is
//! painted, and its box drawn, by `line.rs`.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, EntityInputHandler, FocusHandle, Focusable, KeyBinding, Pixels, Point, ShapedLine, SharedString, UTF16Selection,
    Window, actions,
};

actions!(text_input, [Backspace, Delete, Left, Right, SelectLeft, SelectRight, SelectAll, Home, End, Paste, Cut, Copy]);

/// The key context the field's bindings apply in.
pub(crate) const CONTEXT: &str = "TextInput";
/// Select all, paste, cut and copy: with Cmd on macOS, Ctrl elsewhere.
const CLIPBOARD_KEYS: [&str; 4] = if cfg!(target_os = "macos") { ["cmd-a", "cmd-v", "cmd-x", "cmd-c"] } else { ["ctrl-a", "ctrl-v", "ctrl-x", "ctrl-c"] };
/// The glyph a masked field shows for each character.
pub const MASK: char = '\u{2022}';
/// The field's height.
pub(crate) const HEIGHT: f32 = 34.0;
/// A compact field's height, to sit in a sidebar row.
const COMPACT_HEIGHT: f32 = 24.0;

/// Binds the field's keys, once at startup.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some(CONTEXT)),
        KeyBinding::new("delete", Delete, Some(CONTEXT)),
        KeyBinding::new("left", Left, Some(CONTEXT)),
        KeyBinding::new("right", Right, Some(CONTEXT)),
        KeyBinding::new("shift-left", SelectLeft, Some(CONTEXT)),
        KeyBinding::new("shift-right", SelectRight, Some(CONTEXT)),
        KeyBinding::new("home", Home, Some(CONTEXT)),
        KeyBinding::new("end", End, Some(CONTEXT)),
        KeyBinding::new(CLIPBOARD_KEYS[0], SelectAll, Some(CONTEXT)),
        KeyBinding::new(CLIPBOARD_KEYS[1], Paste, Some(CONTEXT)),
        KeyBinding::new(CLIPBOARD_KEYS[2], Cut, Some(CONTEXT)),
        KeyBinding::new(CLIPBOARD_KEYS[3], Copy, Some(CONTEXT)),
    ]);
}

/// One text field.
pub struct TextInput {
    pub(crate) focus: FocusHandle,
    pub(crate) content: String,
    pub(crate) placeholder: SharedString,
    pub(crate) masked: bool,
    pub(crate) selected: Range<usize>,
    reversed: bool,
    pub(crate) marked: Option<Range<usize>>,
    pub(crate) last_layout: Option<ShapedLine>,
    pub(crate) last_bounds: Option<Bounds<Pixels>>,
    pub(crate) selecting: bool,
    /// How far the text is scrolled left so the caret stays in view in a long value.
    pub(crate) scroll: Pixels,
    /// The field's height: [`HEIGHT`], or less for a compact one.
    pub(crate) height: f32,
}

impl TextInput {
    /// An empty field showing `placeholder`; `masked` for a secret.
    pub fn new(placeholder: impl Into<SharedString>, masked: bool, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            content: String::new(),
            placeholder: placeholder.into(),
            masked,
            selected: 0..0,
            reversed: false,
            marked: None,
            last_layout: None,
            last_bounds: None,
            selecting: false,
            scroll: Pixels::ZERO,
            height: HEIGHT,
        }
    }

    /// What the field holds.
    pub fn text(&self) -> &str {
        &self.content
    }

    /// A field holding `text` already, such as a value read from the inventory.
    #[must_use]
    pub fn with_text(mut self, text: &str) -> Self {
        text.clone_into(&mut self.content);
        self.selected = self.content.len()..self.content.len();
        self
    }

    /// A shorter field, to edit a name in place in a sidebar row.
    #[must_use]
    pub fn compact(mut self) -> Self {
        self.height = COMPACT_HEIGHT;
        self
    }

    /// Selects everything, so typing replaces it.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selected = 0..self.content.len();
        cx.notify();
    }

    /// Replaces what the field holds, such as with a choice from a list beside it.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        text.clone_into(&mut self.content);
        self.selected = self.content.len()..self.content.len();
        self.marked = None;
        self.last_layout = None;
        cx.notify();
    }

    /// Empties the field, so a secret leaves the window's memory as soon as the daemon has it.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.content.clear();
        self.selected = 0..0;
        self.marked = None;
        self.last_layout = None;
        cx.notify();
    }

    /// The text to paint: the content, or one dot per character when masked.
    pub(crate) fn display(&self) -> String {
        if self.masked { self.content.chars().map(|_| MASK).collect() } else { self.content.clone() }
    }

    /// A content offset as an offset into [`Self::display`].
    pub(crate) fn to_display(&self, offset: usize) -> usize {
        if self.masked { self.content.get(..offset).map_or(0, |head| head.chars().count() * MASK.len_utf8()) } else { offset }
    }

    fn content_offset(&self, offset: usize) -> usize {
        if !self.masked {
            return offset;
        }
        let chars = offset / MASK.len_utf8();
        self.content.char_indices().nth(chars).map_or(self.content.len(), |(index, _)| index)
    }

    pub(crate) fn cursor(&self) -> usize {
        if self.reversed { self.selected.start } else { self.selected.end }
    }

    fn previous(&self, offset: usize) -> usize {
        self.content.get(..offset).and_then(|head| head.char_indices().next_back()).map_or(0, |(index, _)| index)
    }

    fn next(&self, offset: usize) -> usize {
        self.content.get(offset..).and_then(|tail| tail.chars().next()).map_or(self.content.len(), |c| offset + c.len_utf8())
    }

    pub(crate) fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        cx.notify();
    }

    pub(crate) fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        cx.notify();
    }

    pub(crate) fn index_for(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref()) else { return 0 };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        self.content_offset(line.closest_index_for_x(position.x - bounds.left() + self.scroll))
    }

    fn utf16_to(&self, offset: usize) -> usize {
        self.content
            .chars()
            .scan(0, |utf16, c| Some((std::mem::replace(utf16, *utf16 + c.len_utf16()), c)))
            .take_while(|(utf16, _)| *utf16 < offset)
            .map(|(_, c)| c.len_utf8())
            .sum()
    }

    fn to_utf16(&self, offset: usize) -> usize {
        self.content.get(..offset).map_or(0, |head| head.encode_utf16().count())
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.utf16_to(range.start)..self.utf16_to(range.end)
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    fn splice(&mut self, range: Range<usize>, text: &str) {
        let (Some(head), Some(tail)) = (self.content.get(..range.start), self.content.get(range.end..)) else { return };
        self.content = format!("{head}{text}{tail}");
    }

    pub(crate) fn on_action(&mut self, action: &dyn gpui::Action, window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.cursor();
        let any = action.as_any();
        if any.is::<Left>() {
            self.move_to(if self.selected.is_empty() { self.previous(cursor) } else { self.selected.start }, cx);
        } else if any.is::<Right>() {
            self.move_to(if self.selected.is_empty() { self.next(cursor) } else { self.selected.end }, cx);
        } else if any.is::<SelectLeft>() {
            self.select_to(self.previous(cursor), cx);
        } else if any.is::<SelectRight>() {
            self.select_to(self.next(cursor), cx);
        } else if any.is::<SelectAll>() {
            self.move_to(0, cx);
            self.select_to(self.content.len(), cx);
        } else if any.is::<Home>() {
            self.move_to(0, cx);
        } else if any.is::<End>() {
            self.move_to(self.content.len(), cx);
        } else if any.is::<Backspace>() || any.is::<Delete>() {
            if self.selected.is_empty() {
                let to = if any.is::<Backspace>() { self.previous(cursor) } else { self.next(cursor) };
                self.select_to(to, cx);
            }
            self.replace_text_in_range(None, "", window, cx);
        } else if any.is::<Paste>() {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.replace_text_in_range(None, text.trim().replace('\n', " ").as_str(), window, cx);
            }
        } else if (any.is::<Copy>() || any.is::<Cut>()) && !self.masked && !self.selected.is_empty() {
            let chosen = self.content.get(self.selected.clone()).unwrap_or_default().to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(chosen));
            if any.is::<Cut>() {
                self.replace_text_in_range(None, "", window, cx);
            }
        }
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(&mut self, range: Range<usize>, actual: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let range = self.range_from_utf16(&range);
        actual.replace(self.range_to_utf16(&range));
        self.content.get(range).map(str::to_owned)
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selected), reversed: self.reversed })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        let range = range.as_ref().map(|range| self.range_from_utf16(range)).or_else(|| self.marked.clone()).unwrap_or_else(|| self.selected.clone());
        self.splice(range.clone(), text);
        self.selected = range.start + text.len()..range.start + text.len();
        self.marked = None;
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.as_ref().map(|range| self.range_from_utf16(range)).or_else(|| self.marked.clone()).unwrap_or_else(|| self.selected.clone());
        self.splice(range.clone(), text);
        self.marked = (!text.is_empty()).then(|| range.start..range.start + text.len());
        self.selected = selected.map_or(range.start + text.len()..range.start + text.len(), |picked| {
            let start = self.to_utf16(range.start);
            self.range_from_utf16(&(start + picked.start..start + picked.end))
        });
        cx.notify();
    }

    fn bounds_for_range(&mut self, range: Range<usize>, bounds: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let layout = self.last_layout.as_ref()?;
        let range = self.range_from_utf16(&range);
        let (start, end) = (layout.x_for_index(self.to_display(range.start)), layout.x_for_index(self.to_display(range.end)));
        let left = bounds.left() - self.scroll;
        Some(Bounds::from_corners(gpui::point(left + start, bounds.top()), gpui::point(left + end, bounds.bottom())))
    }

    fn character_index_for_point(&mut self, point: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let local = self.last_bounds?.localize(&point)?;
        let index = self.content_offset(self.last_layout.as_ref()?.closest_index_for_x(local.x + self.scroll));
        Some(self.to_utf16(index))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
