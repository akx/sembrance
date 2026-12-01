//! reStructuredText frontend for sembrance.
//!
//! [`scan`] finds the paragraphs (including those in list items, field
//! bodies, footnotes, block quotes, definitions and prose directives such
//! as `.. note::` and `.. function::`); each is rewrapped by the engine and
//! everything else is copied through byte for byte.
//!
//! After formatting, the output is scanned again and its block structure
//! compared with the input's; a paragraph whose rewrap changes it is left
//! as it was.

mod scan;
#[cfg(test)]
mod tests;

use sembrance_core::{Options, layout, tokenize_backticks};
use unicode_width::UnicodeWidthStr;

use scan::{Doc, Para, Sig, is_adornment};

#[derive(Debug, Default)]
pub struct Report {
    /// Paragraphs left unchanged because rewrapping them failed verification.
    pub reverted: usize,
    /// 1-based line numbers of those paragraphs, where known.
    pub reverted_lines: Vec<usize>,
}

pub fn format(src: &str, opts: &Options) -> String {
    format_with_report(src, opts).0
}

struct Edit {
    start: usize,
    end: usize,
    text: String,
    para: usize,
}

pub fn format_with_report(src: &str, opts: &Options) -> (String, Report) {
    let doc = Doc::new(src);
    let scanned = doc.scan();
    let mut edits: Vec<Edit> = scanned
        .paras
        .iter()
        .enumerate()
        .filter_map(|(k, p)| {
            rewrap(&doc, p, opts).map(|(start, end, text)| Edit {
                start,
                end,
                text,
                para: k,
            })
        })
        .collect();
    edits.sort_by_key(|e| e.start);
    let mut report = Report::default();
    let expected = &scanned.signature;
    // Paragraph ordinal of each signature entry that is a paragraph.
    let para_at: Vec<usize> = expected
        .iter()
        .scan(0, |n, s| {
            let k = *n;
            if matches!(s, Sig::Para(..)) {
                *n += 1;
            }
            Some(k)
        })
        .collect();
    let line_of = |byte: usize| src[..byte].matches('\n').count() + 1;
    for _ in 0..64 {
        if edits.is_empty() {
            return (src.to_string(), report);
        }
        let out = apply(src, &edits);
        let got = Doc::new(&out).scan().signature;
        if &got == expected {
            return (out, report);
        }
        // Revert the paragraph where the structure starts to differ, and the
        // one before it (which may have swallowed what follows).
        let d = expected
            .iter()
            .zip(&got)
            .take_while(|(a, b)| a == b)
            .count();
        let p = para_at.get(d).copied().unwrap_or(usize::MAX);
        let before = edits.len();
        edits.retain(|e| {
            let suspect = e.para == p || e.para + 1 == p || p == usize::MAX;
            if suspect {
                report.reverted += 1;
                report.reverted_lines.push(line_of(e.start));
            }
            !suspect
        });
        if edits.len() == before {
            break;
        }
    }
    report.reverted += edits.len();
    (src.to_string(), report)
}

fn apply(src: &str, edits: &[Edit]) -> String {
    let mut out = String::with_capacity(src.len() + src.len() / 8);
    let mut pos = 0;
    for e in edits {
        out.push_str(&src[pos..e.start]);
        out.push_str(&e.text);
        pos = e.end;
    }
    out.push_str(&src[pos..]);
    out
}

/// A new line break between `prev` and `next` would change the document.
fn hazard(prev: &str, next: &str, head: bool) -> bool {
    // `\` before a line break escapes it.
    prev.ends_with('\\')
        // A lone run of punctuation on the second line is a title
        // underline, so never put one on a line of its own.
        || is_adornment(prev)
        || is_adornment(next)
        // In a directive's head, a line starting with a field is an option.
        || head && next.starts_with(':')
}

/// Rewrap one paragraph; `None` if nothing changes.
fn rewrap(doc: &Doc, para: &Para, opts: &Options) -> Option<(usize, usize, String)> {
    let texts: Vec<&str> = para
        .lines
        .iter()
        .map(|l| doc.lines[l.idx].text[l.pre..].trim_end())
        .collect();
    let mut block = tokenize_backticks(&texts.join("\n"));
    if block.words.len() < 2 {
        return None;
    }
    for i in 0..block.gaps.len() {
        if hazard(&block.words[i].text, &block.words[i + 1].text, para.head) {
            block.gaps[i].forbidden = true;
        }
    }
    let first = para.lines[0];
    let first_line = &doc.lines[first.idx];
    block.first_prefix_width = UnicodeWidthStr::width(&first_line.text[..first.pre]);
    block.cont_prefix_width = UnicodeWidthStr::width(para.cont.as_str());
    let breaks = layout(&block, opts);
    if breaks
        .iter()
        .zip(&block.gaps)
        .all(|(b, g)| *b == g.had_newline)
    {
        return None;
    }
    let eol = if first_line.cr { "\r\n" } else { "\n" };
    let mut text = String::new();
    for (i, w) in block.words.iter().enumerate() {
        if i > 0 {
            if breaks[i - 1] {
                text.push_str(eol);
                text.push_str(&para.cont);
            } else {
                text.push(' ');
            }
        }
        text.push_str(&w.text);
    }
    let last = *para.lines.last().unwrap();
    let last_line = &doc.lines[last.idx];
    let start = first_line.start + first.pre;
    let end = last_line.start + last.pre + texts.last().unwrap().len();
    Some((start, end, text))
}

/// For tests: the output without verification, and the first structure
/// entry where it differs from the input, if any.
#[doc(hidden)]
pub fn debug_unverified(src: &str, opts: &Options) -> (String, Option<(String, String)>) {
    let doc = Doc::new(src);
    let scanned = doc.scan();
    let mut edits: Vec<Edit> = scanned
        .paras
        .iter()
        .filter_map(|p| {
            rewrap(&doc, p, opts).map(|(start, end, text)| Edit {
                start,
                end,
                text,
                para: 0,
            })
        })
        .collect();
    edits.sort_by_key(|e| e.start);
    let out = apply(src, &edits);
    let got = Doc::new(&out).scan().signature;
    let diff = scanned
        .signature
        .iter()
        .map(Some)
        .chain(std::iter::repeat(None))
        .zip(got.iter().map(Some).chain(std::iter::repeat(None)))
        .take(scanned.signature.len().max(got.len()))
        .find(|(a, b)| a != b)
        .map(|(a, b)| (format!("{a:?}"), format!("{b:?}")));
    (out, diff)
}
