//! The look: Buun Group's design tokens, ported from `@buun-group/ui` (via buun-mail's `tokens.css`) under the same
//! names, so the two read alike. Only this file (and `theme/terminal.rs` and `theme/syntax.rs`, its palettes) writes a colour.
//!
//! 1. Neutral is alpha: `alpha_N` is black at N% in light and white at N% in dark.
//! 2. Depth is a pressed sheet: a hairline of light on top, shade under it, a soft shadow beneath.
//! 3. Buun orange is an accent, never the primary action, and never carries text: `brand_text` does.

use gpui::{BoxShadow, Global, Hsla, hsla, point, px, rgb};
use serde::{Deserialize, Serialize};

use crate::art::Logo;

mod brands;
mod syntax;
mod terminal;

pub use brands::BRANDS;

/// The sans face, registered in `assets.rs`.
pub const FONT_SANS: &str = "Geist";
/// The mono face, for numbers and ids.
pub const FONT_MONO: &str = "Geist Mono";

/// Which theme the person chose: light or dark. A `system` choice saved by an older version reads as light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    /// Light.
    #[default]
    #[serde(alias = "system")]
    Light,
    /// Dark.
    Dark,
}

impl ThemePreference {
    /// Every preference, in the order the settings show them.
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];
}

/// Every colour and shadow the UI uses.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// The window's ground.
    pub surface_body: Hsla,
    /// Title bar and sidebar.
    pub surface_sunken: Hsla,
    /// Cards.
    pub surface_card: Hsla,
    /// Behind a dialog.
    pub surface_overlay: Hsla,
    /// Hairlines between panes.
    pub border_faint: Hsla,
    /// Headings and values.
    pub text_primary: Hsla,
    /// Body text.
    pub text_secondary: Hsla,
    /// Labels and hints.
    pub text_muted: Hsla,
    /// The primary button.
    pub action_primary: Hsla,
    /// Text on the primary button.
    pub action_primary_text: Hsla,
    /// Danger text and destructive buttons.
    pub danger: Hsla,
    /// A faint danger wash.
    pub danger_bg: Hsla,
    /// Healthy text.
    pub success: Hsla,
    /// A faint healthy wash.
    pub success_bg: Hsla,
    /// Needs a look.
    pub warning: Hsla,
    /// A faint warning wash.
    pub warning_bg: Hsla,
    /// Neutral at 4%.
    pub alpha_4: Hsla,
    /// Neutral at 6%.
    pub alpha_6: Hsla,
    /// Neutral at 8%.
    pub alpha_8: Hsla,
    /// Neutral at 12%.
    pub alpha_12: Hsla,
    /// The close button's hover, as Windows draws it.
    pub window_close_hover: Hsla,
    /// The shadow around a floating window the app decorates itself.
    pub window_shadow: Hsla,
    /// True for the dark palette, for artwork drawn in two versions (the Buun Group logo).
    pub dark: bool,
    emboss_light: Hsla,
    emboss_dark: Hsla,
    shadow_soft: Hsla,
}

impl Global for Theme {}

/// Each product's colour, Simple Icons' published hex.
const LOGO_COLOURS: [(Logo, u32); 10] = [
    (Logo::Claude, 0xD9_7757),
    (Logo::Discord, 0x58_65F2),
    (Logo::Ntfy, 0x31_7F6F),
    (Logo::Github, 0x18_1717),
    (Logo::Kubernetes, 0x32_6CE5),
    (Logo::Mcp, 0x00_0000),
    (Logo::Proxmox, 0xE5_7000),
    (Logo::Synology, 0xB5_B5B6),
    (Logo::Ubiquiti, 0x05_59C9),
    (Logo::Vmware, 0x60_7078),
];
/// Below this lightness a logo's colour is lost on the dark ground, and above it on the light, so it takes the text
/// colour instead (GitHub's near black, Synology's grey).
const LOGO_CONTRAST: (f32, f32) = (0.3, 0.7);

/// A colour from `0xRRGGBB`.
fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

/// Black (light) or white (dark) at `alpha`.
fn neutral(dark: bool, alpha: f32) -> Hsla {
    hsla(0.0, 0.0, if dark { 1.0 } else { 0.0 }, alpha)
}

impl Theme {
    /// The colour a product's logo is drawn in: its brand colour, or the text colour when that would not show.
    #[must_use]
    pub fn logo(&self, logo: Logo) -> Hsla {
        let colour = LOGO_COLOURS.iter().find(|(each, _)| *each == logo).map_or(self.text_primary, |(_, value)| hex(*value));
        let lost = if self.dark { colour.l < LOGO_CONTRAST.0 } else { colour.l > LOGO_CONTRAST.1 };
        if lost { self.text_primary } else { colour }
    }

    /// Text on a red or amber badge, such as the bell's count: white in both themes.
    #[must_use]
    pub fn on_alarm() -> Hsla {
        neutral(true, 1.0)
    }

    /// The theme for a preference.
    #[must_use]
    pub fn resolve(preference: ThemePreference) -> Self {
        match preference {
            ThemePreference::Light => Self::light(),
            ThemePreference::Dark => Self::dark(),
        }
    }

    /// The light palette.
    #[must_use]
    pub fn light() -> Self {
        Self {
            surface_body: hex(0x00f9_f9f9),
            surface_sunken: hex(0x00f2_f2f2),
            surface_card: hex(0x00fb_fbfb),
            surface_overlay: hsla(0.0, 0.0, 0.04, 0.32),
            border_faint: hex(0x00ed_eded),
            text_primary: hex(0x0017_1717),
            text_secondary: hex(0x003f_3f3f),
            text_muted: hex(0x005a_5a5a),
            action_primary: hex(0x0026_2626),
            action_primary_text: hex(0x00fa_fafa),
            danger: hex(0x00b3_261e),
            danger_bg: hex(0x00fb_e9e7),
            success: hex(0x001f_7a3d),
            success_bg: hex(0x00e3_f4e8),
            warning: hex(0x0085_5c0b),
            warning_bg: hex(0x00fb_f0d6),
            alpha_4: neutral(false, 0.04),
            alpha_6: neutral(false, 0.06),
            alpha_8: neutral(false, 0.08),
            alpha_12: neutral(false, 0.12),
            window_close_hover: hex(0x00c4_2b1c),
            window_shadow: hsla(0.0, 0.0, 0.0, 0.28),
            dark: false,
            emboss_light: hsla(0.0, 0.0, 1.0, 0.95),
            emboss_dark: hsla(0.0, 0.0, 0.0, 0.1),
            shadow_soft: hsla(0.0, 0.0, 0.0, 0.12),
        }
    }

    /// The dark palette.
    #[must_use]
    pub fn dark() -> Self {
        Self {
            surface_body: hex(0x000a_0a0a),
            surface_sunken: hex(0x000f_0f0f),
            surface_card: hex(0x0014_1414),
            surface_overlay: hsla(0.0, 0.0, 0.0, 0.6),
            border_faint: hex(0x002a_2a2a),
            text_primary: hex(0x00fa_fafa),
            text_secondary: hex(0x00de_dede),
            text_muted: hex(0x00b3_b3b3),
            action_primary: hex(0x00fa_fafa),
            action_primary_text: hex(0x0017_1717),
            danger: hex(0x00ff_8a8a),
            danger_bg: hex(0x003a_1a1a),
            success: hex(0x0074_d494),
            success_bg: hex(0x0012_301d),
            warning: hex(0x00ec_c878),
            warning_bg: hex(0x0035_2b14),
            alpha_4: neutral(true, 0.04),
            alpha_6: neutral(true, 0.06),
            alpha_8: neutral(true, 0.08),
            alpha_12: neutral(true, 0.12),
            window_close_hover: hex(0x00c4_2b1c),
            window_shadow: hsla(0.0, 0.0, 0.0, 0.6),
            dark: true,
            emboss_light: hsla(0.0, 0.0, 1.0, 0.08),
            emboss_dark: hsla(0.0, 0.0, 0.0, 0.7),
            shadow_soft: hsla(0.0, 0.0, 0.0, 0.8),
        }
    }

    /// A card: a light hairline on top, a 1px ring, a soft drop beneath.
    #[must_use]
    pub fn shadow_card(&self) -> Vec<BoxShadow> {
        vec![
            shadow(self.emboss_light, 1.0, 0.0, 0.0, true),
            shadow(self.alpha_8, 0.0, 0.0, 1.0, false),
            BoxShadow { color: self.shadow_soft, offset: point(px(0.0), px(10.0)), blur_radius: px(24.0), spread_radius: px(-12.0), inset: false },
        ]
    }

    /// A raised plate, such as the primary button: lit top edge, shaded bottom edge.
    #[must_use]
    pub fn shadow_plate(&self) -> Vec<BoxShadow> {
        vec![
            shadow(self.emboss_light, 1.0, 0.0, 0.0, true),
            shadow(self.emboss_dark, -1.0, 0.0, 0.0, true),
            BoxShadow { color: self.shadow_soft, offset: point(px(0.0), px(6.0)), blur_radius: px(12.0), spread_radius: px(-6.0), inset: false },
        ]
    }

    /// A pressed well, such as a gauge's track.
    #[must_use]
    pub fn shadow_well(&self) -> Vec<BoxShadow> {
        vec![shadow(self.emboss_dark, 1.0, 2.0, 0.0, true), shadow(self.alpha_8, 0.0, 0.0, 1.0, true)]
    }

    /// A chart's line: the text colour, so charts stay as calm as the rest.
    #[must_use]
    pub fn chart_line(&self) -> Hsla {
        self.text_primary.opacity(0.85)
    }

    /// The wash under a chart's line.
    #[must_use]
    pub fn chart_wash(&self) -> Hsla {
        self.text_primary.opacity(0.07)
    }

    /// A chart's guide lines.
    #[must_use]
    pub fn chart_grid(&self) -> Hsla {
        self.text_primary.opacity(0.06)
    }

    /// Quieter words on the dark plate, such as a tooltip's shortcut.
    #[must_use]
    pub fn plate_muted(&self) -> Hsla {
        self.action_primary_text.opacity(0.62)
    }

    /// A key chip's wash on the dark plate.
    #[must_use]
    pub fn plate_chip(&self) -> Hsla {
        self.action_primary_text.opacity(0.12)
    }

    /// A tooltip: the plate's lit edge, a hairline ring and a short soft drop.
    #[must_use]
    pub fn shadow_tip(&self) -> Vec<BoxShadow> {
        vec![
            shadow(self.emboss_light, 1.0, 0.0, 0.0, true),
            shadow(self.alpha_12, 0.0, 0.0, 1.0, false),
            BoxShadow { color: self.shadow_soft, offset: point(px(0.0), px(8.0)), blur_radius: px(20.0), spread_radius: px(-8.0), inset: false },
        ]
    }

    /// A dialog, floating over the overlay.
    #[must_use]
    pub fn shadow_dialog(&self) -> Vec<BoxShadow> {
        vec![
            shadow(self.alpha_12, 0.0, 0.0, 1.0, false),
            BoxShadow { color: self.shadow_soft, offset: point(px(0.0), px(24.0)), blur_radius: px(64.0), spread_radius: px(-16.0), inset: false },
        ]
    }
}

fn shadow(color: Hsla, y: f32, blur: f32, spread: f32, inset: bool) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.0), px(y)), blur_radius: px(blur), spread_radius: px(spread), inset }
}
