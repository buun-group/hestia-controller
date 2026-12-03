//! The terminal's colours: the sixteen ANSI colours for light and dark, xterm's 6 by 6 by 6 cube and grey ramp for
//! the rest of the 256, and the selection wash. Part of `theme.rs`, the one place colours are written.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use gpui::{Hsla, hsla, rgb};

use super::Theme;

/// The sixteen ANSI colours on a dark ground: black, red, green, yellow, blue, magenta, cyan, white, then bright.
const DARK: [u32; 16] = [
    0x002a_2a2a,
    0x00ff_6b6b,
    0x0074_d494,
    0x00ec_c878,
    0x006e_a8fe,
    0x00c8_9cf0,
    0x005f_d4d4,
    0x00de_dede,
    0x005a_5a5a,
    0x00ff_8a8a,
    0x008f_e6a8,
    0x00f5_d896,
    0x008d_bbff,
    0x00d8_b4fe,
    0x007e_e6e6,
    0x00fa_fafa,
];
/// The sixteen ANSI colours on a light ground.
const LIGHT: [u32; 16] = [
    0x0017_1717,
    0x00b3_261e,
    0x001f_7a3d,
    0x0085_5c0b,
    0x001d_4ed8,
    0x007e_22ce,
    0x000e_7490,
    0x008a_8a8a,
    0x005a_5a5a,
    0x00d9_3025,
    0x0027_9a4d,
    0x00a8_740e,
    0x0025_63eb,
    0x0093_33ea,
    0x0008_91b2,
    0x00b0_b0b0,
];
/// The levels of xterm's colour cube.
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];
/// Where the cube starts in the 256.
const CUBE_START: u8 = 16;
/// Where the grey ramp starts.
const GREY_START: u8 = 232;
/// The grey ramp's first level and its step.
const GREY: (u8, u8) = (8, 10);
/// How strong the selection wash is.
const SELECTION_ALPHA: f32 = 0.32;
/// How faint dim text is.
const DIM_ALPHA: f32 = 0.6;
/// Where the dim colours start among the named ones, from `NamedColor::DimBlack`.
const DIM_START: usize = NamedColor::DimBlack as usize;

fn rgb8(red: u8, green: u8, blue: u8) -> Hsla {
    rgb((u32::from(red) << 16) | (u32::from(green) << 8) | u32::from(blue)).into()
}

impl Theme {
    /// Colour `index` of the 256 a terminal names.
    #[must_use]
    pub fn ansi(&self, index: u8) -> Hsla {
        if index < CUBE_START {
            let palette = if self.dark { &DARK } else { &LIGHT };
            return rgb(palette[usize::from(index)]).into();
        }
        if index >= GREY_START {
            let level = GREY.0 + (index - GREY_START) * GREY.1;
            return rgb8(level, level, level);
        }
        let cube = index - CUBE_START;
        let level = |n: u8| CUBE[usize::from(n % 6)];
        rgb8(level(cube / 36), level(cube / 6), level(cube))
    }

    /// The terminal's ground.
    #[must_use]
    pub fn terminal_ground(&self) -> Hsla {
        self.surface_sunken
    }

    /// What a cell's colour is on screen: the shell's own colour, one it set for an index, or the palette's.
    #[must_use]
    pub fn terminal_colour(&self, colour: Color, set: &Colors) -> Hsla {
        match colour {
            Color::Spec(spec) => rgb8(spec.r, spec.g, spec.b),
            Color::Indexed(index) => set[usize::from(index)].map_or_else(|| self.ansi(index), |spec| rgb8(spec.r, spec.g, spec.b)),
            Color::Named(named) => {
                if let Some(spec) = set[named] {
                    return rgb8(spec.r, spec.g, spec.b);
                }
                match named {
                    NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::Cursor => self.text_primary,
                    NamedColor::DimForeground => self.text_secondary,
                    NamedColor::Background => self.terminal_ground(),
                    other if (other as usize) < usize::from(CUBE_START) => self.ansi(u8::try_from(other as usize).unwrap_or_default()),
                    other => Self::terminal_dim(self.ansi(u8::try_from((other as usize).saturating_sub(DIM_START)).unwrap_or_default())),
                }
            }
        }
    }

    /// `colour` made faint, for dim text.
    #[must_use]
    pub fn terminal_dim(colour: Hsla) -> Hsla {
        hsla(colour.h, colour.s, colour.l, colour.a * DIM_ALPHA)
    }

    /// The wash over selected text.
    #[must_use]
    pub fn terminal_selection(&self) -> Hsla {
        let blue = self.ansi(4);
        hsla(blue.h, blue.s, blue.l, SELECTION_ALPHA)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cube_and_ramp_land_on_xterms_values() {
        let theme = Theme::dark();
        assert_eq!(theme.ansi(16), rgb8(0, 0, 0));
        assert_eq!(theme.ansi(231), rgb8(255, 255, 255));
        assert_eq!(theme.ansi(196), rgb8(255, 0, 0));
        assert_eq!(theme.ansi(232), rgb8(8, 8, 8));
        assert_eq!(theme.ansi(255), rgb8(238, 238, 238));
        assert_ne!(Theme::light().ansi(1), theme.ansi(1));
    }
}
