//! Render equivalence: the document must parse to the same events before and
//! after rewrapping, with soft breaks and whitespace runs treated as one space,
//! and render to the same HTML (modulo whitespace) under comrak, which
//! follows GitHub's cmark-gfm. Two independent parsers catch the corner cases
//! where they disagree, such as lenient GFM table detection.

use pulldown_cmark::{Event, Parser, Tag};

use crate::parser_options;

pub fn same_rendering(a: &str, b: &str) -> bool {
    signature(a) == signature(b) && gfm_html(a) == gfm_html(b)
}

fn gfm_html(src: &str) -> String {
    let mut opts = comrak::Options::default();
    opts.extension.table = true;
    opts.extension.strikethrough = true;
    opts.extension.tasklist = true;
    opts.extension.footnotes = true;
    opts.extension.math_dollars = true;
    opts.extension.front_matter_delimiter = Some("---".into());
    opts.render.r#unsafe = true;
    collapse_ws(&comrak::markdown_to_html(src, &opts))
}

pub fn signature(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut Vec<String>| {
        if !text.is_empty() {
            out.push(collapse_ws(text));
            text.clear();
        }
    };
    for event in Parser::new_ext(src, parser_options()) {
        match event {
            Event::Text(t) => text.push_str(&t),
            Event::SoftBreak => text.push(' '),
            // In code spans and TeX math, a line break is just whitespace.
            Event::Code(t) | Event::InlineMath(t) | Event::DisplayMath(t) => {
                flush(&mut text, &mut out);
                out.push(format!("`{}`", collapse_ws(&t)));
            }
            // Reference labels and titles may span lines; whitespace in
            // them is normalized by CommonMark.
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            })
            | Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                flush(&mut text, &mut out);
                out.push(format!(
                    "link {link_type:?} {dest_url} {} {}",
                    collapse_ws(&title),
                    collapse_ws(&id).to_lowercase()
                ));
            }
            other => {
                flush(&mut text, &mut out);
                out.push(format!("{other:?}"));
            }
        }
    }
    flush(&mut text, &mut out);
    out
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for c in s.chars() {
        if c.is_ascii_whitespace() {
            if !in_ws {
                out.push(' ');
            }
            in_ws = true;
        } else {
            out.push(c);
            in_ws = false;
        }
    }
    out
}
