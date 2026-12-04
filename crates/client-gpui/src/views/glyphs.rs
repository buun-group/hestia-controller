//! Glyphs and logos: a resource's logo or its kind's glyph, and the glyph a reading's label carries. Split from
//! `kit.rs`; callers reach these through it.

use gpui::{Div, Hsla, ParentElement, Styled, Svg, div, px, svg};
use hestia_core::{Metric, ResourceKind, Unit};

use crate::art::Logo;
use crate::assets::Icon;
use crate::marks::Mark;
use crate::theme::{BRANDS, Theme};
use crate::views::kit::{ICON_XS, icon};

/// The product's logo in its brand colour when `brand` names one Hestia has (an adapter's, or any Simple Icons slug
/// the icon picker offers, such as `docker` or `ubuntu`), else `fallback` in `ink`.
pub fn brand_mark(theme: &Theme, brand: Option<&str>, fallback: Icon, size: f32, ink: Hsla) -> Svg {
    if let Some(logo) = brand.and_then(Logo::for_brand) {
        return svg().path(logo.path()).size(px(size)).flex_none().text_color(theme.logo(logo));
    }
    match brand.and_then(|slug| BRANDS.iter().find(|(each, _)| *each == slug)) {
        Some((slug, _)) => svg().path(Mark::logo_path(slug)).size(px(size)).flex_none().text_color(theme.brand(slug)),
        None => icon(brand.and_then(unbranded).unwrap_or(fallback), size, ink),
    }
}

/// The glyph for an adapter or brand that has no logo: Windows (Simple Icons carries none) and hestia-reporter.
fn unbranded(slug: &str) -> Option<Icon> {
    match slug {
        "windows" => Some(Icon::Windows),
        "reporter" => Some(Icon::Broadcast),
        _ => None,
    }
}

/// The glyph an adapter's tile shows when it has no logo.
pub fn adapter_glyph(adapter: &str) -> Icon {
    unbranded(adapter).unwrap_or(Icon::Connection)
}

/// The glyph a reading's label carries, picked by its key and unit so every adapter's readings get it: a graphics
/// card for a GPU (`gpu`, `gpu0_memory`), a chip for CPU, a thermometer for any temperature; none for the rest.
pub fn metric_icon(metric: &Metric) -> Option<Icon> {
    let key = metric.key.0.as_str();
    if key.starts_with("gpu") {
        Some(Icon::Gpu)
    } else if metric.unit == Unit::Celsius {
        Some(Icon::Temperature)
    } else if key == "cpu" || key.starts_with("cpu_") {
        Some(Icon::Cpu)
    } else {
        None
    }
}

/// A reading's label, with its glyph when it has one.
pub fn metric_label(theme: &Theme, metric: &Metric) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_color(theme.text_muted)
        .children(metric_icon(metric).map(|glyph| icon(glyph, ICON_XS, theme.text_muted)))
        .child(metric.label.clone())
}

/// The icon for a kind of resource.
pub fn kind_icon(kind: ResourceKind) -> Icon {
    match kind {
        ResourceKind::Gateway => Icon::Gateway,
        ResourceKind::Switch => Icon::Switch,
        ResourceKind::AccessPoint => Icon::AccessPoint,
        ResourceKind::Port => Icon::Port,
        ResourceKind::Network => Icon::Network,
        ResourceKind::Client => Icon::Device,
        ResourceKind::Nas => Icon::Nas,
        ResourceKind::Volume => Icon::Volume,
        ResourceKind::Disk => Icon::Disk,
        ResourceKind::Share => Icon::Share,
        ResourceKind::Container => Icon::Container,
        ResourceKind::Host => Icon::Host,
        ResourceKind::Vm => Icon::Vm,
        ResourceKind::Template => Icon::Template,
        ResourceKind::Cluster => Icon::Cluster,
        ResourceKind::Namespace => Icon::Namespace,
        ResourceKind::Workload => Icon::Workload,
        ResourceKind::Pod => Icon::Pod,
        ResourceKind::Pool => Icon::Pool,
        ResourceKind::Runner => Icon::Runner,
    }
}
