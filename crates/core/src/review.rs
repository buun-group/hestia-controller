//! What a change would really do, line by line, for the owner to read before saying yes. An adapter reads the exact
//! object it would apply and answers one [`Effect`] a fact; what it does not know it says so, and marks it.

use serde::{Deserialize, Serialize};

/// One fact about a change, such as `Image: nginx:1.29`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effect {
    /// What the fact is about.
    pub label: String,
    /// The fact, already safe to show: see [`plain`].
    pub value: String,
    /// True when it reaches past the thing itself: the host, other workloads, a key, or something Hestia cannot read.
    #[serde(default)]
    pub risk: bool,
}

impl Effect {
    /// An ordinary fact.
    #[must_use]
    pub fn note(label: &str, value: &str) -> Self {
        Self { label: plain(label), value: plain(value), risk: false }
    }

    /// A fact the owner should weigh.
    #[must_use]
    pub fn risk(label: &str, value: &str) -> Self {
        Self { label: plain(label), value: plain(value), risk: true }
    }
}

/// `text` with every character that could hide or reorder words written out as `\u{...}`: controls, line breaks,
/// direction marks and invisible characters. What the owner reads is then what is there.
#[must_use]
pub fn plain(text: &str) -> String {
    text.chars().flat_map(|c| if hidden(c) { c.escape_unicode().collect::<Vec<_>>() } else { vec![c] }).collect()
}

/// True for a character that shows as nothing, or changes how the ones around it show.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_hides_in_a_fact() {
        assert_eq!(plain("nginx:1.29"), "nginx:1.29");
        assert_eq!(plain("a\nb"), "a\\u{a}b");
        assert_eq!(plain("safe\u{202e}gnp.exe"), "safe\\u{202e}gnp.exe");
        assert_eq!(Effect::risk("Image", "a\u{200b}b").value, "a\\u{200b}b");
        assert_eq!(plain("caf\u{e9} \u{65e5}\u{672c}"), "caf\u{e9} \u{65e5}\u{672c}");
    }
}
