//! C# XML documentation comments (`/// <summary>…</summary>`).
//!
//! Lines that hold only tags stay as they are; the text between them is
//! rewrapped paragraph by paragraph. `<code>` blocks are left untouched.

use sembrance_core::Options;

use crate::prose::{width, wrap_paragraph};

fn tag_only(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('<') && t.ends_with('>') && !t[1..t.len() - 1].contains(['<', '>'])
}

pub fn format(body: &str, prefix_width: usize, opts: &Options) -> String {
    let lines: Vec<&str> = body.split('\n').collect();
    let n = lines.len();
    let mut out: Vec<String> = Vec::with_capacity(n);
    let blank = |i: usize| lines[i].trim().is_empty();
    let mut i = 0;
    while i < n {
        if blank(i) || tag_only(lines[i]) {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }
        let t = lines[i].trim_start();
        if (t.starts_with("<code") || t.starts_with("<example")) && !t.contains("</code>") {
            let close = if t.starts_with("<code") {
                "</code>"
            } else {
                "</example>"
            };
            while i < n {
                out.push(lines[i].to_string());
                i += 1;
                if lines[i - 1].contains(close) {
                    break;
                }
            }
            continue;
        }
        let mut j = i + 1;
        while j < n
            && !blank(j)
            && !tag_only(lines[j])
            && !lines[j].trim_start().starts_with("<code")
        {
            j += 1;
        }
        let indent = &lines[i][..lines[i].len() - lines[i].trim_start().len()];
        let texts: Vec<&str> = lines[i..j].iter().map(|l| l.trim()).collect();
        let w = prefix_width + width(indent);
        for line in wrap_paragraph(&texts, w, w, opts, &|_, _| false) {
            out.push(format!("{indent}{line}"));
        }
        i = j;
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_doc() {
        let body = "<summary>\nSums the values. Returns <see cref=\"int\"/> zero if empty.\n</summary>\n<param name=\"xs\">The values. Any order.</param>\n<code>\nvar x = Sum(a. b);\n</code>";
        assert_eq!(
            format(body, 4, &Options::default()),
            "<summary>\nSums the values.\nReturns <see cref=\"int\"/> zero if empty.\n</summary>\n<param name=\"xs\">The values.\nAny order.</param>\n<code>\nvar x = Sum(a. b);\n</code>"
        );
    }
}
