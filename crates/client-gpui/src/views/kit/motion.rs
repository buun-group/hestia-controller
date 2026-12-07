//! How something new comes on screen: it fades in and rises a few pixels into place, once, on the same easing as the
//! sidebar. With reduce motion on it simply shows.

use gpui::{Animation, AnimationExt, AnyElement, ElementId, IntoElement, Styled, ease_out_quint, px};

use super::DURATION_NORMAL;

/// How far it rises as it fades in.
const RISE: f32 = 6.0;

/// `element`, fading and rising in the first time it is drawn under `id`; still when `still`.
pub fn appear<E: IntoElement + Styled + 'static>(element: E, id: impl Into<ElementId>, still: bool) -> AnyElement {
    if still {
        return element.into_any_element();
    }
    element
        .with_animation(id, Animation::new(DURATION_NORMAL).with_easing(ease_out_quint()), |element, delta| {
            element.opacity(delta).relative().top(px(RISE * (1.0 - delta)))
        })
        .into_any_element()
}
