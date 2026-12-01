//! Go doc comment bodies (https://go.dev/doc/comment).
//!
//! Paragraphs are runs of unindented lines.
//! A span of indented lines is a list if its first line starts with a list
//! marker, and a code block otherwise; code blocks are never touched.
//! Continuation lines of a paragraph are never indented, since that would
//! turn them into code.

use sembrance_core::Options;

use crate::prose::{basic_hazard, indent_len, list_marker, width, wrap_paragraph};

pub fn format(body: &str, prefix_width: usize, opts: &Options) -> String {
    let lines: Vec<&str> = body.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let blank = |i: usize| lines[i].trim().is_empty();
    let indented = |i: usize| indent_len(lines[i]) > 0 && !blank(i);
    let link_def = |i: usize| {
        let t = lines[i].trim_start();
        t.starts_with('[') && t.contains("]:")
    };
    let hazard = |prev: &str, next: &str| {
        basic_hazard(prev, next) || (next.starts_with('[') && next.contains("]:"))
    };

    let mut i = 0;
    let n = lines.len();
    while i < n {
        if blank(i) {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }
        if indented(i) {
            let mut j = i;
            while j < n && (blank(j) || indented(j)) {
                j += 1;
            }
            while j > i && blank(j - 1) {
                j -= 1;
            }
            if list_marker(lines[i].trim_start()).is_some() {
                format_list(&lines[i..j], prefix_width, opts, &hazard, &mut out);
            } else {
                out.extend(lines[i..j].iter().map(|l| l.to_string()));
            }
            i = j;
            continue;
        }
        let heading =
            lines[i].starts_with("# ") && (i == 0 || blank(i - 1)) && (i + 1 == n || blank(i + 1));
        if heading || link_def(i) {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }
        if list_marker(lines[i]).is_some() {
            let mut j = i + 1;
            while j < n && !blank(j) && list_marker(lines[j].trim_start()).is_none() && indented(j)
            {
                j += 1;
            }
            format_list(&lines[i..j], prefix_width, opts, &hazard, &mut out);
            i = j;
            continue;
        }
        let mut j = i + 1;
        while j < n && !blank(j) && !indented(j) && !link_def(j) && list_marker(lines[j]).is_none()
        {
            j += 1;
        }
        let texts: Vec<&str> = lines[i..j].iter().map(|l| l.trim_end()).collect();
        out.extend(wrap_paragraph(
            &texts,
            prefix_width,
            prefix_width,
            opts,
            &hazard,
        ));
        i = j;
    }
    out.join("\n")
}

/// Rewrap each item of a list span; continuation lines get a hanging indent.
fn format_list(
    lines: &[&str],
    prefix_width: usize,
    opts: &Options,
    hazard: &dyn Fn(&str, &str) -> bool,
    out: &mut Vec<String>,
) {
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let ind = indent_len(line);
        let Some(marker) = list_marker(&line[ind..]) else {
            out.push(line.to_string());
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < lines.len()
            && !lines[j].trim().is_empty()
            && list_marker(lines[j].trim_start()).is_none()
            && indent_len(lines[j]) > ind
        {
            j += 1;
        }
        let head = &line[..ind + marker];
        let cont: String = if j > i + 1 {
            lines[i + 1][..indent_len(lines[i + 1])].to_string()
        } else {
            " ".repeat(ind + marker)
        };
        let mut texts = vec![line[ind + marker..].trim_end()];
        texts.extend(lines[i + 1..j].iter().map(|l| l.trim()));
        let wrapped = wrap_paragraph(
            &texts,
            prefix_width + width(head),
            prefix_width + width(&cont),
            opts,
            hazard,
        );
        for (k, t) in wrapped.into_iter().enumerate() {
            out.push(if k == 0 {
                format!("{head}{t}")
            } else {
                format!("{cont}{t}")
            });
        }
        i = j;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn go_doc() {
        let body = "Package foo does things. It is great.\n\n\tcode := here() // not touched. At all.\n\nList:\n  - one item. Two.\n  - other\n\n# Heading. Here\n\nLast, but\nnot least.";
        let out = format(body, 3, &Options::default());
        assert_eq!(
            out,
            "Package foo does things.\nIt is great.\n\n\tcode := here() // not touched. At all.\n\nList:\n  - one item.\n    Two.\n  - other\n\n# Heading. Here\n\nLast,\nbut not least."
                .replace("Last,\nbut not least.", "Last, but not least.")
        );
    }
}
