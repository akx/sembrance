//! Python docstrings: the first statement of a module, class or function
//! body, when it is a plain (non-f, non-bytes) triple-quoted string.

use sembrance_core::Options;
use tree_sitter::{Node, Tree};

use crate::prose::width;
use crate::{Edit, pydoc};

pub fn edits(src: &str, tree: &Tree, opts: &Options) -> Vec<Edit> {
    let mut out = Vec::new();
    visit(tree.root_node(), src, opts, &mut out);
    out
}

fn visit(node: Node, src: &str, opts: &Options, out: &mut Vec<Edit>) {
    let body = match node.kind() {
        "module" => Some(node),
        "function_definition" | "class_definition" => node.child_by_field_name("body"),
        _ => None,
    };
    if let Some(body) = body
        && let Some(e) = docstring_of(body, src, opts)
    {
        out.push(e);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        visit(child, src, opts, out);
    }
}

fn docstring_of(body: Node, src: &str, opts: &Options) -> Option<Edit> {
    let mut cursor = body.walk();
    let first = body
        .named_children(&mut cursor)
        .find(|c| c.kind() != "comment")?;
    if first.kind() != "expression_statement" || first.named_child_count() != 1 {
        return None;
    }
    let string = first.named_child(0)?;
    if string.kind() != "string" {
        return None;
    }
    let start = string.child(0)?;
    let end = string.child(string.child_count() - 1)?;
    if start.kind() != "string_start" || end.kind() != "string_end" {
        return None;
    }
    let opener = &src[start.byte_range()];
    let prefix = opener.trim_end_matches(['"', '\'']).to_ascii_lowercase();
    if !(opener.ends_with("\"\"\"") || opener.ends_with("'''"))
        || prefix.contains('f')
        || prefix.contains('b')
    {
        return None;
    }
    let content_range = start.end_byte()..end.start_byte();
    let content = &src[content_range.clone()];
    // A one-line docstring stays on one line.
    if !content.contains('\n') {
        return None;
    }
    if content.contains("sembrance: off") || content.contains("sembrance-ignore") {
        return None;
    }
    let crlf = content.contains("\r\n");
    let normalized = if crlf {
        content.replace("\r\n", "\n")
    } else {
        content.to_string()
    };
    let line_start = src[..string.start_byte()].rfind('\n').map_or(0, |i| i + 1);
    let first_col = width(&src[line_start..start.end_byte()]);
    let line = &src[line_start..string.start_byte()];
    let quote_indent = &line[..line.len() - line.trim_start().len()];
    let mut new = pydoc::format(&normalized, first_col, quote_indent, opts);
    if new == normalized {
        return None;
    }
    if crlf {
        new = new.replace('\n', "\r\n");
    }
    Some(Edit {
        range: content_range,
        text: new,
    })
}
