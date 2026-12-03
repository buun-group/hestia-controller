//! What a key press sends to a shell: the bytes an xterm sends for it. Arrows and Home and End follow the shell's
//! cursor mode; Ctrl makes a control character, Alt prefixes Escape. Copy and paste are the terminal view's, not here.

use gpui::Keystroke;

/// The Escape byte that starts every sequence.
const ESC: &str = "\x1b";
/// The mask that turns a letter into its control character.
const CONTROL_MASK: u8 = 0x1f;

/// The modifier number xterm puts in a sequence: 1, plus 1 for Shift, 2 for Alt, 4 for Ctrl.
fn modifier_code(keystroke: &Keystroke) -> u8 {
    1 + u8::from(keystroke.modifiers.shift) + 2 * u8::from(keystroke.modifiers.alt) + 4 * u8::from(keystroke.modifiers.control)
}

fn modified(keystroke: &Keystroke) -> bool {
    keystroke.modifiers.shift || keystroke.modifiers.alt || keystroke.modifiers.control
}

/// A cursor key: `ESC [ A`, `ESC O A` in the shell's cursor mode, or `ESC [ 1 ; m A` with modifiers.
fn cursor(keystroke: &Keystroke, letter: char, app_cursor: bool) -> String {
    if modified(keystroke) {
        format!("{ESC}[1;{}{letter}", modifier_code(keystroke))
    } else if app_cursor {
        format!("{ESC}O{letter}")
    } else {
        format!("{ESC}[{letter}")
    }
}

/// A key sent as `ESC [ n ~`, or `ESC [ n ; m ~` with modifiers.
fn tilde(keystroke: &Keystroke, number: u8) -> String {
    if modified(keystroke) { format!("{ESC}[{number};{}~", modifier_code(keystroke)) } else { format!("{ESC}[{number}~") }
}

/// The control character Ctrl and `key` make, when there is one.
fn control(key: &str) -> Option<u8> {
    let mut chars = key.chars();
    let (Some(only), None) = (chars.next(), chars.next()) else { return None };
    match only {
        'a'..='z' => Some(only as u8 & CONTROL_MASK),
        '@' | '2' | ' ' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '/' | '7' => Some(0x1f),
        '8' => Some(0x7f),
        _ => None,
    }
}

/// The bytes `keystroke` sends to a shell whose cursor keys are in application mode when `app_cursor` is true; none
/// for a key that sends nothing, such as a lone modifier.
#[must_use]
pub fn encode(keystroke: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let alt = keystroke.modifiers.alt;
    let named = match keystroke.key.as_str() {
        "enter" => Some(if alt { format!("{ESC}\r") } else { "\r".to_owned() }),
        "tab" if keystroke.modifiers.shift => Some(format!("{ESC}[Z")),
        "tab" => Some("\t".to_owned()),
        "backspace" if keystroke.modifiers.control => Some("\x08".to_owned()),
        "backspace" => Some(if alt { format!("{ESC}\x7f") } else { "\x7f".to_owned() }),
        "escape" => Some(ESC.to_owned()),
        "up" => Some(cursor(keystroke, 'A', app_cursor)),
        "down" => Some(cursor(keystroke, 'B', app_cursor)),
        "right" => Some(cursor(keystroke, 'C', app_cursor)),
        "left" => Some(cursor(keystroke, 'D', app_cursor)),
        "home" => Some(cursor(keystroke, 'H', app_cursor)),
        "end" => Some(cursor(keystroke, 'F', app_cursor)),
        "insert" => Some(tilde(keystroke, 2)),
        "delete" => Some(tilde(keystroke, 3)),
        "pageup" => Some(tilde(keystroke, 5)),
        "pagedown" => Some(tilde(keystroke, 6)),
        "f1" => Some(format!("{ESC}OP")),
        "f2" => Some(format!("{ESC}OQ")),
        "f3" => Some(format!("{ESC}OR")),
        "f4" => Some(format!("{ESC}OS")),
        "f5" => Some(tilde(keystroke, 15)),
        "f6" => Some(tilde(keystroke, 17)),
        "f7" => Some(tilde(keystroke, 18)),
        "f8" => Some(tilde(keystroke, 19)),
        "f9" => Some(tilde(keystroke, 20)),
        "f10" => Some(tilde(keystroke, 21)),
        "f11" => Some(tilde(keystroke, 23)),
        "f12" => Some(tilde(keystroke, 24)),
        _ => None,
    };
    if let Some(sequence) = named {
        return Some(sequence.into_bytes());
    }
    let key = if keystroke.key == "space" { " " } else { keystroke.key.as_str() };
    if keystroke.modifiers.control
        && let Some(byte) = control(key)
    {
        return Some(if alt { vec![0x1b, byte] } else { vec![byte] });
    }
    if keystroke.modifiers.platform {
        return None;
    }
    let text = keystroke.key_char.clone().or_else(|| (key.chars().count() == 1).then(|| key.to_owned()))?;
    let mut bytes = if alt && keystroke.key_char.as_deref().is_none_or(|typed| typed == key) { ESC.as_bytes().to_vec() } else { Vec::new() };
    bytes.extend_from_slice(text.as_bytes());
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(source: &'static str, app_cursor: bool) -> Option<Vec<u8>> {
        let mut keystroke = Keystroke::parse(source).ok()?;
        if keystroke.key_char.is_none() && keystroke.key.chars().count() == 1 && !keystroke.modifiers.control && !keystroke.modifiers.alt {
            keystroke.key_char = Some(if keystroke.modifiers.shift { keystroke.key.to_uppercase() } else { keystroke.key.clone() });
        }
        encode(&keystroke, app_cursor)
    }

    #[test]
    fn letters_controls_and_alt() {
        assert_eq!(sent("a", false), Some(b"a".to_vec()));
        assert_eq!(sent("ctrl-c", false), Some(vec![3]));
        assert_eq!(sent("ctrl-d", false), Some(vec![4]));
        assert_eq!(sent("ctrl-[", false), Some(vec![0x1b]));
        assert_eq!(sent("alt-b", false), Some(b"\x1bb".to_vec()));
        assert_eq!(sent("ctrl-alt-x", false), Some(vec![0x1b, 0x18]));
    }

    #[test]
    fn named_keys_follow_the_cursor_mode() {
        assert_eq!(sent("enter", false), Some(b"\r".to_vec()));
        assert_eq!(sent("backspace", false), Some(vec![0x7f]));
        assert_eq!(sent("up", false), Some(b"\x1b[A".to_vec()));
        assert_eq!(sent("up", true), Some(b"\x1bOA".to_vec()));
        assert_eq!(sent("ctrl-right", true), Some(b"\x1b[1;5C".to_vec()));
        assert_eq!(sent("shift-tab", false), Some(b"\x1b[Z".to_vec()));
        assert_eq!(sent("delete", false), Some(b"\x1b[3~".to_vec()));
        assert_eq!(sent("f1", false), Some(b"\x1bOP".to_vec()));
        assert_eq!(sent("f12", false), Some(b"\x1b[24~".to_vec()));
    }

    #[test]
    fn a_platform_shortcut_sends_nothing() {
        assert_eq!(sent("cmd-k", false), None);
    }
}
