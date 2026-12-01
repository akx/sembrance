//! Sentence boundary detection.
//!
//! Uses Wikimedia's `sentencex` rule-based segmenter on a masked copy of the
//! paragraph, then removes boundaries after words that almost never end a
//! sentence in technical prose ("e.g.", "Fig.").

use crate::{Options, Word};

/// Pluggable segmenter, so that the rule-based default can be swapped.
pub trait SentenceSplitter {
    /// Byte offsets in `text` where a new sentence starts (excluding 0).
    fn sentence_starts(&self, lang: &str, text: &str) -> Vec<usize>;
}

pub struct Sentencex;

impl SentenceSplitter for Sentencex {
    fn sentence_starts(&self, lang: &str, text: &str) -> Vec<usize> {
        sentencex::get_sentence_boundaries(lang, text)
            .into_iter()
            .map(|b| b.end_byte)
            .filter(|&end| end < text.len())
            .collect()
    }
}

/// Words after which we never end a sentence, even before a capital letter.
/// Lowercase, without the final period.
const NEVER_FINAL: &[&str] = &[
    "e.g", "i.e", "cf", "vs", "viz", "approx", "resp", "incl", "dr", "mr", "mrs", "ms", "prof",
    "st", "sr", "jr", "fig", "figs", "eq", "eqs", "no", "nos", "sec", "ch", "vol", "pp", "ref",
    "refs", "ca", "op", "cit", "lit", "approx", "dept", "est", "gen", "gov", "lt", "col", "capt",
    "sgt", "mt", "ft",
];

/// For each gap (between `words[i]` and `words[i+1]`), whether a sentence ends there.
pub fn sentence_ends(words: &[Word], opts: &Options) -> Vec<bool> {
    sentence_ends_with(&Sentencex, words, opts)
}

pub fn sentence_ends_with(
    splitter: &dyn SentenceSplitter,
    words: &[Word],
    opts: &Options,
) -> Vec<bool> {
    let n = words.len();
    let mut ends = vec![false; n.saturating_sub(1)];
    if n < 2 {
        return ends;
    }
    let mut text = String::new();
    let mut starts = Vec::with_capacity(n);
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            text.push(' ');
        }
        starts.push(text.len());
        text.push_str(w.sentence_text());
    }
    for pos in splitter.sentence_starts(&opts.lang, &text) {
        // The boundary includes trailing whitespace, so it should land
        // exactly on a word start; tolerate landing on the space before it.
        let idx = match starts.binary_search(&pos) {
            Ok(i) => Some(i),
            Err(i) if i < n && starts[i] == pos + 1 => Some(i),
            _ => None,
        };
        if let Some(j) = idx
            && j > 0
        {
            ends[j - 1] = true;
        }
    }
    for (i, end) in ends.iter_mut().enumerate() {
        if *end && never_final(&words[i].text, opts) {
            *end = false;
        }
    }
    ends
}

fn never_final(word: &str, opts: &Options) -> bool {
    let core = word.trim_end_matches(['"', '\'', ')', ']', '”', '’', '*', '_']);
    let Some(core) = core.strip_suffix('.') else {
        return false;
    };
    let core = core.trim_start_matches(['"', '\'', '(', '[', '“', '‘', '*', '_']);
    let lower = core.to_lowercase();
    if NEVER_FINAL.contains(&lower.as_str()) {
        return true;
    }
    // A single capital letter is an initial ("J. R. R. Tolkien"),
    // except the pronoun "I".
    let mut chars = core.chars();
    if let (Some(c), None) = (chars.next(), chars.next())
        && c.is_uppercase()
        && c != 'I'
    {
        return true;
    }
    opts.extra_abbreviations.iter().any(|a| {
        let a = a.strip_suffix('.').unwrap_or(a);
        a.eq_ignore_ascii_case(core) || a.to_lowercase() == lower
    })
}
