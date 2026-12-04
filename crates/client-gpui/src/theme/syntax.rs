//! The colours of a command's parts in the setup guides, from the terminal's own ANSI hues so a command reads the
//! same in a guide as in a terminal. Part of `theme.rs`, the one place colours are written.

use gpui::{Hsla, rgb};

use super::Theme;
use crate::highlight::Token;

/// Command, flag, string, variable, comment, operator, on a light ground: ANSI blue, cyan, green, yellow, grey, magenta.
const LIGHT: [u32; 6] = [0x001d_4ed8, 0x000e_7490, 0x001f_7a3d, 0x0085_5c0b, 0x008a_8a8a, 0x007e_22ce];
/// The same on a dark ground.
const DARK: [u32; 6] = [0x006e_a8fe, 0x005f_d4d4, 0x0074_d494, 0x00ec_c878, 0x007a_7a7a, 0x00c8_9cf0];

impl Theme {
    /// The colour of one kind of word in a command.
    #[must_use]
    pub fn syntax(&self, token: Token) -> Hsla {
        let palette = if self.dark { DARK } else { LIGHT };
        let index = match token {
            Token::Command => 0,
            Token::Flag => 1,
            Token::Text => 2,
            Token::Variable => 3,
            Token::Comment => 4,
            Token::Operator => 5,
        };
        rgb(palette[index]).into()
    }
}
