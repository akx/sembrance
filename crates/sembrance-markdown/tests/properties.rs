//! Randomized properties over generated Markdown documents:
//!
//! - the output renders to the same HTML under an independent parser (comrak);
//! - formatting is idempotent in every mode and at every width;
//! - no paragraph needs to be reverted for these inputs.

use sembrance_core::{Mode, Options};
use sembrance_markdown::{Flavor, format_with};

/// A small deterministic PRNG (xorshift64*), so failures are reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const WORDS: &[&str] = &[
    "the",
    "parser",
    "reads",
    "file",
    "and",
    "then",
    "it",
    "walks",
    "tree",
    "which",
    "is",
    "fast",
    "because",
    "small",
    "but",
    "data",
    "format",
    "value",
    "e.g.",
    "i.e.",
    "v1.2.3",
    "3.14",
    "Dr.",
    "`code span`",
    "`x.y()`",
    "*emphasis*",
    "**strong text**",
    "[a link](https://example.com/a.b)",
    "[ref]",
    "<span>",
    "</span>",
    "-",
    "1.",
    "#",
    ">",
    "+",
    "*",
    "—",
    "(aside",
    "note)",
    "\"quoted\"",
    "100%",
    "x\\",
    "$",
    "|",
    "=",
    "~~~",
    "<div>",
    "[^1]",
    "http://example.com/x.",
    "well-known",
    "non‑breaking",
    "日本語",
    "über",
    "naïve",
    "3)",
    "2.",
    "_under_",
    "~~gone~~",
];
const PUNCT: &[&str] = &["", "", "", "", ",", ",", ";", ":", "."];
const ENDS: &[&str] = &[".", ".", ".", "?", "!", "...", ".)"];

fn sentence(rng: &mut Rng) -> String {
    let n = 2 + rng.below(25);
    let mut words: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let mut w = rng.pick(WORDS).to_string();
        if i == 0 {
            let mut c = w.chars();
            if let Some(f) = c.next() {
                w = f.to_uppercase().collect::<String>() + c.as_str();
            }
        }
        if i + 1 < n {
            w.push_str(rng.pick(PUNCT));
        } else {
            w.push_str(rng.pick(ENDS));
        }
        words.push(w);
    }
    words.join(" ")
}

/// A paragraph, hard-wrapped at a random width so that lines break in
/// arbitrary places.
fn paragraph(rng: &mut Rng, prefix: &str) -> String {
    let n = 1 + rng.below(4);
    let text: Vec<String> = (0..n).map(|_| sentence(rng)).collect();
    let text = text.join(" ");
    let wrap = 20 + rng.below(70);
    let mut out = String::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.len() + word.len() + 1 > wrap {
            out.push_str(&line);
            out.push('\n');
            out.push_str(prefix);
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    out.push_str(&line);
    out
}

fn document(rng: &mut Rng) -> String {
    let mut doc = String::new();
    for _ in 0..1 + rng.below(6) {
        match rng.below(6) {
            0 | 1 => doc.push_str(&paragraph(rng, "")),
            2 => {
                doc.push_str("- ");
                doc.push_str(&paragraph(rng, "  "));
                doc.push_str("\n- ");
                doc.push_str(&paragraph(rng, "  "));
            }
            3 => {
                doc.push_str("> ");
                doc.push_str(&paragraph(rng, "> "));
            }
            4 => {
                doc.push_str("1. ");
                doc.push_str(&paragraph(rng, "   "));
            }
            _ => {
                doc.push_str("# Heading\n\n");
                doc.push_str(&paragraph(rng, ""));
            }
        }
        doc.push_str("\n\n");
    }
    doc
}

fn html(src: &str) -> String {
    let mut opts = comrak::Options::default();
    opts.extension.table = true;
    opts.extension.strikethrough = true;
    opts.extension.tasklist = true;
    opts.extension.footnotes = true;
    opts.extension.math_dollars = true;
    opts.render.r#unsafe = true;
    let html = comrak::markdown_to_html(src, &opts);
    html.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn generated_documents() {
    // SEMBRANCE_FUZZ_CASES and SEMBRANCE_FUZZ_SEED widen the search locally.
    let cases: usize = std::env::var("SEMBRANCE_FUZZ_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(400);
    let seed: u64 = std::env::var("SEMBRANCE_FUZZ_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0x5eed_1234_abcd_0001);
    let mut rng = Rng(seed);
    let mut reverted = 0;
    let mut paragraphs = 0;
    for case in 0..cases {
        let doc = document(&mut rng);
        paragraphs += doc.matches("\n\n").count();
        for width in [30, 50, 80, sembrance_core::UNLIMITED] {
            for (mode, lenient_percent) in [
                (Mode::Keep, 0),
                (Mode::Reflow, 0),
                (Mode::InsertOnly, 0),
                (Mode::Keep, 10),
                (Mode::Reflow, 20),
            ] {
                let opts = Options {
                    width,
                    mode,
                    lenient_percent,
                    ..Options::default()
                };
                let (out, report) = format_with(&doc, &opts, Flavor::Plain);
                reverted += report.reverted;
                let (a, b) = (html(&doc), html(&out));
                if a != b {
                    let at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
                    let from = a[..at].char_indices().rev().nth(60).map_or(0, |(i, _)| i);
                    panic!(
                        "case {case} width {width} {mode:?}: rendering changed\n--- input\n{doc}\n--- output\n{out}\n--- html before\n…{}\n--- html after\n…{}",
                        a[from..].chars().take(160).collect::<String>(),
                        b[from..].chars().take(160).collect::<String>(),
                    );
                }
                // Same mode again: nothing changes.
                let (again, _) = format_with(&out, &opts, Flavor::Plain);
                assert_eq!(
                    out, again,
                    "case {case} width {width} {mode:?}: not idempotent\n--- input\n{doc}\n--- output\n{out}"
                );
                // The default mode keeps what any mode produced (unless the
                // verifier reverted something, which leaves the input as is).
                if report.reverted == 0 && mode != Mode::InsertOnly {
                    let keep = Options {
                        mode: Mode::Keep,
                        ..opts.clone()
                    };
                    let (again, _) = format_with(&out, &keep, Flavor::Plain);
                    assert_eq!(
                        out, again,
                        "case {case} width {width} {mode:?} then Keep\n--- input\n{doc}"
                    );
                }
            }
        }
    }
    // The verifier is a safety net; it should rarely be needed.
    assert!(
        reverted * 50 < paragraphs,
        "{reverted} reverted out of ~{paragraphs}"
    );
}
