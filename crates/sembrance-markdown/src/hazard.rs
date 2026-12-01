//! Line-start hazards: places where a new line break would change how a
//! Markdown document is parsed.
//!
//! Block structure is parsed before inline structure, so these apply even
//! inside emphasis or link text.
//! We never escape anything; we just pick a different break point.

use crate::Flavor;

/// Whether breaking between `prev` and `next` (so that `next` starts a line)
/// is unsafe.
pub fn forbids_break(prev: &str, next: &str, flavor: Flavor) -> bool {
    // A trailing backslash before a line ending is a hard break.
    let trailing_backslashes = prev.bytes().rev().take_while(|&b| b == b'\\').count();
    if trailing_backslashes % 2 == 1 {
        return true;
    }
    starts_block(next) || (flavor == Flavor::DocTags && next.starts_with('@'))
}

/// Whether a line starting with `word` (followed by a space or the line end)
/// could begin a block or turn the previous line into a heading or table.
pub fn starts_block(word: &str) -> bool {
    let b = word.as_bytes();
    let Some(&first) = b.first() else {
        return false;
    };
    match first {
        // ATX heading.
        b'#' => b.len() <= 6 && b.iter().all(|&c| c == b'#'),
        // Block quote, table row, HTML block, display math.
        b'>' | b'|' => true,
        b'<' => b
            .get(1)
            .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?')),
        b'$' => word.starts_with("$$"),
        // Bullet list item, thematic break, setext underline, table delimiter row.
        b'-' | b'+' | b'*' | b'_' | b'=' | b':' => {
            b.len() == 1
                || b.iter().all(|&c| c == first)
                || b.iter().all(|&c| matches!(c, b'-' | b':' | b'|'))
        }
        // Fenced code.
        b'`' => word.starts_with("```"),
        b'~' => word.starts_with("~~~"),
        // Ordered list item.
        b'0'..=b'9' => {
            let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
            digits <= 9 && b.len() == digits + 1 && matches!(b[digits], b'.' | b')')
        }
        // Footnote definition.
        b'[' => word.starts_with("[^") && word.contains("]:"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hazards() {
        for w in [
            "#", "###", ">", ">foo", "-", "+", "*", "---", "***", "___", "===", "1.", "12)", "|",
            "```rust", "~~~", "<div>", "</p>", "<!--", "$$", "[^1]:", ":", ":--:",
        ] {
            assert!(starts_block(w), "{w}");
        }
        for w in [
            "#hashtag", "-foo", "*emph*", "1.5", "v2.", "foo", "<3", "`code`", "[link]", "$5",
        ] {
            assert!(!starts_block(w), "{w}");
        }
        assert!(forbids_break("foo\\", "bar", Flavor::Plain));
        assert!(!forbids_break("foo\\\\", "bar", Flavor::Plain));
        assert!(forbids_break("foo", "@param", Flavor::DocTags));
        assert!(!forbids_break("foo", "@param", Flavor::Plain));
    }
}
