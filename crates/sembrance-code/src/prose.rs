//! Rewrapping for comment bodies whose structure is carried by indentation
//! or tags (Go doc comments, Python docstrings, C# XML docs) instead of
//! Markdown.

use sembrance_core::{Block, Options, Word};
use unicode_width::UnicodeWidthStr;

/// Lay out one paragraph given as its lines' texts (indentation removed).
/// Returns the new lines' texts.
pub fn wrap_paragraph(
    texts: &[&str],
    first_prefix_width: usize,
    cont_prefix_width: usize,
    opts: &Options,
    hazard: &dyn Fn(&str, &str) -> bool,
) -> Vec<String> {
    let joined = texts.join("\n");
    let mut block = tokenize(&joined);
    if block.words.len() < 2 {
        return texts.iter().map(|t| t.to_string()).collect();
    }
    for i in 0..block.gaps.len() {
        if hazard(&block.words[i].text, &block.words[i + 1].text) {
            block.gaps[i].forbidden = true;
        }
    }
    block.first_prefix_width = first_prefix_width;
    block.cont_prefix_width = cont_prefix_width;
    let breaks = sembrance_core::layout(&block, opts);
    let mut lines = vec![String::new()];
    for (i, w) in block.words.iter().enumerate() {
        if i > 0 {
            if breaks[i - 1] {
                lines.push(String::new());
            } else {
                lines.last_mut().unwrap().push(' ');
            }
        }
        lines.last_mut().unwrap().push_str(&w.text);
    }
    lines
}

/// Split into words, keeping backtick spans (`code`, ``literal``) and
/// inline tags whole.
pub fn tokenize(text: &str) -> Block {
    let mut block = sembrance_core::tokenize_backticks(text);
    merge_angle_tags(&mut block);
    block
}

/// Keep inline tags with attributes (`<see cref="Foo"/>`, `<a href="x">`)
/// whole.
fn merge_angle_tags(block: &mut Block) {
    let opens_tag = |w: &str| {
        w.rfind('<').is_some_and(|i| {
            let rest = &w[i + 1..];
            !rest.contains('>') && rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')
        })
    };
    let mut i = 0;
    while i < block.words.len() {
        if opens_tag(&block.words[i].text) {
            let Some(k) = (i + 1..block.words.len()).find(|&k| block.words[k].text.contains('>'))
            else {
                break;
            };
            let text: Vec<&str> = block.words[i..=k].iter().map(|w| w.text.as_str()).collect();
            let merged = Word::new(text.join(" "));
            block.words.splice(i..=k, [merged]);
            block.gaps.drain(i..k);
        }
        i += 1;
    }
}

pub fn width(s: &str) -> usize {
    s.chars()
        .map(|c| {
            if c == '\t' {
                4
            } else {
                UnicodeWidthStr::width(c.encode_utf8(&mut [0; 4]) as &str)
            }
        })
        .sum()
}

pub fn indent_len(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// Width of a list marker at the start of `text` including the space after
/// it (`- `, `1. `, `• `), if there is one.
pub fn list_marker(text: &str) -> Option<usize> {
    for m in ["- ", "* ", "+ ", "• "] {
        if text.starts_with(m) {
            return Some(m.len());
        }
    }
    let digits = text.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits) {
        let rest = &text.as_bytes()[digits..];
        if rest.len() >= 2 && matches!(rest[0], b'.' | b')') && rest[1] == b' ' {
            return Some(digits + 2);
        }
    }
    None
}

/// Breaks that would put a list marker or similar at the start of a line.
pub fn basic_hazard(prev: &str, next: &str) -> bool {
    if prev.ends_with('\\') {
        return true;
    }
    if matches!(next, "-" | "*" | "+" | "•" | "#") {
        return true;
    }
    let digits = next.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && digits <= 9 && next.len() == digits + 1 && next.ends_with(['.', ')']) {
        return true;
    }
    // Punctuation-only words could form underlines or rules.
    next.len() >= 2
        && next
            .chars()
            .all(|c| c.is_ascii_punctuation() && c != '(' && c != '`')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_tags_are_atomic() {
        let b = tokenize("See <see cref=\"Foo\"/> and <c>x</c>.");
        let words: Vec<&str> = b.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(words, ["See", "<see cref=\"Foo\"/>", "and", "<c>x</c>."]);
        assert_eq!(b.gaps.len(), words.len() - 1);
    }

    #[test]
    fn backtick_spans_are_atomic() {
        let b = tokenize("Use ``foo bar`` and `baz\nqux`, done.");
        let words: Vec<&str> = b.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(words, ["Use", "``foo bar``", "and", "`baz qux`,", "done."]);
    }

    #[test]
    fn markers() {
        assert_eq!(list_marker("- item"), Some(2));
        assert_eq!(list_marker("12. item"), Some(4));
        assert_eq!(list_marker("1.5 is"), None);
        assert_eq!(list_marker("-flag"), None);
    }
}
