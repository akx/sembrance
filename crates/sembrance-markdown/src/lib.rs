//! Markdown frontend.
//!
//! Only the whitespace inside paragraphs is ever changed; every other byte
//! is copied through.
//! Paragraphs are located with `pulldown-cmark`, rewrapped with
//! [`sembrance_core::layout`], and the result is parsed again: if the rendered
//! structure differs in any way, the offending paragraph is left as it was.

mod hazard;
mod verify;

use std::ops::Range;

use pulldown_cmark::{Event, Options as MdOpts, Parser, Tag, TagEnd};
use sembrance_core::{Block, Gap, Options, Word};
use unicode_width::UnicodeWidthStr;

/// Variations of Markdown found inside code comments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flavor {
    #[default]
    Plain,
    /// JSDoc / Javadoc / PHPDoc text: a line starting with `@` begins a block
    /// tag, and `{@link …}` inline tags must stay whole.
    DocTags,
}

#[derive(Debug, Default)]
pub struct Report {
    /// Paragraphs whose rewrap changed the rendered output and were reverted.
    pub reverted: usize,
    /// 1-based line numbers of the reverted paragraphs, when known.
    pub reverted_lines: Vec<usize>,
}

pub(crate) fn parser_options() -> MdOpts {
    MdOpts::ENABLE_TABLES
        | MdOpts::ENABLE_FOOTNOTES
        | MdOpts::ENABLE_STRIKETHROUGH
        | MdOpts::ENABLE_TASKLISTS
        | MdOpts::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | MdOpts::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS
        | MdOpts::ENABLE_MATH
        | MdOpts::ENABLE_GFM
}

/// Format a Markdown document.
pub fn format(src: &str, opts: &Options) -> String {
    format_with(src, opts, Flavor::Plain).0
}

/// Format a Markdown document, returning the result and what was reverted.
pub fn format_with(src: &str, opts: &Options, flavor: Flavor) -> (String, Report) {
    let mut report = Report::default();
    let paras = find_paragraphs(src, flavor);
    let edits: Vec<Edit> = paras
        .iter()
        .filter(|p| !p.skip)
        .filter_map(|p| rewrap(src, p, opts, flavor))
        .collect();
    if edits.is_empty() {
        return (src.to_string(), report);
    }
    let out = apply(src, &edits);
    if verify::same_rendering(src, &out) {
        return (out, report);
    }
    // Find the paragraphs that broke something and drop them.
    let good: Vec<Edit> = edits
        .into_iter()
        .filter(|e| {
            let ok = verify::same_rendering(src, &apply(src, std::slice::from_ref(e)));
            if !ok {
                report.reverted += 1;
                report
                    .reverted_lines
                    .push(src[..e.range.start].matches('\n').count() + 1);
            }
            ok
        })
        .collect();
    let out = apply(src, &good);
    if verify::same_rendering(src, &out) {
        (out, report)
    } else {
        report.reverted += good.len();
        (src.to_string(), report)
    }
}

#[derive(Debug)]
struct Edit {
    range: Range<usize>,
    text: String,
}

fn apply(src: &str, edits: &[Edit]) -> String {
    let mut out = String::with_capacity(src.len() + 64);
    let mut pos = 0;
    for e in edits {
        out.push_str(&src[pos..e.range.start]);
        out.push_str(&e.text);
        pos = e.range.end;
    }
    out.push_str(&src[pos..]);
    out
}

/// A paragraph as located in the source.
#[derive(Debug, Default)]
struct Para {
    range: Range<usize>,
    /// Byte ranges that must never be split (code spans, inline HTML, images).
    atomic: Vec<Range<usize>>,
    /// Ranges of hard line breaks.
    hard_breaks: Vec<Range<usize>>,
    /// End of a task list marker (`[ ]`) on the first line.
    content_start: Option<usize>,
    skip: bool,
}

fn find_paragraphs(src: &str, flavor: Flavor) -> Vec<Para> {
    let mut paras: Vec<Para> = Vec::new();
    let mut current: Option<Para> = None;
    let mut implicit = false;
    // Innermost block-level tags.
    let mut blocks: Vec<&'static str> = Vec::new();
    let mut ignoring = false;
    let mut ignore_next = false;
    // Inside an image, links, etc.: depth of inline tags whose text we skip.
    let mut atomic_depth = 0usize;

    let finish = |p: Option<Para>, paras: &mut Vec<Para>| {
        if let Some(mut p) = p {
            p.atomic.sort_by_key(|r| r.start);
            paras.push(p);
        }
    };

    for (event, range) in Parser::new_ext(src, parser_options()).into_offset_iter() {
        let is_inline = match &event {
            Event::Start(t) => is_inline_tag(t),
            Event::End(t) => is_inline_end(t),
            Event::Text(_)
            | Event::Code(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::TaskListMarker(_) => true,
            Event::Html(_) | Event::Rule => false,
        };

        if !is_inline {
            if implicit {
                finish(current.take(), &mut paras);
                implicit = false;
            }
            match &event {
                Event::Start(Tag::Paragraph) => {
                    let skip = ignoring || std::mem::take(&mut ignore_next);
                    current = Some(Para {
                        range: range.clone(),
                        skip,
                        ..Para::default()
                    });
                    blocks.push("p");
                }
                Event::End(TagEnd::Paragraph) => {
                    finish(current.take(), &mut paras);
                    blocks.pop();
                }
                Event::Start(t) => {
                    blocks.push(if matches!(t, Tag::Item) {
                        "item"
                    } else {
                        "block"
                    });
                }
                Event::End(_) => {
                    blocks.pop();
                }
                Event::Html(html) => {
                    if html.contains("sembrance-ignore-start") {
                        ignoring = true;
                    } else if html.contains("sembrance-ignore-end") {
                        ignoring = false;
                    } else if html.contains("sembrance-ignore") {
                        ignore_next = true;
                    }
                }
                Event::Rule => {}
                _ => {}
            }
            continue;
        }

        // Inline content directly inside a list item: a tight list's paragraph.
        if current.is_none() && blocks.last() == Some(&"item") {
            let skip = ignoring || std::mem::take(&mut ignore_next);
            current = Some(Para {
                range: range.clone(),
                skip,
                ..Para::default()
            });
            implicit = true;
        }
        let Some(p) = current.as_mut() else {
            continue;
        };
        if implicit {
            p.range.start = p.range.start.min(range.start);
            p.range.end = p.range.end.max(range.end);
        }
        match &event {
            Event::Start(Tag::Image { .. }) => {
                if atomic_depth == 0 {
                    p.atomic.push(range.clone());
                }
                atomic_depth += 1;
            }
            Event::End(TagEnd::Image) => atomic_depth -= 1,
            _ if atomic_depth > 0 => {}
            Event::Code(_) | Event::InlineMath(_) | Event::DisplayMath(_) => {
                p.atomic.push(range.clone());
            }
            Event::InlineHtml(html) => {
                if html.contains("sembrance-ignore") {
                    p.skip = true;
                }
                if src[range.clone()].contains('\n') {
                    // Newlines inside inline HTML can matter; leave it alone.
                    p.skip = true;
                }
                p.atomic.push(range.clone());
            }
            Event::HardBreak => p.hard_breaks.push(range.clone()),
            Event::TaskListMarker(_) => p.content_start = Some(range.end),
            _ => {}
        }
    }
    finish(current.take(), &mut paras);

    if flavor == Flavor::DocTags {
        for p in &mut paras {
            add_inline_tags(src, p);
        }
    }
    paras
}

fn is_inline_tag(t: &Tag) -> bool {
    matches!(
        t,
        Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Superscript
            | Tag::Subscript
            | Tag::Link { .. }
            | Tag::Image { .. }
    )
}

fn is_inline_end(t: &TagEnd) -> bool {
    matches!(
        t,
        TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Link
            | TagEnd::Image
    )
}

/// `{@link Foo bar}` inline tags are atomic in doc-comment flavors.
fn add_inline_tags(src: &str, p: &mut Para) {
    let text = &src[p.range.clone()];
    let mut search = 0;
    while let Some(off) = text[search..].find("{@") {
        let start = search + off;
        let Some(len) = text[start..].find('}') else {
            break;
        };
        let end = start + len + 1;
        p.atomic.push(p.range.start + start..p.range.start + end);
        search = end;
    }
    p.atomic.sort_by_key(|r| r.start);
    // Merge overlaps with code spans.
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in p.atomic.drain(..) {
        match merged.last_mut() {
            Some(last) if r.start < last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    p.atomic = merged;
}

fn line_start(src: &str, pos: usize) -> usize {
    src[..pos].rfind('\n').map_or(0, |i| i + 1)
}

/// Skip a continuation line's container prefix: blockquote markers and
/// indentation. Paragraph text never starts with either.
fn skip_prefix(bytes: &[u8], mut pos: usize, end: usize) -> usize {
    while pos < end && matches!(bytes[pos], b' ' | b'\t' | b'>') {
        pos += 1;
    }
    pos
}

/// The prefix for new continuation lines, derived from the first line's:
/// keep blockquote markers and tabs, blank out list markers and labels.
fn derive_prefix(first: &str) -> String {
    first
        .chars()
        .map(|c| match c {
            '>' | '\t' => c,
            _ => ' ',
        })
        .collect::<String>()
}

fn display_width(s: &str) -> usize {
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

struct Tokens {
    block: Block,
    /// For each gap, the whitespace to keep before the newline of a hard break.
    hard_trailing: Vec<Option<String>>,
    existing_prefix: Option<String>,
}

fn tokenize(src: &str, p: &Para, start: usize, end: usize, flavor: Flavor) -> Option<Tokens> {
    let bytes = src.as_bytes();
    let mut block = Block::default();
    let mut hard_trailing = Vec::new();
    let mut existing_prefix = None;
    let mut atomic = p.atomic.iter().filter(|r| r.start >= start).peekable();

    let mut text = String::new();
    let mut masked = String::new();
    let mut pos = start;
    let mut pending_gap: Option<(Gap, Option<String>)> = None;

    let flush_word = |text: &mut String,
                      masked: &mut String,
                      block: &mut Block,
                      pending_gap: &mut Option<(Gap, Option<String>)>,
                      hard_trailing: &mut Vec<Option<String>>| {
        if text.is_empty() {
            return;
        }
        if let Some((gap, trailing)) = pending_gap.take() {
            block.gaps.push(gap);
            hard_trailing.push(trailing);
        }
        let t = std::mem::take(text);
        let m = std::mem::take(masked);
        block.words.push(if t == m {
            Word::new(t)
        } else {
            Word::with_mask(t, m)
        });
    };

    while pos < end {
        if let Some(r) = atomic.peek()
            && r.start == pos
        {
            let r = atomic.next().unwrap().clone();
            if r.end > end {
                return None;
            }
            let raw = &src[r.clone()];
            // A line break inside a code span renders as a space.
            let mut collapsed = String::with_capacity(raw.len());
            let rb = raw.as_bytes();
            let mut i = 0;
            while i < rb.len() {
                if rb[i] == b'\n' {
                    let j = skip_prefix(rb, i + 1, rb.len());
                    if !collapsed.ends_with(' ') {
                        collapsed.push(' ');
                    }
                    i = j;
                } else {
                    let ch_len = utf8_len(rb[i]);
                    collapsed.push_str(&raw[i..i + ch_len]);
                    i += ch_len;
                }
            }
            masked.push('X');
            masked.extend(std::iter::repeat_n('x', collapsed.len() - 1));
            text.push_str(&collapsed);
            pos = r.end;
            continue;
        }
        let b = bytes[pos];
        if sembrance_core::is_ascii_ws(b) {
            flush_word(
                &mut text,
                &mut masked,
                &mut block,
                &mut pending_gap,
                &mut hard_trailing,
            );
            let ws_start = pos;
            while pos < end && sembrance_core::is_ascii_ws(bytes[pos]) {
                pos += 1;
            }
            let ws = &src[ws_start..pos];
            let mut gap = Gap::default();
            let mut trailing = None;
            if let Some(nl) = ws.find('\n') {
                gap.had_newline = true;
                let line_content = skip_prefix(bytes, ws_start + nl + 1, end);
                let prefix = &src[ws_start + nl + 1..line_content];
                if existing_prefix.is_none() {
                    existing_prefix = Some(prefix.to_string());
                }
                if p.hard_breaks
                    .iter()
                    .any(|h| h.start < ws_start + nl + 1 && h.end > ws_start)
                {
                    gap.forced = true;
                    trailing = Some(ws[..nl].to_string());
                }
                pos = line_content;
            }
            if !block.words.is_empty() {
                pending_gap = Some((gap, trailing));
            }
            continue;
        }
        let ch_len = utf8_len(b);
        text.push_str(&src[pos..pos + ch_len]);
        masked.push_str(&src[pos..pos + ch_len]);
        pos += ch_len;
    }
    flush_word(
        &mut text,
        &mut masked,
        &mut block,
        &mut pending_gap,
        &mut hard_trailing,
    );

    for i in 0..block.gaps.len() {
        if hazard::forbids_break(&block.words[i].text, &block.words[i + 1].text, flavor) {
            block.gaps[i].forbidden = true;
        }
    }
    if flavor == Flavor::DocTags {
        protect_tag_headers(&mut block);
    }
    Some(Tokens {
        block,
        hard_trailing,
        existing_prefix,
    })
}

/// Keep `@param {Type} name` (the tag, its type and its name) on one line.
fn protect_tag_headers(block: &mut Block) {
    const NAMED: &[&str] = &[
        "@param",
        "@arg",
        "@argument",
        "@property",
        "@prop",
        "@template",
        "@typedef",
        "@callback",
        "@member",
        "@var",
        "@tparam",
    ];
    let n = block.words.len();
    for i in 0..n {
        let w = &block.words[i].text;
        let line_start = i == 0 || block.gaps[i - 1].had_newline;
        if !line_start || !w.starts_with('@') {
            continue;
        }
        let named = NAMED.contains(&w.as_str());
        let mut k = i;
        // The tag itself.
        if k + 1 < n {
            block.gaps[k].forbidden = true;
            k += 1;
        }
        // A `{type}`, possibly with spaces inside.
        if block.words[k].text.starts_with('{') {
            while k + 1 < n && !block.words[k].text.ends_with('}') {
                block.gaps[k].forbidden = true;
                k += 1;
            }
            if named && k + 1 < n {
                block.gaps[k].forbidden = true;
            }
        }
    }
}

fn utf8_len(b: u8) -> usize {
    match b {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

fn rewrap(src: &str, p: &Para, opts: &Options, flavor: Flavor) -> Option<Edit> {
    let bytes = src.as_bytes();
    let mut start = p.content_start.unwrap_or(p.range.start).max(p.range.start);
    while start < p.range.end && matches!(bytes[start], b' ' | b'\t') {
        start += 1;
    }
    let mut end = p.range.end;
    while end > start && sembrance_core::is_ascii_ws(bytes[end - 1]) {
        end -= 1;
    }
    if start >= end {
        return None;
    }
    let first_prefix = &src[line_start(src, start)..start];
    let tokens = tokenize(src, p, start, end, flavor)?;
    let mut block = tokens.block;
    if block.words.len() < 2 {
        return None;
    }
    let prefix = tokens
        .existing_prefix
        .unwrap_or_else(|| derive_prefix(first_prefix));
    block.first_prefix_width = display_width(first_prefix);
    block.cont_prefix_width = display_width(&prefix);
    let breaks = sembrance_core::layout(&block, opts);

    let mut out = String::with_capacity(end - start + 16);
    for (i, word) in block.words.iter().enumerate() {
        if i > 0 {
            if breaks[i - 1] {
                if let Some(trailing) = &tokens.hard_trailing[i - 1] {
                    out.push_str(trailing);
                }
                out.push('\n');
                out.push_str(&prefix);
            } else {
                out.push(' ');
            }
        }
        out.push_str(&word.text);
    }
    (out != src[start..end]).then_some(Edit {
        range: start..end,
        text: out,
    })
}

#[cfg(test)]
mod tests;
