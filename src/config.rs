//! `sembrance.toml` / `.sembrance.toml`, discovered upward from the working directory.
//!
//! ```toml
//! width = 80             # or 0 / "none" for unlimited
//! mode = "keep"            # keep | reflow | insert-only
//! clause-breaks = false
//! lenient = 10            # allow lines 10% over width to keep clauses whole
//! locale = "en"
//! extra-abbreviations = ["Ref", "Approx"]
//! comments = "all"         # all | doc-only | none
//! exclude = ["vendor/**", "CHANGELOG.md"]
//!
//! [lang.python]
//! comments = "doc-only"
//! width = 88
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Config {
    #[serde(default, deserialize_with = "width")]
    pub width: Option<usize>,
    pub mode: Option<ModeName>,
    pub clause_breaks: Option<bool>,
    /// Lenient line length, in percent over `width` (0 = strict).
    pub lenient: Option<u32>,
    pub locale: Option<String>,
    #[serde(default)]
    pub extra_abbreviations: Vec<String>,
    pub comments: Option<Comments>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub lang: HashMap<String, LangConfig>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct LangConfig {
    #[serde(default, deserialize_with = "width")]
    pub width: Option<usize>,
    pub comments: Option<Comments>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ModeName {
    Keep,
    Reflow,
    InsertOnly,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Comments {
    All,
    DocOnly,
    None,
}

/// A width is a number of columns, or `"none"` / `"unlimited"` (also `0`).
fn width<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Width {
        Columns(usize),
        Name(String),
    }
    match Width::deserialize(d)? {
        Width::Columns(n) => Ok(Some(n)),
        Width::Name(s) if matches!(s.to_ascii_lowercase().as_str(), "none" | "unlimited") => {
            Ok(Some(sembrance_core::UNLIMITED))
        }
        Width::Name(s) => Err(serde::de::Error::custom(format!(
            "width must be a number or \"none\", not {s:?}"
        ))),
    }
}

pub const FILE_NAMES: &[&str] = &["sembrance.toml", ".sembrance.toml"];

/// Find the nearest config file at or above `start`.
pub fn discover(start: &Path) -> Option<PathBuf> {
    let start = start.canonicalize().ok()?;
    start
        .ancestors()
        .find_map(|dir| FILE_NAMES.iter().map(|n| dir.join(n)).find(|p| p.is_file()))
}

pub fn load(path: &Path) -> Result<Config> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}
