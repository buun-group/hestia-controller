//! Colouring for the commands the setup guides show: one line of shell, PowerShell or TOML at a time, split into
//! commands, flags, strings, variables, comments and operators. Small on purpose, it only has to read the guides' own
//! commands well. Pure; `theme/syntax.rs` gives each kind its colour.

use std::ops::Range;

/// A kind of word in a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    /// The program run: the first word, and the first after `|`, `&&` or `;`. Also a TOML `[table]`.
    Command,
    /// A flag: `-x`, `--name`.
    Flag,
    /// A quoted string.
    Text,
    /// A variable, `$HOME` or `$env:NAME`, or a TOML key.
    Variable,
    /// A comment, from `#` to the end.
    Comment,
    /// A pipe, redirect, `&&`, `;` or `=`.
    Operator,
}

/// Characters a variable's name is made of.
fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == ':'
}

/// The coloured spans of `line`, by byte range; what is not in one keeps the plain colour.
#[must_use]
pub fn line(line: &str) -> Vec<(Range<usize>, Token)> {
    let mut spans = Vec::new();
    let trimmed = line.trim_start();
    let start = line.len() - trimmed.len();
    // TOML: a [table] heading, or a key before ` = `.
    if trimmed.starts_with('[') && trimmed.trim_end().ends_with(']') {
        return vec![(start..line.trim_end().len(), Token::Command)];
    }
    let mut at = start;
    let mut command_next = true;
    if let Some(equals) = trimmed.find(" = ")
        && trimmed[..equals].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
    {
        spans.push((start..start + equals, Token::Variable));
        spans.push((start + equals + 1..start + equals + 2, Token::Operator));
        at = start + equals + 3;
        command_next = false;
    }
    let bytes = line.as_bytes();
    while at < line.len() {
        let rest = &line[at..];
        let Some(c) = rest.chars().next() else { break };
        if c.is_whitespace() {
            at += c.len_utf8();
            continue;
        }
        if c == '#' {
            spans.push((at..line.len(), Token::Comment));
            break;
        }
        if c == '\'' || c == '"' {
            let end = rest[1..].find(c).map_or(line.len(), |close| at + 1 + close + 1);
            spans.push((at..end, Token::Text));
            at = end;
            command_next = false;
            continue;
        }
        if c == '$' {
            let end = rest[1..].find(|c: char| !name_char(c)).map_or(line.len(), |stop| at + 1 + stop);
            spans.push((at..end, Token::Variable));
            at = end;
            command_next = false;
            continue;
        }
        let operator = ["&&", "||", "2>/dev/null", "</dev/null", ">>", "|", ">", "<", ";"].into_iter().find(|op| rest.starts_with(op));
        if let Some(op) = operator {
            spans.push((at..at + op.len(), Token::Operator));
            at += op.len();
            command_next = matches!(op, "&&" | "||" | "|" | ";");
            continue;
        }
        let end = rest.find(|c: char| c.is_whitespace() || c == '|' || c == ';').map_or(line.len(), |stop| at + stop);
        let word = &line[at..end];
        if command_next {
            spans.push((at..end, Token::Command));
            command_next = false;
        } else if word.starts_with('-') && word.len() > 1 && !bytes[at + 1].is_ascii_digit() {
            spans.push((at..end, Token::Flag));
        }
        at = end;
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(&str, Token)> {
        line(text).into_iter().map(|(range, token)| (&text[range], token)).collect()
    }

    #[test]
    fn a_powershell_line_reads_as_command_flags_and_strings() {
        assert_eq!(kinds("Set-Service sshd -StartupType Automatic"), vec![("Set-Service", Token::Command), ("-StartupType", Token::Flag)]);
        assert_eq!(kinds("ipconfig | findstr IPv4"), vec![("ipconfig", Token::Command), ("|", Token::Operator), ("findstr", Token::Command)]);
    }

    #[test]
    fn shell_strings_variables_and_redirects_are_found() {
        assert_eq!(
            kinds("echo 'ssh-ed25519 AAAA' >> ~/.ssh/authorized_keys && chmod 600 $HOME"),
            vec![
                ("echo", Token::Command),
                ("'ssh-ed25519 AAAA'", Token::Text),
                (">>", Token::Operator),
                ("&&", Token::Operator),
                ("chmod", Token::Command),
                ("$HOME", Token::Variable)
            ]
        );
    }

    #[test]
    fn toml_reads_as_table_key_and_value() {
        assert_eq!(kinds("[reporters]"), vec![("[reporters]", Token::Command)]);
        assert_eq!(kinds("bind = \"0.0.0.0:7421\""), vec![("bind", Token::Variable), ("=", Token::Operator), ("\"0.0.0.0:7421\"", Token::Text)]);
    }

    #[test]
    fn a_comment_runs_to_the_end() {
        assert_eq!(kinds("ls # list"), vec![("ls", Token::Command), ("# list", Token::Comment)]);
    }
}
