//! The sidebar's devices: each provider's header and, unless folded, its resources as a tree. On the rail, the header
//! alone. Split from `sidebar.rs`; it draws whatever the daemon reports, so a new adapter needs nothing here.

use gpui::{
    Animation, AnimationExt, ClickEvent, Context, Div, FontWeight, IntoElement, KeyDownEvent, ParentElement, SharedString, Styled, div, ease_out_quint,
    prelude::*, px,
};
use hestia_core::{Health, ProviderKind};
use hestia_proto::ProviderSnapshot;

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::kit::{DURATION_FAST, ICON_SM, brand_mark, caret, dot, health_colors, kind_icon, tip};
use crate::views::sidebar::row;
use crate::views::tree::{Row, rows, same_as_provider};
use crate::workspace::{Selection, Workspace};

/// How far each level of the tree steps in.
const INDENT: f32 = 14.0;
/// Where a resource row's icon starts, before indenting.
const ROW_INSET: f32 = 12.0;

/// One provider: its header, then its resources unless folded. On the rail, the header alone.
pub(super) fn provider_rows(workspace: &Workspace, theme: &Theme, provider: &ProviderSnapshot, rail: bool, cx: &mut Context<Workspace>) -> Div {
    let id = provider.info.id.clone();
    let folded = workspace.is_folded(&id);
    let group_name = SharedString::from(format!("provider-{id}"));
    // A machine named as its connection is drawn as the connection's own row, not a second line with the same name.
    let merged = same_as_provider(&provider.resources, &provider.info.label).cloned();
    let selected = merged.as_ref().is_some_and(|root| workspace.selection == Selection::Resource(root.clone()));
    let header = row(theme, group_name.clone(), selected, rail)
        .group(group_name.clone())
        .relative()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(brand_mark(theme, provider.info.brand.as_deref(), family_icon(provider.info.kind), ICON_SM, theme.text_secondary))
        .children(attention(theme, provider.health).map(|mark| if rail { mark.absolute().top(px(6.0)).right(px(8.0)) } else { mark }));

    let header = if rail {
        let target = provider.resources.first().map(|resource| resource.id.clone());
        header.tooltip(tip(provider.info.label.clone())).on_click(cx.listener(move |this, _, _, cx| match &target {
            Some(target) => this.select(target.clone(), cx),
            None => this.select_overview(cx),
        }))
    } else {
        let (fold_id, caret_id, rename_id, label) = (id.clone(), id.clone(), id.clone(), provider.info.label.clone());
        let target = merged.clone();
        let editing = workspace.renaming.as_ref().filter(|renaming| renaming.id == id).map(|renaming| renaming.input.clone());
        let name = match editing {
            Some(input) => div()
                .id(SharedString::from(format!("rename-{id}")))
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::NORMAL)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| match event.keystroke.key.as_str() {
                    "enter" => this.finish_rename(cx),
                    "escape" => this.cancel_rename(cx),
                    _ => {}
                }))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| this.finish_rename(cx)))
                // Clicks in the field place the caret; they neither fold nor select the row.
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(input)
                .into_any_element(),
            None => div().flex_1().truncate().child(provider.info.label.clone()).into_any_element(),
        };
        let caret_hover = theme.alpha_8;
        header
            .tooltip(tip(copy::RENAME_HINT))
            .child(name)
            .child(
                div()
                    .id(SharedString::from(format!("fold-provider-{id}")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.0))
                    .rounded(px(4.0))
                    .hover(move |style| style.bg(caret_hover))
                    .child(fold_mark(theme, &group_name, &id, folded))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_fold(&caret_id, cx);
                    })),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() >= 2 {
                    this.start_rename(rename_id.clone(), &label, window, cx);
                    return;
                }
                match &target {
                    Some(root) => this.select(root.clone(), cx),
                    None => this.toggle_fold(&fold_id, cx),
                }
            }))
    };

    let group = div().flex().flex_col().gap(px(1.0)).child(header);
    if rail || folded {
        return group;
    }
    let mut resources = div().flex().flex_col().gap(px(1.0));
    for mut tree_row in rows(&provider.resources, |resource| workspace.is_folded(resource.as_str())) {
        if merged.as_ref() == Some(&tree_row.resource.id) {
            continue;
        }
        if merged.is_some() {
            tree_row.depth = tree_row.depth.saturating_sub(1);
        }
        resources = resources.child(resource_row(workspace, theme, &tree_row, cx));
    }
    group.child(resources.with_animation(
        SharedString::from(format!("unfold-{id}")),
        Animation::new(DURATION_FAST).with_easing(ease_out_quint()),
        |rows, delta| rows.opacity(delta).mt(px(-4.0 * (1.0 - delta))),
    ))
}

fn resource_row(workspace: &Workspace, theme: &Theme, tree_row: &Row<'_>, cx: &mut Context<Workspace>) -> impl IntoElement {
    let resource = tree_row.resource;
    let selected = workspace.selection == Selection::Resource(resource.id.clone());
    let group_name = SharedString::from(format!("row-{}", resource.id));
    let target = resource.id.clone();
    row(theme, group_name.clone(), selected, false)
        .group(group_name.clone())
        .pl(px(ROW_INSET + f32::from(tree_row.depth) * INDENT))
        .child(brand_mark(theme, resource.brand.as_deref(), kind_icon(resource.kind), ICON_SM, if selected { theme.text_primary } else { theme.text_muted }))
        .child(div().flex_1().truncate().child(resource.name.clone()))
        .children(attention(theme, resource.health))
        .when(tree_row.has_children, |row| {
            let id = resource.id.to_string();
            let fold_id = id.clone();
            let fold_hover = theme.alpha_8;
            row.child(
                div()
                    .id(SharedString::from(format!("fold-{id}")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.0))
                    .rounded(px(4.0))
                    .hover(move |style| style.bg(fold_hover))
                    .child(fold_mark(theme, &group_name, &id, workspace.is_folded(&id)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_fold(&fold_id, cx);
                    })),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| this.select(target.clone(), cx)))
}

/// The fold caret: hidden until the row is hovered, and always shown while folded, as buun-mail's.
fn fold_mark(theme: &Theme, group_name: &SharedString, id: &str, folded: bool) -> impl IntoElement {
    div().flex().when(!folded, |mark| mark.opacity(0.0).group_hover(group_name.clone(), |style| style.opacity(1.0))).child(caret(
        SharedString::from(format!("caret-{id}-{folded}")),
        folded,
        theme.text_muted,
    ))
}

/// A dot for anything that needs a look. Healthy rows carry none, so the ones that do stand out.
fn attention(theme: &Theme, health: Health) -> Option<Div> {
    (health != Health::Healthy).then(|| dot(health_colors(theme, health).0))
}

/// The icon for a family of providers.
pub fn family_icon(kind: ProviderKind) -> Icon {
    match kind {
        ProviderKind::Network => Icon::Gateway,
        ProviderKind::Storage => Icon::Nas,
        ProviderKind::Compute => Icon::Host,
        ProviderKind::Provisioning => Icon::Template,
        ProviderKind::Services => Icon::Cluster,
    }
}
