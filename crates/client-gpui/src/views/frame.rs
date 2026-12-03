//! The window's frame where the app draws its own decorations (Linux, Windows): rounded corners as buun-mail's
//! `--window-radius`, a soft shadow around them, edges that resize the window, and the paper grain over the panes so
//! the surfaces read as paper rather than flat colour. Maximised or tiled, the corners go square and the shadow goes.
//! Built after GPUI's `window_shadow` example.

use gpui::{
    AnyElement, BoxShadow, CursorStyle, Decorations, IntoElement, MouseButton, ObjectFit, ParentElement, Pixels, ResizeEdge, Styled, Tiling, Window, div, img,
    point, prelude::*, px, transparent_black,
};

use crate::assets::GRAIN;
use crate::theme::Theme;

/// The corners' radius, as `--window-radius`.
pub const WINDOW_RADIUS: f32 = 12.0;
/// The band around the window that holds its shadow and resizes it.
const SHADOW: f32 = 10.0;
/// How far the resize grips reach inside the window's edge. Some compositors (`WSLg` among them) crop the transparent
/// shadow band away, so the grips must also catch a drag on the window's own edge.
const GRIP: f32 = 6.0;
/// A corner grip's side, larger than an edge so a diagonal drag is easy to land.
const CORNER: f32 = 16.0;
/// The grain tile's size, as buun-mail's `200px 200px`.
const GRAIN_TILE: f32 = 200.0;

/// Which corners are rounded: none at an edge that is tiled, none when maximised or decorated by the system.
// One flag per corner reads plainer than a bit set, and there are only ever four.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Corners {
    /// Top left.
    pub top_left: bool,
    /// Top right.
    pub top_right: bool,
    /// Bottom left.
    pub bottom_left: bool,
    /// Bottom right.
    pub bottom_right: bool,
}

impl Corners {
    /// The corners for the window as it is now.
    pub fn of(window: &Window) -> Self {
        match window.window_decorations() {
            Decorations::Client { tiling } if !window.is_maximized() => Self::for_tiling(tiling),
            _ => Self::default(),
        }
    }

    fn for_tiling(tiling: Tiling) -> Self {
        Self {
            top_left: !(tiling.top || tiling.left),
            top_right: !(tiling.top || tiling.right),
            bottom_left: !(tiling.bottom || tiling.left),
            bottom_right: !(tiling.bottom || tiling.right),
        }
    }

    /// Rounds `element`'s corners that are rounded here and that `which` asks for.
    pub fn round<E: Styled + gpui::prelude::FluentBuilder>(self, element: E, which: Self) -> E {
        let radius = px(WINDOW_RADIUS);
        element
            .when(self.top_left && which.top_left, |element| element.rounded_tl(radius))
            .when(self.top_right && which.top_right, |element| element.rounded_tr(radius))
            .when(self.bottom_left && which.bottom_left, |element| element.rounded_bl(radius))
            .when(self.bottom_right && which.bottom_right, |element| element.rounded_br(radius))
    }

    /// All four, to ask `round` for every corner.
    pub const ALL: Self = Self { top_left: true, top_right: true, bottom_left: true, bottom_right: true };
    /// The top two, for the title bar.
    pub const TOP: Self = Self { top_left: true, top_right: true, bottom_left: false, bottom_right: false };
    /// Bottom left, for the sidebar.
    pub const BOTTOM_LEFT: Self = Self { top_left: false, top_right: false, bottom_left: true, bottom_right: false };
    /// Bottom right, for the main pane.
    pub const BOTTOM_RIGHT: Self = Self { top_left: false, top_right: false, bottom_left: false, bottom_right: true };
}

/// How far the window's content sits in from its edges, for anything placed against the viewport.
pub fn inset(window: &Window) -> Pixels {
    match window.window_decorations() {
        Decorations::Client { tiling } if !tiling.is_tiled() && !window.is_maximized() => px(SHADOW),
        _ => px(0.0),
    }
}

/// The window: `content` inside the frame, with the grain over it.
pub fn render(content: impl IntoElement, theme: &Theme, window: &mut Window) -> AnyElement {
    let corners = Corners::of(window);
    let Decorations::Client { tiling } = window.window_decorations() else {
        return div().relative().size_full().child(content).child(grain(theme, window, corners)).into_any_element();
    };
    let floating = !tiling.is_tiled() && !window.is_maximized();
    let shadow = if floating { SHADOW } else { 0.0 };
    window.set_client_inset(px(shadow));

    let inner = corners
        .round(div().relative().size_full().overflow_hidden().cursor(CursorStyle::Arrow), Corners::ALL)
        .when(floating, |inner| inner.shadow(window_shadow(theme)))
        .child(content)
        .child(grain(theme, window, corners));

    div()
        .id("window-frame")
        .size_full()
        .bg(transparent_black())
        .when(floating, |frame| frame.p(px(shadow)))
        .child(inner)
        .when(floating, |frame| frame.child(grips(shadow + GRIP)))
        .into_any_element()
}

/// The paper grain: the tile repeated across the window, stretched a little so whole tiles meet every edge and the
/// corner tiles can round with the window. Images take no clicks, so it never gets in the way.
fn grain(theme: &Theme, window: &Window, corners: Corners) -> impl IntoElement {
    let size = window.viewport_size();
    let edge = inset(window) * 2.0;
    let (width, height) = (f32::from(size.width - edge).max(1.0), f32::from(size.height - edge).max(1.0));
    let (columns, rows) = (tiles(width), tiles(height));
    let (tile_w, tile_h) = (width / f32::from(columns), height / f32::from(rows));
    // Each tile edge sits on a whole device pixel, and each tile reaches the next one's edge, so no seam shows at 125%
    // or 150% display scaling, where a fractional edge left a faint line down the window.
    let scale = window.scale_factor();
    let snap = |at: f32| (at * scale).round() / scale;
    let source = if theme.dark { GRAIN.1 } else { GRAIN.0 };
    let mut layer = div().absolute().inset_0();
    for row in 0..rows {
        for column in 0..columns {
            let at = Corners {
                top_left: row == 0 && column == 0,
                top_right: row == 0 && column + 1 == columns,
                bottom_left: row + 1 == rows && column == 0,
                bottom_right: row + 1 == rows && column + 1 == columns,
            };
            let (left, top) = (snap(f32::from(column) * tile_w), snap(f32::from(row) * tile_h));
            let (right, bottom) = (snap(f32::from(column + 1) * tile_w), snap(f32::from(row + 1) * tile_h));
            let tile = img(source).object_fit(ObjectFit::Fill).absolute().left(px(left)).top(px(top)).w(px(right - left)).h(px(bottom - top));
            layer = layer.child(corners.round(tile, at));
        }
    }
    layer
}

/// How many tiles cover `length`.
fn tiles(length: f32) -> u16 {
    let count = (length / GRAIN_TILE).ceil().max(1.0);
    // The window is never wider than a few thousand tiles, so the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = count.min(f32::from(u16::MAX)) as u16;
    count
}

/// The shadow around a floating window.
fn window_shadow(theme: &Theme) -> Vec<BoxShadow> {
    vec![BoxShadow { color: theme.window_shadow, offset: point(px(0.0), px(2.0)), blur_radius: px(SHADOW / 1.5), spread_radius: px(0.0), inset: false }]
}

/// The resize grips, over everything: a strip `reach` deep along each edge and a square at each corner, each with its
/// cursor, starting the system's resize when pressed.
fn grips(reach: f32) -> impl IntoElement {
    let corner = reach.max(CORNER);
    let grip = |edge: ResizeEdge| {
        let cursor = match edge {
            ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
            ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
            ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
            ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
        };
        div().id(format!("grip-{edge:?}")).absolute().cursor(cursor).on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.start_window_resize(edge);
        })
    };
    let (reach, corner) = (px(reach), px(corner));
    div()
        .absolute()
        .inset_0()
        .child(grip(ResizeEdge::Top).top_0().left(corner).right(corner).h(reach))
        .child(grip(ResizeEdge::Bottom).bottom_0().left(corner).right(corner).h(reach))
        .child(grip(ResizeEdge::Left).left_0().top(corner).bottom(corner).w(reach))
        .child(grip(ResizeEdge::Right).right_0().top(corner).bottom(corner).w(reach))
        .child(grip(ResizeEdge::TopLeft).top_0().left_0().size(corner))
        .child(grip(ResizeEdge::TopRight).top_0().right_0().size(corner))
        .child(grip(ResizeEdge::BottomLeft).bottom_0().left_0().size(corner))
        .child(grip(ResizeEdge::BottomRight).bottom_0().right_0().size(corner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_edges_lose_their_corners() {
        let corners = Corners::for_tiling(Tiling { top: false, left: true, right: false, bottom: false });
        assert_eq!(corners, Corners { top_left: false, top_right: true, bottom_left: false, bottom_right: true });
    }

    #[test]
    fn tiles_cover_the_window() {
        assert_eq!(tiles(1.0), 1);
        assert_eq!(tiles(200.0), 1);
        assert_eq!(tiles(1260.0), 7);
    }
}
