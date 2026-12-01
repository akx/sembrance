//! Safety check after editing source code: the program must be unchanged.
//!
//! We compare the sequence of leaf tokens of the old and new syntax trees,
//! with comments collapsed (a comment group may gain or lose lines) and
//! docstring-capable strings compared by kind only.

use tree_sitter::{Node, Tree};

use crate::langs::LangSpec;

pub fn signature(tree: &Tree, src: &str, spec: &LangSpec) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    walk(tree.root_node(), src, spec, &mut out);
    (out, tree.root_node().has_error())
}

fn walk(node: Node, src: &str, spec: &LangSpec, out: &mut Vec<String>) {
    let kind = node.kind();
    if spec.comment_kinds.contains(&kind) {
        if out.last().map(String::as_str) != Some("<comment>") {
            out.push("<comment>".into());
        }
        return;
    }
    if spec.opaque_kinds.contains(&kind) {
        out.push(format!("<{kind}>"));
        return;
    }
    if node.child_count() == 0 {
        out.push(format!("{kind}:{}", &src[node.byte_range()]));
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(child, src, spec, out);
    }
}
