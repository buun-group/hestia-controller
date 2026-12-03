//! The Hestia mark, still and in motion: two halves of one module, stacked in one box, which part and meet, slide past
//! each other or swap. The same moves as the SVG files in `assets/brand/motion`, drawn by `tools/brand/motion.mjs`;
//! keep the keyframes here in step with that file.
//!
//! The startup loader has its own move, `intro`: the halves arrive from either side, then breathe.
//!
//! With Reduce motion on in Settings, every move holds still on its resting frame.
//!
//! The logo is the mark standing in for the H, then "estia" in Sora `SemiBold`: `lockup` sets the two side by side.

use std::time::Duration;

use gpui::{Animation, AnimationExt, AnyElement, Div, ElementId, Hsla, IntoElement, ParentElement, Styled, div, img, px, svg};

use crate::assets::{MARK, WORDMARK};

/// The grid the mark's halves are drawn on, as `GRID` in `tools/brand/geometry.mjs`.
const GRID: f32 = 32.0;
/// The block's top and height on the grid: Updating clips the halves to it, so a half leaves through the top edge.
const BLOCK: (f32, f32) = (5.0, 22.0);
/// The block's margin on each side of the grid.
const MARGIN: f32 = 5.0;
/// The wordmark's width over its height, from the viewBox of `assets/brand/wordmark.svg` (a test holds them equal).
const WORD_ASPECT: f32 = 231.95 / 106.18;
/// The gap between the block and "estia", in grid units: `LOCKUP_GAP` (0.1 of the capital height) times the block's 22.
const WORD_GAP: f32 = 2.2;

/// The mark's moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// The halves slide past each other. A refresh.
    Refreshing,
    /// The right half lifts out and a new one seats from below. An update, or an action running.
    Updating,
}

/// A keyframe: a time from 0 to 1 and a value.
type Key = (f32, f32);

/// Where one half sits: its offset on the grid and its opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Across, in grid units.
    pub x: f32,
    /// Down, in grid units.
    pub y: f32,
    /// From 0 to 1.
    pub opacity: f32,
}

impl Place {
    /// At rest.
    pub const REST: Self = Self { x: 0.0, y: 0.0, opacity: 1.0 };

    /// Both halves at this place.
    #[must_use]
    pub const fn pair(self) -> (Self, Self) {
        (self, self)
    }
}

const REFRESHING_Y: &[Key] = &[(0.0, 0.0), (0.25, -2.4), (0.75, 2.4), (1.0, 0.0)];
const UPDATING_LEFT_Y: &[Key] = &[(0.0, 0.0), (0.2, 0.0), (0.35, 0.8), (0.7, 0.0), (0.8, -0.6), (1.0, 0.0)];
const UPDATING_RIGHT_Y: &[Key] = &[(0.0, 0.0), (0.15, 0.0), (0.42, -23.0), (0.43, 23.0), (0.75, 0.0), (1.0, 0.0)];
const UPDATING_RIGHT_OPACITY: &[Key] = &[(0.0, 1.0), (0.15, 1.0), (0.42, 0.0), (0.43, 0.0), (0.75, 1.0), (1.0, 1.0)];

/// The startup mark's arrival: the halves come in from wide apart, a touch past their seat, and settle.
const INTRO: Duration = Duration::from_millis(1100);
/// One breath of the startup mark once it has arrived.
const BREATH: Duration = Duration::from_millis(2800);
const INTRO_X: &[Key] = &[(0.0, -9.0), (0.72, 0.35), (1.0, 0.0)];
const INTRO_Y: &[Key] = &[(0.0, 3.0), (0.72, 0.0), (1.0, 0.0)];
const INTRO_OPACITY: &[Key] = &[(0.0, 0.0), (0.5, 1.0), (1.0, 1.0)];
const BREATH_X: &[Key] = &[(0.0, 0.0), (0.15, 0.0), (0.5, -1.4), (0.85, 0.0), (1.0, 0.0)];

impl Motion {
    /// How long one cycle takes.
    #[must_use]
    pub fn period(self) -> Duration {
        Duration::from_millis(match self {
            Self::Refreshing => 1200,
            Self::Updating => 2400,
        })
    }

    /// Where the left and right halves sit at `t`, from 0 to 1 through a cycle.
    #[must_use]
    pub fn places(self, t: f32) -> (Place, Place) {
        match self {
            Self::Refreshing => {
                let y = at(REFRESHING_Y, t);
                (Place { y, ..Place::REST }, Place { y: -y, ..Place::REST })
            }
            Self::Updating => (
                Place { y: at(UPDATING_LEFT_Y, t), ..Place::REST },
                Place { y: at(UPDATING_RIGHT_Y, t), opacity: at(UPDATING_RIGHT_OPACITY, t), ..Place::REST },
            ),
        }
    }
}

/// The value at `t` between keyframes, eased in and out between each pair, as the SVG files' `cubic-bezier(0.65,0,0.35,1)`.
fn at(keys: &[Key], t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    for pair in keys.windows(2) {
        let [(t0, v0), (t1, v1)] = [pair[0], pair[1]];
        if t <= t1 {
            let span = t1 - t0;
            let local = if span > 0.0 { (t - t0) / span } else { 1.0 };
            return v0 + (v1 - v0) * ease_in_out(local);
        }
    }
    keys.last().map_or(0.0, |&(_, value)| value)
}

/// A cubic ease in and out.
fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// The mark at rest, `size` pixels square.
pub fn still(size: f32) -> Div {
    halves(size, Place::REST, Place::REST, false)
}

/// The mark playing `motion` over and over, or still when `reduce` is on.
pub fn moving(id: impl Into<ElementId>, motion: Motion, size: f32, reduce: bool) -> impl IntoElement {
    let clip = motion == Motion::Updating;
    let animation = Animation::new(if reduce { Duration::from_secs(1) } else { motion.period() }).repeat();
    halves(size, Place::REST, Place::REST, clip).with_animation(id, animation, move |_, t| {
        let (left, right) = if reduce { (Place::REST, Place::REST) } else { motion.places(t) };
        halves(size, left, right, clip)
    })
}

/// The startup mark: the halves drift in from either side and meet, then breathe, parting a little and closing, until
/// the daemon answers. With `reduce`, it rests.
pub fn intro(id: impl Into<ElementId>, size: f32, reduce: bool) -> impl IntoElement {
    let animations = vec![Animation::new(INTRO), Animation::new(BREATH).repeat()];
    still(size).with_animations(id, animations, move |_, phase, t| {
        let (left, right) = if reduce { Place::REST.pair() } else { intro_frame(phase, t) };
        halves(size, left, right, false)
    })
}

/// Where the startup halves sit in `phase` 0 (arriving) or 1 (breathing) at `t`.
fn intro_frame(phase: usize, t: f32) -> (Place, Place) {
    if phase == 0 {
        let (x, y, opacity) = (at(INTRO_X, t), at(INTRO_Y, t), at(INTRO_OPACITY, t));
        (Place { x, y, opacity }, Place { x: -x, y: -y, opacity })
    } else {
        let x = at(BREATH_X, t);
        (Place { x, ..Place::REST }, Place { x: -x, ..Place::REST })
    }
}

/// The logo: `mark` (still or moving, `size` pixels square) as the H, then "estia" in `ink` at the same height, its
/// baseline on the block's bottom edge.
pub fn lockup(mark: impl IntoElement, size: f32, ink: Hsla) -> Div {
    let unit = size / GRID;
    div()
        .flex()
        .flex_none()
        .items_center()
        .child(mark)
        .child(svg().path(WORDMARK).flex_none().h(px(size)).w(px(size * WORD_ASPECT)).ml(px((WORD_GAP - MARGIN) * unit)).text_color(ink))
}

/// The mark for a place that may animate: moving when `motion` is given, still otherwise.
pub fn either(id: impl Into<ElementId>, motion: Option<Motion>, size: f32, reduce: bool) -> AnyElement {
    match motion {
        Some(motion) => moving(id, motion, size, reduce).into_any_element(),
        None => still(size).into_any_element(),
    }
}

/// The two halves in one box. With `clip`, they show only inside the block, so a half that moves out of it vanishes.
fn halves(size: f32, left: Place, right: Place, clip: bool) -> Div {
    let unit = size / GRID;
    let half = |path: &'static str, place: Place, top: f32| {
        img(path).absolute().size(px(size)).left(px(place.x * unit)).top(px(place.y * unit - top)).opacity(place.opacity)
    };
    let frame = div().relative().flex_none().size(px(size));
    if !clip {
        return frame.child(half(MARK.0, left, 0.0)).child(half(MARK.1, right, 0.0));
    }
    let (top, height) = (BLOCK.0 * unit, BLOCK.1 * unit);
    frame.child(
        div().absolute().left_0().top(px(top)).w(px(size)).h(px(height)).overflow_hidden().child(half(MARK.0, left, top)).child(half(MARK.1, right, top)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Motion; 2] = [Motion::Refreshing, Motion::Updating];

    #[test]
    fn every_move_loops_from_rest_back_to_where_it_began() {
        for motion in ALL {
            assert_eq!(motion.places(0.0), motion.places(1.0), "{motion:?} jumps at the end of its cycle");
        }
        assert_eq!(Motion::Refreshing.places(0.0), (Place::REST, Place::REST));
        assert_eq!(Motion::Updating.places(0.0), (Place::REST, Place::REST));
    }

    #[test]
    fn the_right_half_leaves_and_returns_while_updating() {
        let (_, gone) = Motion::Updating.places(0.42);
        assert!(gone.y < -20.0 && gone.opacity < 0.01, "the right half did not leave: {gone:?}");
        let (_, back) = Motion::Updating.places(0.9);
        assert_eq!(back, Place::REST);
    }

    #[test]
    fn the_wordmark_aspect_matches_its_file() -> gpui::Result<()> {
        use gpui::AssetSource;
        let bytes = crate::assets::Assets.load(WORDMARK)?.unwrap_or_default();
        assert!(!bytes.is_empty(), "the wordmark is not bundled");
        let text = String::from_utf8_lossy(&bytes);
        let view_box: Vec<f32> = text
            .split("viewBox=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .map(|numbers| numbers.split(' ').filter_map(|n| n.parse().ok()).collect())
            .unwrap_or_default();
        assert_eq!(view_box.len(), 4, "the wordmark has no viewBox");
        assert!((view_box[2] / view_box[3] - WORD_ASPECT).abs() < 1e-3, "WORD_ASPECT is stale; run pnpm brand and copy the viewBox");
        Ok(())
    }

    #[test]
    fn the_startup_mark_arrives_where_it_breathes_and_breathes_in_a_loop() {
        assert_eq!(intro_frame(0, 1.0), intro_frame(1, 0.0), "the arrival jumps into the breath");
        assert_eq!(intro_frame(1, 0.0), intro_frame(1, 1.0), "the breath jumps at the end of its cycle");
        assert_eq!(intro_frame(1, 0.0), Place::REST.pair());
        let (left, _) = intro_frame(0, 0.0);
        assert!(left.opacity < f32::EPSILON && left.x < -5.0, "the halves do not start apart and hidden: {left:?}");
    }

    #[test]
    fn keyframes_ease_between_their_values() {
        let keys = [(0.0, 0.0), (1.0, 10.0)];
        assert!((at(&keys, 0.5) - 5.0).abs() < 1e-4);
        assert!(at(&keys, 0.25) < 2.5, "the start is not eased");
        assert!((at(&keys, 2.0) - 10.0).abs() < f32::EPSILON);
    }
}
