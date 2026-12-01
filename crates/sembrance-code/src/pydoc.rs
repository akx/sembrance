//! Python docstring bodies: plain prose, reStructuredText, Google and NumPy
//! style, told apart by indentation and line shapes rather than by parsing.
//!
//! Untouched: doctests (`>>>`), literal blocks after `::`, directives
//! (`.. note::`), section underlines and their titles, tables.
//! Field-list entries (`:param x:`), Google entries (`x (int): ...`) and
//! bullets are paragraphs of their own, rewrapped with a hanging indent.

use sembrance_core::Options;

use crate::prose::{basic_hazard, indent_len, list_marker, width, wrap_paragraph};

const GOOGLE_SECTIONS: &[&str] = &[
    "Args:",
    "Arguments:",
    "Attributes:",
    "Example:",
    "Examples:",
    "Keyword Args:",
    "Keyword Arguments:",
    "Methods:",
    "Note:",
    "Notes:",
    "Other Parameters:",
    "Parameters:",
    "Return:",
    "Returns:",
    "Raise:",
    "Raises:",
    "References:",
    "See Also:",
    "Todo:",
    "Warning:",
    "Warnings:",
    "Warns:",
    "Yield:",
    "Yields:",
];

fn hazard(prev: &str, next: &str) -> bool {
    basic_hazard(prev, next)
        || prev.ends_with("::")
        || next.starts_with(">>>")
        || next.starts_with("..")
        || next.starts_with(':')
        || next.starts_with('|')
        || GOOGLE_SECTIONS
            .iter()
            .any(|s| s.split(' ').next() == Some(next))
}

/// Whether a line starts an entry that is its own paragraph; returns the
/// hanging indent to use for new continuation lines.
fn item(text: &str) -> Option<usize> {
    // NumPy `name : type`: the description is the indented block below it.
    if numpy_entry(text) {
        return Some(0);
    }
    if let Some(m) = list_marker(text) {
        return Some(m);
    }
    if text.starts_with("#. ") {
        return Some(3);
    }
    // reST field: `:param x: text`.
    if text.starts_with(':') && text[1..].contains(": ")
        || text.starts_with(':') && text.ends_with(':')
    {
        return Some(4);
    }
    // Google entry `name (type): text`.
    if let Some((head, _)) = text.split_once(':') {
        let name = head.split(" (").next().unwrap_or(head).trim_end();
        let is_name = !name.is_empty()
            && name.split_whitespace().count() <= 2
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || "_*, .".contains(c))
            && !name.ends_with('.');
        if is_name && text[head.len()..].starts_with(": ") {
            return Some(4);
        }
    }
    None
}

fn numpy_entry(text: &str) -> bool {
    text.split_once(" : ").is_some_and(|(name, _)| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || "_*, ".contains(c))
    }) || text.ends_with(" :")
}

fn is_underline(text: &str) -> bool {
    let t = text.trim();
    let Some(c) = t.chars().next() else {
        return false;
    };
    t.len() >= 3 && "=-~^*+#`'\".:_".contains(c) && t.chars().all(|x| x == c)
}

fn is_fixed(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with(">>>")
        || t.starts_with(".. ")
        || t.starts_with('+') && t.contains("--")
        || t.starts_with('|')
        || is_underline(t)
}

/// Format the content of a docstring (between the quotes).
///
/// `first_col` is the display column where line 0's text starts (after the
/// opening quotes).
pub fn format(content: &str, first_col: usize, default_indent: &str, opts: &Options) -> String {
    let lines: Vec<&str> = content.split('\n').collect();
    let n = lines.len();
    let blank = |i: usize| lines[i].trim().is_empty();
    // Line 0 sits after the quotes; treat it as indented like the body.
    let body_indent: &str = lines[1..]
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| &l[..indent_len(l)])
        .min_by_key(|s| s.len())
        .unwrap_or(default_indent);
    let indent = |i: usize| {
        if i == 0 {
            body_indent.len()
        } else {
            indent_len(lines[i])
        }
    };
    let indent_str = |i: usize| {
        if i == 0 {
            body_indent
        } else {
            &lines[i][..indent_len(lines[i])]
        }
    };
    let text = |i: usize| lines[i].trim();

    let mut out: Vec<String> = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        if blank(i) {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }
        // Doctests run until a blank line.
        if text(i).starts_with(">>>") {
            while i < n && !blank(i) {
                out.push(lines[i].to_string());
                i += 1;
            }
            continue;
        }
        // Directives and their indented bodies.
        if text(i).starts_with(".. ") {
            let base = indent(i);
            out.push(lines[i].to_string());
            i += 1;
            while i < n && (blank(i) || indent(i) > base) {
                out.push(lines[i].to_string());
                i += 1;
            }
            continue;
        }
        // Section titles with underlines, tables, other fixed lines.
        if is_fixed(lines[i]) || i + 1 < n && is_underline(lines[i + 1]) {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }

        let base = indent(i);
        let entry = item(text(i));
        let standalone = numpy_entry(text(i));
        let mut cont_indent: Option<usize> = None;
        let mut j = i + 1;
        while j < n && !standalone {
            if blank(j) || is_fixed(lines[j]) || j + 1 < n && is_underline(lines[j + 1]) {
                break;
            }
            if text(j - 1).ends_with("::") {
                break;
            }
            let ind = indent(j);
            match cont_indent {
                None if ind > base => {
                    // A hanging indent continues an entry; for plain text it
                    // starts an indented block (a definition or quote).
                    if entry.is_none() {
                        break;
                    }
                    cont_indent = Some(ind);
                }
                None if ind == base => {
                    if entry.is_some() || item(text(j)).is_some() {
                        break;
                    }
                    cont_indent = Some(ind);
                }
                None => break,
                Some(c) => {
                    if ind != c || ind == base && item(text(j)).is_some() {
                        break;
                    }
                }
            }
            j += 1;
        }

        let texts: Vec<&str> = (i..j).map(text).collect();
        let first_ws = indent_str(i);
        let cont_ws: String = match (j > i + 1, entry) {
            (true, _) => indent_str(i + 1).to_string(),
            (false, Some(hang)) => format!("{}{}", indent_str(i), " ".repeat(hang)),
            (false, None) => indent_str(i).to_string(),
        };
        let first_width = if i == 0 { first_col } else { width(first_ws) };
        let wrapped = wrap_paragraph(&texts, first_width, width(&cont_ws), opts, &hazard);
        for (k, t) in wrapped.into_iter().enumerate() {
            let ws = if k == 0 {
                if i == 0 { "" } else { first_ws }
            } else {
                cont_ws.as_str()
            };
            out.push(format!("{ws}{t}"));
        }

        // A paragraph ending in `::` introduces a literal block.
        let ends_literal = text(j - 1).ends_with("::");
        i = j;
        if ends_literal {
            while i < n && (blank(i) || indent(i) > base) {
                out.push(lines[i].to_string());
                i += 1;
            }
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(s: &str) -> String {
        format(s, 7, "    ", &Options::default())
    }

    #[test]
    fn summary_and_body() {
        assert_eq!(
            fmt("Do a thing. Quickly.\n\n    More text here. And more.\n    "),
            "Do a thing.\n    Quickly.\n\n    More text here.\n    And more.\n    "
        );
    }

    #[test]
    fn google_style() {
        let src = "Summary.\n\n    Args:\n        path (str): The path. It must exist.\n        mode (int): The mode, which is\n            usually zero.\n\n    Returns:\n        The result. Or None.\n    ";
        assert_eq!(
            fmt(src),
            "Summary.\n\n    Args:\n        path (str): The path.\n            It must exist.\n        mode (int): The mode, which is usually zero.\n\n    Returns:\n        The result.\n        Or None.\n    "
        );
    }

    #[test]
    fn numpy_style() {
        let src = "Summary.\n\n    Parameters\n    ----------\n    x : int\n        The value. Must be positive.\n    ";
        assert_eq!(
            fmt(src),
            "Summary.\n\n    Parameters\n    ----------\n    x : int\n        The value.\n        Must be positive.\n    "
        );
    }

    #[test]
    fn rest_fields_and_literals() {
        let src = "Summary.\n\n    :param x: The value. Must be positive.\n    :returns: Nothing.\n\n    Example::\n\n        do(x). then(y).\n\n    >>> f(1). g()\n    2\n    ";
        assert_eq!(
            fmt(src),
            "Summary.\n\n    :param x: The value.\n        Must be positive.\n    :returns: Nothing.\n\n    Example::\n\n        do(x). then(y).\n\n    >>> f(1). g()\n    2\n    "
        );
    }

    #[test]
    fn bullets_and_directives() {
        let src = "Summary.\n\n    - First. Item.\n    - Second item.\n\n    .. note::\n       Not touched. At all.\n    ";
        assert_eq!(
            fmt(src),
            "Summary.\n\n    - First.\n      Item.\n    - Second item.\n\n    .. note::\n       Not touched. At all.\n    "
        );
    }

    #[test]
    fn hard_wrapped_docstring() {
        let src = "Return the frobnicated value of the input, which is computed by\n    looking it up. Raises if missing.\n    ";
        assert_eq!(
            fmt(src),
            "Return the frobnicated value of the input,\n    which is computed by looking it up.\n    Raises if missing.\n    "
        );
    }
}
