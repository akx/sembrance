//! Line and block comments: find them, group adjacent lines, strip the
//! comment syntax, rewrap the body and put the syntax back.

use std::ops::Range;

use sembrance_core::Options;
use sembrance_markdown::Flavor;
use tree_sitter::{Node, Tree};

use crate::langs::{BlockMarker, BodyFormat, LangSpec, LineMarker};
use crate::prose::width;
use crate::{Edit, Scope, godoc, skip};

struct LineComment<'a> {
    start: usize,
    end: usize,
    indent: &'a str,
    marker: &'static LineMarker,
    body: &'a str,
}

struct State {
    off: bool,
    skip_next: bool,
}

pub fn edits(src: &str, tree: &Tree, spec: &LangSpec, opts: &Options, scope: Scope) -> Vec<Edit> {
    let mut nodes = Vec::new();
    collect(tree.root_node(), spec, &mut nodes);
    let first_code = first_code_byte(tree.root_node(), spec);

    let mut out = Vec::new();
    let mut state = State {
        off: false,
        skip_next: false,
    };
    let mut group: Vec<LineComment> = Vec::new();

    let flush = |group: &mut Vec<LineComment>, out: &mut Vec<Edit>, state: &mut State| {
        if group.is_empty() {
            return;
        }
        let g = std::mem::take(group);
        if state.off || std::mem::take(&mut state.skip_next) {
            return;
        }
        if let Some(e) = line_group(src, &g, spec, opts, scope, first_code) {
            out.push(e);
        }
    };

    for range in nodes {
        let line_start = src[..range.start].rfind('\n').map_or(0, |i| i + 1);
        let indent = &src[line_start..range.start];
        let text = src[range.clone()].trim_end_matches(['\n', '\r']);
        let end = range.start + text.len();
        let own_line = indent.bytes().all(|b| b == b' ' || b == b'\t');

        let marker = spec.line_markers.iter().find(|m| text.starts_with(m.text));
        let is_line_comment = !text.contains('\n') && marker.is_some();
        if !is_line_comment {
            // A block comment (or something unrecognized).
            flush(&mut group, &mut out, &mut state);
            if !own_line || state.off || std::mem::take(&mut state.skip_next) {
                continue;
            }
            if let Some(e) = block_comment(src, range.start, end, spec, opts, scope, first_code) {
                out.push(e);
            }
            continue;
        }
        let marker = marker.unwrap();
        let body = &text[marker.text.len()..];

        // Directives, shebangs and decorations end a group and are never
        // part of one.
        let fixed = !own_line
            || range.start == 0 && text.starts_with("#!")
            || skip::is_directive(body)
            || skip::is_decoration(body)
            || body.starts_with(marker.text.chars().last().unwrap())
            // `//!+marker`, `#!`, `//=`: punctuation right after the marker.
            || body.starts_with(|c: char| c.is_ascii_punctuation() && c != '(' && c != '`');
        if fixed {
            flush(&mut group, &mut out, &mut state);
            if own_line {
                let b = body.trim();
                if b.starts_with("sembrance: off") || b.starts_with("sembrance:off") {
                    state.off = true;
                } else if b.starts_with("sembrance: on") || b.starts_with("sembrance:on") {
                    state.off = false;
                } else if b.starts_with("sembrance-ignore") || b.starts_with("sembrance: ignore") {
                    state.skip_next = true;
                }
            }
            continue;
        }
        let adjacent = group.last().is_some_and(|prev| {
            prev.marker.text == marker.text
                && prev.indent == indent
                && src[prev.end..line_start]
                    .trim_matches(['\r', '\n'])
                    .is_empty()
                && src[prev.end..line_start].matches('\n').count() == 1
        });
        if !adjacent {
            flush(&mut group, &mut out, &mut state);
        }
        group.push(LineComment {
            start: range.start,
            end,
            indent,
            marker,
            body,
        });
    }
    flush(&mut group, &mut out, &mut state);
    out
}

fn collect(node: Node, spec: &LangSpec, out: &mut Vec<Range<usize>>) {
    if spec.comment_kinds.contains(&node.kind()) {
        out.push(node.start_byte()..node.end_byte());
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect(child, spec, out);
    }
}

/// Byte offset of the first token that is not a comment.
fn first_code_byte(root: Node, spec: &LangSpec) -> usize {
    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        if !spec.comment_kinds.contains(&child.kind()) {
            return child.start_byte();
        }
    }
    usize::MAX
}

/// Is the comment ending at `end` directly followed by code (a declaration)?
fn precedes_code(src: &str, end: usize) -> bool {
    let rest = &src[end..];
    let Some(nl) = rest.find('\n') else {
        return false;
    };
    let next_line = rest[nl + 1..].lines().next().unwrap_or("");
    !next_line.trim().is_empty()
}

fn sub_options(opts: &Options, prefix_width: usize) -> Options {
    let width = match opts.width {
        sembrance_core::UNLIMITED => sembrance_core::UNLIMITED,
        w => w.saturating_sub(prefix_width).max(20),
    };
    Options {
        width,
        ..opts.clone()
    }
}

fn format_body(body: &str, format: BodyFormat, prefix_width: usize, opts: &Options) -> String {
    match format {
        BodyFormat::Markdown => {
            sembrance_markdown::format_with(body, &sub_options(opts, prefix_width), Flavor::Plain).0
        }
        BodyFormat::DocTags => format_doc_tags(body, &sub_options(opts, prefix_width)),
        BodyFormat::GoDoc => godoc::format(body, prefix_width, opts),
        BodyFormat::XmlDoc => crate::xmldoc::format(body, prefix_width, opts),
        BodyFormat::PyDoc => crate::pydoc::format(body, prefix_width, "", opts),
    }
}

/// JSDoc and friends: Markdown with `@tag` lines, except `@example` and
/// `@code … @endcode` sections, which are code.
fn format_doc_tags(body: &str, opts: &Options) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chunk = String::new();
    let mut verbatim: Option<&str> = None;
    let flush = |chunk: &mut String, out: &mut String| {
        if !chunk.is_empty() {
            out.push_str(&sembrance_markdown::format_with(chunk, opts, Flavor::DocTags).0);
            chunk.clear();
        }
    };
    for line in body.split_inclusive('\n') {
        let t = line.trim_start();
        if let Some(end) = verbatim {
            if end == "@" && t.starts_with('@') && !t.starts_with("@example") {
                // The next block tag ends an example; handle it normally.
                verbatim = None;
            } else {
                out.push_str(line);
                if end != "@" && t.contains(end) {
                    verbatim = None;
                }
                continue;
            }
        }
        if t.starts_with("@example") {
            flush(&mut chunk, &mut out);
            verbatim = Some("@");
            out.push_str(line);
        } else if t.starts_with("@code") || t.starts_with("\\code") {
            flush(&mut chunk, &mut out);
            verbatim = Some(if t.starts_with('@') {
                "@endcode"
            } else {
                "\\endcode"
            });
            out.push_str(line);
        } else {
            chunk.push_str(line);
        }
    }
    flush(&mut chunk, &mut out);
    out
}

#[allow(clippy::too_many_arguments)]
fn line_group(
    src: &str,
    g: &[LineComment],
    spec: &LangSpec,
    opts: &Options,
    scope: Scope,
    first_code: usize,
) -> Option<Edit> {
    let marker = g[0].marker;
    let last_end = g.last().unwrap().end;
    let doc = marker.doc || spec.doc_by_position && precedes_code(src, last_end);
    if scope == Scope::DocOnly && !doc {
        return None;
    }
    let bodies: Vec<&str> = g.iter().map(|c| c.body).collect();
    if should_skip(&bodies, g[0].start, first_code) {
        return None;
    }
    // Most comments put one space after the marker; a tab after it is
    // part of the body (Go code blocks).
    let spaced = bodies.iter().any(|b| b.starts_with(' '));
    let stripped: Vec<&str> = bodies
        .iter()
        .map(|b| b.strip_prefix(' ').unwrap_or(b).trim_end())
        .collect();
    let body = stripped.join("\n");
    let indent = g[0].indent;
    let prefix_width = width(indent) + marker.text.len() + usize::from(spaced);
    let new_body = format_body(&body, marker.format, prefix_width, opts);
    if new_body == body {
        return None;
    }
    let nl = if src[last_end..].starts_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut text = String::new();
    for (i, line) in new_body.split('\n').enumerate() {
        if i > 0 {
            text.push_str(nl);
            text.push_str(indent);
        }
        text.push_str(marker.text);
        if spaced && !line.is_empty() && !line.starts_with('\t') {
            text.push(' ');
        }
        text.push_str(line);
    }
    Some(Edit {
        range: g[0].start..last_end,
        text,
    })
}

fn should_skip(bodies: &[&str], start: usize, first_code: usize) -> bool {
    let joined = bodies.join("\n");
    (start < first_code && skip::mentions_license(&joined))
        || joined.contains("SPDX-License-Identifier")
        || skip::is_commented_code(bodies.iter().copied())
}

#[allow(clippy::too_many_arguments)]
fn block_comment(
    src: &str,
    start: usize,
    end: usize,
    spec: &LangSpec,
    opts: &Options,
    scope: Scope,
    first_code: usize,
) -> Option<Edit> {
    let text = &src[start..end];
    // Only multi-line block comments: a one-line `/* … */` stays as it is.
    if !text.contains('\n') {
        return None;
    }
    let marker: &BlockMarker = spec
        .block_markers
        .iter()
        .find(|m| text.starts_with(m.open) && text.ends_with(m.close))?;
    // `/***` or `/*!!` banners.
    let after_open = &text[marker.open.len()..];
    if after_open.starts_with(['*', '!', '=', '-']) && !after_open.starts_with("*/") {
        return None;
    }
    let doc = marker.doc || spec.doc_by_position && precedes_code(src, end);
    if scope == Scope::DocOnly && !doc {
        return None;
    }
    let crlf = text.contains("\r\n");
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let n = lines.len();
    let first_rest = &lines[0][marker.open.len()..];
    let last_raw = &lines[n - 1][..lines[n - 1].len() - marker.close.len()];
    let middle = &lines[1..n - 1];

    let last_has_body = !matches!(last_raw.trim(), "" | "*");
    let mut body_lines: Vec<&str> = middle.to_vec();
    if last_has_body {
        body_lines.push(last_raw);
    }
    let star = body_lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with('*'));
    // The prefix of each continuation line, and the bodies without it.
    let (prefix, bodies): (String, Vec<&str>) = if star {
        let sample = body_lines
            .iter()
            .find(|l| !l.trim().is_empty())
            .copied()
            .unwrap_or(" * ");
        let ws = &sample[..sample.len() - sample.trim_start().len()];
        let bodies = body_lines
            .iter()
            .map(|l| {
                let t = l.trim_start();
                let t = t.strip_prefix('*').unwrap_or(t);
                t.strip_prefix(' ').unwrap_or(t).trim_end()
            })
            .collect();
        (format!("{ws}* "), bodies)
    } else {
        let common = body_lines
            .iter()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.len() - l.trim_start().len())
            .min()
            .unwrap_or(0);
        let sample = body_lines
            .iter()
            .find(|l| !l.trim().is_empty())
            .copied()
            .unwrap_or("");
        let ws = sample.get(..common).unwrap_or("").to_string();
        let bodies = body_lines
            .iter()
            .map(|l| l.get(common..).unwrap_or("").trim_end())
            .collect();
        (ws, bodies)
    };
    let first_body = first_rest.trim();
    let mut all: Vec<&str> = Vec::new();
    if !first_body.is_empty() {
        all.push(first_body);
    }
    all.extend(bodies.iter().copied());
    if all.iter().any(|b| skip::is_directive(b)) || should_skip(&all, start, first_code) {
        return None;
    }
    let body = all.join("\n");
    let prefix_width = width(&prefix);
    let new_body = format_body(&body, marker.format, prefix_width, opts);
    if new_body == body {
        return None;
    }

    let nl = if crlf { "\r\n" } else { "\n" };
    let mut new_lines: Vec<&str> = new_body.split('\n').collect();
    let mut out = String::new();
    if first_body.is_empty() {
        out.push_str(lines[0]);
    } else {
        out.push_str(marker.open);
        out.push(' ');
        out.push_str(new_lines.remove(0));
    }
    for line in &new_lines {
        out.push_str(nl);
        // `prefix` already includes the line's indentation.
        if line.is_empty() {
            out.push_str(prefix.trim_end());
        } else {
            out.push_str(&prefix);
            out.push_str(line);
        }
    }
    if last_has_body {
        out.push(' ');
        out.push_str(marker.close);
    } else {
        out.push_str(nl);
        out.push_str(lines[n - 1]);
    }
    Some(Edit {
        range: start..end,
        text: out,
    })
}
