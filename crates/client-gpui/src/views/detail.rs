//! One resource: what it is, how it is doing, its live readings, its facts, and the actions it offers. Destructive
//! actions go through the confirmation; the outcome shows under the buttons.

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_core::ResourceId;

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::kit::{
    ICON_SM, ICON_XS, brand_mark, button_danger, button_primary, card, card_title, empty_state, fact_icon, health_pill, icon, icon_button, kind_icon, mono,
    refresh_button, skeleton_rows, tip, tip_keys,
};
use crate::views::mark::{self, Motion};
use crate::views::overview::reading;
use crate::workspace::{Actions, Workspace};

/// The mark's size beside Running.
const RUNNING_MARK: f32 = 18.0;
/// The narrowest a column of cards gets before the two wrap onto their own lines.
const COLUMN_MIN: f32 = 280.0;

/// The detail pane for `id`. Draws nothing when the resource is gone from the snapshot.
pub fn render(workspace: &Workspace, theme: &Theme, id: &ResourceId, cx: &mut Context<Workspace>) -> impl IntoElement {
    let Some((provider, resource)) = workspace.find(id) else {
        return div().text_color(theme.text_muted).child(copy::CONNECTING).into_any_element();
    };
    let readings: Vec<_> = provider.metrics.iter().filter(|metric| &metric.resource == id).collect();
    let children = provider.resources.iter().filter(|other| other.parent.as_ref() == Some(id)).count();
    let parent = resource.parent.as_ref().and_then(|parent| workspace.find(parent)).map(|(_, parent)| parent.name.clone());
    let trail = [Some(provider.info.label.clone()), parent].into_iter().flatten().collect::<Vec<_>>().join("  ›  ");

    let header = div()
        .flex()
        .items_center()
        .gap(px(14.0))
        .child(
            div().flex().items_center().justify_center().size(px(44.0)).rounded(px(10.0)).bg(theme.surface_card).shadow(theme.shadow_card()).child(brand_mark(
                theme,
                resource.brand.as_deref(),
                kind_icon(resource.kind),
                22.0,
                theme.text_primary,
            )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .child(div().text_xs().text_color(theme.text_muted).child(trail))
                .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(resource.name.clone()))
                .child(div().text_sm().text_color(theme.text_muted).child(copy::resource_kind(resource.kind))),
        )
        .child(health_pill(theme, resource.health, copy::health(resource.health)))
        .child(
            refresh_button(theme, "detail-refresh", workspace.refreshing)
                .tooltip(tip_keys(copy::REFRESH, crate::REFRESH_KEY))
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
        );

    let mut readings_card = card(theme).child(card_title(theme, Icon::Cpu, copy::READINGS));
    for metric in &readings {
        readings_card = readings_card.child(reading(theme, metric));
    }

    let mut details = card(theme).flex_1().min_w(px(COLUMN_MIN)).child(card_title(theme, Icon::Code, copy::DETAILS));
    for (label, value) in &resource.properties {
        details = details.child(fact(theme, label, value, cx));
    }
    if children > 0 {
        details = details.child(fact(theme, copy::CHILDREN, &children.to_string(), cx));
    }
    details = details.child(fact(theme, copy::ID, resource.id.as_str(), cx));

    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(header)
        .children(crate::views::shells::for_resource(workspace, theme, resource, cx))
        .children(crate::views::link::card_for(workspace, theme, resource, cx))
        // A group (a namespace, a cluster) leads with what it holds, rolled up.
        .children(crate::views::contents::render(workspace, theme, id, cx))
        // Readings and actions stack on the left, details on the right; each card is only as tall as what it holds.
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(16.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(COLUMN_MIN))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .when(!readings.is_empty(), |column| column.child(readings_card))
                        .child(actions_card(workspace, theme, id, cx)),
                )
                .child(details),
        )
        .children(crate::views::chart::render(workspace, theme, id, &readings, cx))
        .into_any_element()
}

/// One fact: label on the left, value in mono on the right, and a copy button that shows while the row is hovered.
fn fact(theme: &Theme, label: &str, value: &str, cx: &mut Context<Workspace>) -> impl IntoElement {
    let group = SharedString::from(format!("fact-{label}"));
    let text = value.to_owned();
    div()
        .group(group.clone())
        .relative()
        .flex()
        .items_center()
        .gap(px(16.0))
        .py(px(4.0))
        .pr(px(28.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .text_sm()
        .child(
            div()
                .w(px(140.0))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_color(theme.text_muted)
                .child(icon(fact_icon(label), ICON_XS, theme.text_muted))
                .child(label.to_owned()),
        )
        .child(mono(value.to_owned()).flex_1().min_w_0().text_color(theme.text_primary))
        .child(
            div().absolute().right_0().top(px(2.0)).invisible().group_hover(group.clone(), gpui::Styled::visible).child(
                icon_button(theme, SharedString::from(format!("copy-{label}")), Icon::Copy)
                    .size(px(24.0))
                    .tooltip(tip(copy::COPY))
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_text(text.clone(), cx))),
            ),
        )
}

fn actions_card(workspace: &Workspace, theme: &Theme, id: &ResourceId, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut body = card(theme).child(card_title(theme, Icon::Action, copy::ACTIONS));
    body = match &workspace.actions {
        Actions::Loading => body.child(skeleton_rows(theme, "actions-wait", 2, workspace.chrome.prefs.reduce_motion)),
        Actions::Failed(error) => body.child(div().text_color(theme.danger).child(error.clone())),
        Actions::Ready(actions) if actions.is_empty() => body.child(empty_state(theme, Icon::Action, copy::ACTIONS_EMPTY)),
        Actions::Ready(actions) => {
            let mut row = div().flex().flex_wrap().gap(px(8.0));
            for spec in actions {
                let key = SharedString::from(format!("action-{}", spec.id.0));
                let button = if spec.destructive { button_danger(theme, key, spec.label.clone()) } else { button_primary(theme, key, spec.label.clone()) };
                let (target, chosen) = (id.clone(), spec.clone());
                row = row.child(button.when(workspace.running, |button| button.opacity(0.5)).on_click(cx.listener(move |this, _, _, cx| {
                    if !this.running {
                        this.request(target.clone(), chosen.clone(), cx);
                    }
                })));
            }
            body.child(row)
        }
    };
    if workspace.running {
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_sm()
                .text_color(theme.text_muted)
                .child(mark::moving("running-mark", Motion::Updating, RUNNING_MARK, workspace.chrome.prefs.reduce_motion))
                .child(copy::RUNNING),
        );
    } else if let Some(notice) = &workspace.notice {
        let ink = if notice.ok { theme.success } else { theme.danger };
        let glyph = if notice.ok { crate::assets::Icon::CheckCircle } else { crate::assets::Icon::Warning };
        body = body.child(div().flex().items_center().gap(px(8.0)).text_sm().text_color(ink).child(icon(glyph, ICON_SM, ink)).child(notice.text.clone()));
    }
    body
}
