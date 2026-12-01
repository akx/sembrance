//! Source code frontend: rewraps the prose in comments and docstrings.
//!
//! Comments are found with tree-sitter, so `//` inside a string is never
//! mistaken for one.
//! Only own-line comments are touched (never a comment trailing code), and
//! tool directives, license headers and commented-out code are skipped.
//! After editing, the file is parsed again and its tokens compared with the
//! original; if anything outside comments changed, the file is left alone.

mod comments;
mod docstring;
mod godoc;
pub mod langs;
mod prose;
mod pydoc;
mod skip;
mod verify;
mod xmldoc;

use std::ops::Range;

use sembrance_core::Options;
use tree_sitter::Parser;

pub use langs::{LangSpec, available, by_extension, by_name};

/// Which comments to rewrap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// Doc comments and docstrings only.
    DocOnly,
    /// Doc comments, docstrings and ordinary own-line comments.
    #[default]
    All,
}

#[derive(Clone, Debug, Default)]
pub struct CodeOptions {
    pub core: Options,
    pub scope: Scope,
}

#[derive(Debug, Default)]
pub struct Report {
    /// Comment groups and docstrings rewritten.
    pub changed: usize,
    /// The result failed verification and the file was left unchanged.
    pub reverted: bool,
}

#[derive(Debug)]
pub enum Error {
    /// The grammar could not be loaded (ABI mismatch) or parsing failed.
    Parse(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Parse(s) => write!(f, "parse error: {s}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug)]
pub(crate) struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

fn parse(src: &str, spec: &LangSpec) -> Result<tree_sitter::Tree, Error> {
    let mut parser = Parser::new();
    parser
        .set_language(&(spec.language)())
        .map_err(|e| Error::Parse(e.to_string()))?;
    parser
        .parse(src, None)
        .ok_or_else(|| Error::Parse("parser returned no tree".into()))
}

/// Rewrap the comments and docstrings of a source file.
pub fn format(src: &str, spec: &LangSpec, opts: &CodeOptions) -> Result<(String, Report), Error> {
    let tree = parse(src, spec)?;
    let mut edits = comments::edits(src, &tree, spec, &opts.core, opts.scope);
    if spec.docstrings == langs::Docstrings::Python {
        edits.extend(docstring::edits(src, &tree, &opts.core));
    }
    let mut report = Report::default();
    if edits.is_empty() {
        return Ok((src.to_string(), report));
    }
    edits.sort_by_key(|e| e.range.start);
    // Overlapping edits would be a bug; drop later ones rather than corrupt.
    let mut kept: Vec<Edit> = Vec::with_capacity(edits.len());
    for e in edits {
        if kept.last().is_none_or(|k| k.range.end <= e.range.start) {
            kept.push(e);
        }
    }
    let original = verify::signature(&tree, src, spec);
    let out = apply(src, &kept);
    if verify::signature(&parse(&out, spec)?, &out, spec) == original {
        report.changed = kept.len();
        return Ok((out, report));
    }
    // Something broke: keep only the edits that are safe on their own.
    let mut good = Vec::new();
    for e in kept {
        let candidate = apply(src, std::slice::from_ref(&e));
        if verify::signature(&parse(&candidate, spec)?, &candidate, spec) == original {
            good.push(e);
        } else {
            report.reverted = true;
        }
    }
    let out = apply(src, &good);
    if verify::signature(&parse(&out, spec)?, &out, spec) == original {
        report.changed = good.len();
        Ok((out, report))
    } else {
        report.reverted = true;
        Ok((src.to_string(), report))
    }
}

fn apply(src: &str, edits: &[Edit]) -> String {
    let mut out = String::with_capacity(src.len() + 256);
    let mut pos = 0;
    for e in edits {
        out.push_str(&src[pos..e.range.start]);
        out.push_str(&e.text);
        pos = e.range.end;
    }
    out.push_str(&src[pos..]);
    out
}

#[cfg(test)]
mod tests;
