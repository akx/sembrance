//! Tokenizing text with backtick code spans.

use crate::{Block, Gap, Word, split_ascii_ws};

/// Split into words like [`Block::from_text`], but keep backtick spans
/// (`code`, ``literal``) whole, masked for sentence detection.
pub fn tokenize_backticks(text: &str) -> Block {
    let mut block = Block::default();
    let mut pending: Option<Gap> = None;
    // Inside a backtick span: its delimiter length and the text so far.
    let mut open_span: Option<(usize, String)> = None;
    for (is_space, chunk) in split_ascii_ws(text) {
        if let Some((_, span)) = open_span.as_mut() {
            // A line break inside a span renders as a space; other
            // whitespace is kept as it is.
            span.push_str(if is_space && chunk.contains('\n') {
                " "
            } else {
                chunk
            });
            if is_space {
                continue;
            }
            let delim = open_span.as_ref().unwrap().0;
            if let Some(None) = scan_backticks(chunk, Some(delim)) {
                let (_, span) = open_span.take().unwrap();
                push_word(&mut block, &mut pending, span);
            }
            continue;
        }
        if is_space {
            if !block.words.is_empty() {
                pending = Some(Gap {
                    had_newline: chunk.contains('\n'),
                    ..Gap::default()
                });
            }
        } else if let Some(Some(delim)) = scan_backticks(chunk, None) {
            open_span = Some((delim, chunk.to_string()));
        } else {
            push_word(&mut block, &mut pending, chunk.to_string());
        }
    }
    if let Some((_, span)) = open_span {
        // Unbalanced backticks: give up on atomicity for the rest.
        push_word(&mut block, &mut pending, span);
    }
    block
}

/// Track backtick spans through `chunk`, starting inside a span delimited by
/// `open` backticks (or outside one). Returns the state after the chunk:
/// `Some(Some(n))` if inside a span of delimiter length `n`, `Some(None)` if
/// outside, `None` if the chunk has no backticks at all.
fn scan_backticks(chunk: &str, mut open: Option<usize>) -> Option<Option<usize>> {
    let bytes = chunk.as_bytes();
    let mut i = 0;
    let mut seen = false;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            seen = true;
            let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            open = match open {
                None => Some(run),
                Some(n) if n == run => None,
                other => other,
            };
            i += run;
        } else {
            i += 1;
        }
    }
    seen.then_some(open)
}

fn push_word(block: &mut Block, pending: &mut Option<Gap>, text: String) {
    if let Some(gap) = pending.take() {
        block.gaps.push(gap);
    }
    let word = match (text.find('`'), text.rfind('`')) {
        (Some(a), Some(b)) => {
            let masked: String = text
                .char_indices()
                .flat_map(|(i, c)| {
                    let ch = if i == a {
                        'X'
                    } else if i > a && i <= b {
                        'x'
                    } else {
                        c
                    };
                    // Keep byte length identical.
                    let n = if ch == c { 1 } else { c.len_utf8() };
                    std::iter::repeat_n(ch, n)
                })
                .collect();
            if masked.len() == text.len() {
                Word::with_mask(text, masked)
            } else {
                Word::new(text)
            }
        }
        _ => Word::new(text),
    };
    block.words.push(word);
}
