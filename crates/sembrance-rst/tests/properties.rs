//! Randomized properties over generated reST documents:
//!
//! - only whitespace changes;
//! - formatting is idempotent in every mode and at every width;
//! - the scanner's own verification never has to revert a paragraph, so the
//!   hazards catch everything it can see.
//!
//! The docutils oracle (`scripts/rst_oracle.py`) checks real documents.

use sembrance_core::{Mode, Options};
use sembrance_rst::{format, format_with_report};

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
    "value",
    "e.g.",
    "v1.2.3",
    "Dr.",
    "``code span``",
    "``x.y()``",
    "*emphasis*",
    "**strong**",
    ":func:`os.path.join`",
    ":ref:`label <target>`",
    "`a link <https://example.com/a.b>`_",
    "[1]_",
    "|sub|",
    "-",
    "--",
    "---",
    "----",
    "*",
    "+",
    "1.",
    "#.",
    "(a)",
    "::",
    ":",
    ":param:",
    ":x:",
    "..",
    ".. note::",
    "|",
    ">>>",
    "+---+",
    "====",
    "x\\",
    "—",
    "(aside",
    "note)",
    "well-known",
    "über",
    "日本語",
    "A.",
    "i.",
    "->",
];
const PUNCT: &[&str] = &["", "", "", "", ",", ",", ";", ":", "."];
const ENDS: &[&str] = &[".", ".", ".", "?", "!", "::", ".)"];

fn sentence(rng: &mut Rng) -> String {
    let n = 2 + rng.below(20);
    let mut words: Vec<String> = Vec::with_capacity(n);
    for i in 0..n {
        let mut w = rng.pick(WORDS).to_string();
        if i == 0 {
            w = "Then".into();
        }
        w.push_str(if i + 1 < n {
            rng.pick(PUNCT)
        } else {
            rng.pick(ENDS)
        });
        words.push(w);
    }
    words.join(" ")
}

/// A paragraph hard-wrapped at a random width; `first` is the text before
/// it on its first line, `prefix` the continuation prefix.
fn paragraph(rng: &mut Rng, prefix: &str) -> String {
    let n = 1 + rng.below(3);
    let text: Vec<String> = (0..n).map(|_| sentence(rng)).collect();
    let text = text.join(" ").replace(":: ", ": ");
    let wrap = 20 + rng.below(60);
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
        let p = match rng.below(11) {
            0 | 1 => paragraph(rng, ""),
            2 => format!("- {}\n- {}", paragraph(rng, "  "), paragraph(rng, "  ")),
            3 => format!("1. {}\n2. {}", paragraph(rng, "   "), paragraph(rng, "   ")),
            4 => format!(
                ":field: {}\n:other: {}",
                paragraph(rng, "   "),
                paragraph(rng, "    ")
            ),
            5 => format!("Term\n   {}", paragraph(rng, "   ")),
            6 => format!(
                ".. note:: {}\n\n   {}",
                paragraph(rng, "   "),
                paragraph(rng, "   ")
            ),
            7 => format!(".. versionchanged:: 3.4\n   {}", paragraph(rng, "   ")),
            8 => format!("    {}", paragraph(rng, "    ")),
            9 => format!(".. [1] {}", paragraph(rng, "   ")),
            _ => format!("Title\n=====\n\n{}", paragraph(rng, "")),
        };
        doc.push_str(&p);
        doc.push_str("\n\n");
    }
    doc
}

fn collapsed(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn generated_documents() {
    let cases: usize = std::env::var("SEMBRANCE_FUZZ_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(400);
    let seed: u64 = std::env::var("SEMBRANCE_FUZZ_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0x5eed_1234_abcd_0002);
    let mut rng = Rng(seed);
    for case in 0..cases {
        let doc = document(&mut rng);
        for width in [30, 50, 80, sembrance_core::UNLIMITED] {
            for (mode, lenient_percent) in [
                (Mode::Keep, 0),
                (Mode::Reflow, 0),
                (Mode::InsertOnly, 0),
                (Mode::Keep, 10),
            ] {
                let opts = Options {
                    width,
                    mode,
                    lenient_percent,
                    ..Options::default()
                };
                let (out, report) = format_with_report(&doc, &opts);
                if report.reverted > 0 {
                    let (raw, diff) = sembrance_rst::debug_unverified(&doc, &opts);
                    let (a, b) = diff.unwrap_or_default();
                    panic!(
                        "case {case} width {width} {mode:?}: reverted {:?}\n--- input\n{doc}\n--- unverified output\n{raw}\n--- expected\n{a}\n--- got\n{b}",
                        report.reverted_lines
                    );
                }
                assert_eq!(
                    collapsed(&doc),
                    collapsed(&out),
                    "case {case}: text changed\n--- input\n{doc}\n--- output\n{out}"
                );
                let again = format(&out, &opts);
                assert_eq!(
                    out, again,
                    "case {case} width {width} {mode:?}: not idempotent\n--- input\n{doc}\n--- output\n{out}"
                );
            }
        }
    }
}
