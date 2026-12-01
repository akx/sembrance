//! The semantic line break engine.
//!
//! The engine knows nothing about file formats.
//! A frontend (Markdown, source code comments, plain text) cuts its input into
//! [`Block`]s: one paragraph each, as a list of unbreakable [`Word`]s and the
//! [`Gap`]s between them.
//! [`layout`] then decides, for every gap, whether it becomes a line break.
//!
//! The decision combines three things:
//!
//! 1. sentence boundaries, which always break (SemBr rule 4);
//! 2. clause boundaries, classified and scored in [`clause`];
//! 3. a small dynamic program in [`layout`] that only adds clause breaks
//!    when a sentence does not fit the width, preferring strong
//!    boundaries and balanced lines.

pub mod clause;
mod inline;
mod layout;
pub mod sentence;

use unicode_width::UnicodeWidthStr;

pub use clause::Class;
pub use inline::tokenize_backticks;
pub use layout::layout;

/// How existing line breaks inside a paragraph are treated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Keep an existing break when it sits at a sentence or clause boundary,
    /// join it otherwise (it was probably made by a hard-wrapping editor).
    #[default]
    Keep,
    /// Ignore existing breaks and lay the paragraph out from scratch.
    Reflow,
    /// Never remove an existing break; only add missing ones.
    InsertOnly,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Maximum line width in columns, prefixes included.
    /// [`UNLIMITED`] (0) means no limit: one sentence per line, and clause
    /// breaks only where they already exist (or with `clause_breaks`).
    pub width: usize,
    pub mode: Mode,
    /// Language code for sentence segmentation (ISO 639-1, e.g. `en`).
    pub lang: String,
    /// Extra words (with or without the trailing period) after which a
    /// sentence never ends, e.g. `Ref.`.
    pub extra_abbreviations: Vec<String>,
    /// Also break after every independent clause punctuated by `;`, `:`
    /// or a spaced dash, even when the sentence fits on one line.
    pub clause_breaks: bool,
    /// Lenient line length: a line may exceed `width` by up to this many
    /// percent when that keeps a clause from being split mid-way.
    /// Breaks at clause boundaries are still preferred. 0 disables it.
    pub lenient_percent: u32,
}

/// A `width` of 0: no line length limit.
pub const UNLIMITED: usize = 0;

impl Default for Options {
    fn default() -> Self {
        Self {
            width: 80,
            mode: Mode::Keep,
            lang: "en".into(),
            extra_abbreviations: Vec::new(),
            clause_breaks: false,
            lenient_percent: 0,
        }
    }
}

/// An unbreakable unit of text: a whitespace-delimited word, or a larger span
/// (a code span with spaces inside, an inline tag) that must stay on one line.
#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    /// Same byte length as `text`, with atomic markup (code, URLs) replaced by
    /// letters, used for sentence detection. `None` means use `text`.
    pub masked: Option<String>,
    pub width: usize,
}

impl Word {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let width = UnicodeWidthStr::width(text.as_str());
        Self {
            text,
            masked: None,
            width,
        }
    }

    pub fn with_mask(text: impl Into<String>, masked: String) -> Self {
        let mut w = Self::new(text);
        debug_assert_eq!(w.text.len(), masked.len());
        w.masked = Some(masked);
        w
    }

    pub fn sentence_text(&self) -> &str {
        self.masked.as_deref().unwrap_or(&self.text)
    }
}

/// The whitespace between two words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gap {
    /// The source had a line break here.
    pub had_newline: bool,
    /// A break here is mandatory (e.g. a Markdown hard break).
    pub forced: bool,
    /// A new break here would change the meaning or rendering
    /// (e.g. the next line would start with `- ` in Markdown).
    pub forbidden: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    pub words: Vec<Word>,
    /// `gaps[i]` sits between `words[i]` and `words[i + 1]`.
    pub gaps: Vec<Gap>,
    /// Display width of whatever precedes the first line (list marker, `/// `).
    pub first_prefix_width: usize,
    /// Display width of the prefix of every continuation line.
    pub cont_prefix_width: usize,
}

impl Block {
    /// Tokenize plain text into a block, splitting at ASCII whitespace.
    /// Non-breaking spaces stay inside words.
    pub fn from_text(text: &str) -> Self {
        let mut block = Block::default();
        let mut pending_gap: Option<Gap> = None;
        for (is_space, chunk) in split_ascii_ws(text) {
            if is_space {
                if !block.words.is_empty() {
                    pending_gap = Some(Gap {
                        had_newline: chunk.contains('\n'),
                        ..Gap::default()
                    });
                }
            } else {
                if let Some(gap) = pending_gap.take() {
                    block.gaps.push(gap);
                }
                block.words.push(Word::new(chunk));
            }
        }
        block
    }

    /// Render with the given breaks, using `prefix` for continuation lines.
    pub fn render(&self, breaks: &[bool], prefix: &str) -> String {
        let mut out = String::new();
        for (i, word) in self.words.iter().enumerate() {
            if i > 0 {
                if breaks[i - 1] {
                    out.push('\n');
                    out.push_str(prefix);
                } else {
                    out.push(' ');
                }
            }
            out.push_str(&word.text);
        }
        out
    }
}

/// Split into alternating runs of ASCII whitespace and everything else.
pub fn split_ascii_ws(text: &str) -> impl Iterator<Item = (bool, &str)> {
    let bytes = text.as_bytes();
    let mut pos = 0;
    std::iter::from_fn(move || {
        if pos >= bytes.len() {
            return None;
        }
        let start = pos;
        let is_space = is_ascii_ws(bytes[pos]);
        while pos < bytes.len() && is_ascii_ws(bytes[pos]) == is_space {
            pos += 1;
        }
        Some((is_space, &text[start..pos]))
    })
}

#[inline]
pub fn is_ascii_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

/// Format plain text: paragraphs are separated by blank lines, and the
/// indentation of each paragraph's first line is reused for its other lines.
pub fn format_plain(text: &str, opts: &Options) -> String {
    let mut out = String::with_capacity(text.len());
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, out: &mut String| {
        if para.is_empty() {
            return;
        }
        let indent_len = para[0].len() - para[0].trim_start().len();
        let indent = &para[0][..indent_len];
        let joined = para.join("\n");
        let mut block = Block::from_text(&joined);
        block.first_prefix_width = UnicodeWidthStr::width(indent);
        block.cont_prefix_width = block.first_prefix_width;
        let breaks = layout(&block, opts);
        out.push_str(indent);
        out.push_str(&block.render(&breaks, indent));
        out.push('\n');
        para.clear();
    };
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        if content.trim().is_empty() {
            flush(&mut para, &mut out);
            out.push_str(line);
        } else {
            para.push(content);
        }
    }
    flush(&mut para, &mut out);
    if !text.ends_with('\n') && out.ends_with('\n') {
        out.pop();
    }
    out
}
