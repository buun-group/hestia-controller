//! The painted line of a text field: its text or placeholder, the selection, and the caret. Registers the field as the
//! window's input handler while it paints, so typed text goes to the focused field. Also the field's box around it.

use gpui::{
    App, Bounds, Context, CursorStyle, ElementId, ElementInputHandler, Entity, GlobalElementId, Hsla, InspectorElementId, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, ShapedLine, Style, TextAlign, TextRun, UnderlineStyle, Window, div, fill, point,
    prelude::*, px, relative, size,
};

use crate::input::{Backspace, CONTEXT, Copy, Cut, Delete, End, HEIGHT, Home, Left, Paste, Right, SelectAll, SelectLeft, SelectRight, TextInput};
use crate::workspace::theme;

/// The caret's width.
const CARET: f32 = 1.5;

/// The line element of one field.
pub struct Line {
    input: Entity<TextInput>,
    placeholder: Hsla,
    caret: Hsla,
    selection: Hsla,
}

impl Line {
    /// The line of `input`, in these colours from the theme.
    pub fn new(input: Entity<TextInput>, placeholder: Hsla, caret: Hsla, selection: Hsla) -> Self {
        Self { input, placeholder, caret, selection }
    }
}

/// What prepaint shaped, for paint.
pub struct Shaped {
    line: Option<ShapedLine>,
    caret: Option<PaintQuad>,
    selection: Option<PaintQuad>,
    scroll: Pixels,
}

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Shaped;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Shaped {
        let input = self.input.read(cx);
        let style = window.text_style();
        let empty = input.content.is_empty();
        let text = if empty { input.placeholder.to_string() } else { input.display() };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color: if empty { self.placeholder } else { style.color },
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match input.marked.as_ref().filter(|_| !empty) {
            Some(marked) => {
                let (start, end) = (input.to_display(marked.start), input.to_display(marked.end));
                let underline = Some(UnderlineStyle { color: Some(run.color), thickness: px(1.0), wavy: false });
                [TextRun { len: start, ..run.clone() }, TextRun { len: end - start, underline, ..run.clone() }, TextRun { len: text.len() - end, ..run }]
                    .into_iter()
                    .filter(|run| run.len > 0)
                    .collect()
            }
            None => vec![run],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(text.into(), font_size, &runs, None);
        let x = |offset: usize| if empty { px(0.) } else { line.x_for_index(input.to_display(offset)) };
        // Keep the caret in view: scroll left past its right edge, back when it moves before the scrolled start.
        let (at, room) = (x(input.cursor()), bounds.size.width - px(CARET));
        let scroll = if at < input.scroll {
            at
        } else if at - input.scroll > room {
            at - room
        } else {
            input.scroll
        }
        .max(Pixels::ZERO);
        let x = |offset: usize| x(offset) - scroll;
        let (selection, caret) = if input.selected.is_empty() {
            (None, Some(fill(Bounds::new(point(bounds.left() + x(input.cursor()), bounds.top()), size(px(CARET), bounds.size.height)), self.caret)))
        } else {
            let corners = Bounds::from_corners(
                point(bounds.left() + x(input.selected.start), bounds.top()),
                point(bounds.left() + x(input.selected.end), bounds.bottom()),
            );
            (Some(fill(corners, self.selection)), None)
        };
        Shaped { line: Some(line), caret, selection, scroll }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        shaped: &mut Shaped,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.input.clone()), cx);
        if let Some(selection) = shaped.selection.take() {
            window.paint_quad(selection);
        }
        let Some(line) = shaped.line.take() else { return };
        let _ = line.paint(point(bounds.left() - shaped.scroll, bounds.top()), window.line_height(), TextAlign::Left, None, window, cx);
        if focus.is_focused(window)
            && let Some(caret) = shaped.caret.take()
        {
            window.paint_quad(caret);
        }
        let empty = self.input.read(cx).content.is_empty();
        let scroll = shaped.scroll;
        self.input.update(cx, |input, _| {
            input.scroll = scroll;
            input.last_layout = (!empty).then_some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let focused = self.focus.is_focused(window);
        let mut field = div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.selecting = true;
                    let at = this.index_for(event.position);
                    if event.modifiers.shift { this.select_to(at, cx) } else { this.move_to(at, cx) }
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| this.selecting = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| this.selecting = false))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.selecting {
                    this.select_to(this.index_for(event.position), cx);
                }
            }))
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h(px(HEIGHT))
            .px(px(10.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(if focused { theme.text_muted } else { theme.alpha_12 })
            .bg(theme.surface_card)
            .text_color(theme.text_primary)
            .child(Line::new(cx.entity(), theme.text_muted, theme.text_primary, theme.alpha_12));
        macro_rules! bind {
            ($($action:ty),*) => {
                $(field = field.on_action(cx.listener(|this, action: &$action, window, cx| this.on_action(action, window, cx)));)*
            };
        }
        bind!(Backspace, Delete, Left, Right, SelectLeft, SelectRight, SelectAll, Home, End, Paste, Cut, Copy);
        field
    }
}
