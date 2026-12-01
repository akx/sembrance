//! Per-language knowledge: grammar, comment syntax and doc conventions.

use tree_sitter::Language;

/// How the text inside a comment is structured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyFormat {
    /// CommonMark (Rust, Swift, Zig doc comments; default for plain comments).
    Markdown,
    /// Markdown or HTML plus `@tag` block tags (JSDoc, Javadoc, KDoc, PHPDoc, Doxygen).
    DocTags,
    /// Go doc comment syntax: indented lines are code.
    GoDoc,
    /// Python docstring conventions (reST, Google, NumPy).
    PyDoc,
    /// C# XML documentation (`<summary>`, `<param>`).
    XmlDoc,
}

#[derive(Clone, Copy, Debug)]
pub struct LineMarker {
    pub text: &'static str,
    pub doc: bool,
    pub format: BodyFormat,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockMarker {
    pub open: &'static str,
    pub close: &'static str,
    pub doc: bool,
    pub format: BodyFormat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Docstrings {
    None,
    Python,
}

pub struct LangSpec {
    pub name: &'static str,
    pub language: fn() -> Language,
    pub comment_kinds: &'static [&'static str],
    /// Node kinds whose contents the verifier compares by kind only
    /// (strings that may hold docstrings).
    pub opaque_kinds: &'static [&'static str],
    /// Longest first.
    pub line_markers: &'static [LineMarker],
    /// Most specific first.
    pub block_markers: &'static [BlockMarker],
    pub docstrings: Docstrings,
    /// Line comments directly above a declaration count as doc comments
    /// (Go, Python, shell), rather than being marked by their syntax.
    pub doc_by_position: bool,
}

const fn lm(text: &'static str, doc: bool, format: BodyFormat) -> LineMarker {
    LineMarker { text, doc, format }
}

const fn bm(open: &'static str, close: &'static str, doc: bool, format: BodyFormat) -> BlockMarker {
    BlockMarker {
        open,
        close,
        doc,
        format,
    }
}

use BodyFormat::*;

const C_LINE: &[LineMarker] = &[lm("//", false, Markdown)];
const C_BLOCKS: &[BlockMarker] = &[
    bm("/**", "*/", true, DocTags),
    bm("/*!", "*/", true, DocTags),
    bm("/*", "*/", false, Markdown),
];
const SLASH_DOC_LINE: &[LineMarker] = &[
    lm("///", true, Markdown),
    lm("//!", true, Markdown),
    lm("//", false, Markdown),
];
const HASH_LINE: &[LineMarker] = &[lm("#", false, Markdown)];
const C_COMMENTS: &[&str] = &["comment"];

macro_rules! spec {
    ($feature:literal, $name:literal, $lang:expr, $kinds:expr, $opaque:expr, $line:expr, $block:expr, $doc:expr, $bypos:expr) => {
        #[cfg(feature = $feature)]
        LangSpec {
            name: $name,
            language: || $lang.into(),
            comment_kinds: $kinds,
            opaque_kinds: $opaque,
            line_markers: $line,
            block_markers: $block,
            docstrings: $doc,
            doc_by_position: $bypos,
        }
    };
}

pub static LANGS: &[LangSpec] = &[
    spec!(
        "rust",
        "rust",
        tree_sitter_rust::LANGUAGE,
        &["line_comment", "block_comment"],
        &[],
        SLASH_DOC_LINE,
        &[
            bm("/**", "*/", true, Markdown),
            bm("/*!", "*/", true, Markdown),
            bm("/*", "*/", false, Markdown)
        ],
        Docstrings::None,
        false
    ),
    spec!(
        "python",
        "python",
        tree_sitter_python::LANGUAGE,
        C_COMMENTS,
        &["string"],
        HASH_LINE,
        &[],
        Docstrings::Python,
        true
    ),
    spec!(
        "javascript",
        "javascript",
        tree_sitter_javascript::LANGUAGE,
        C_COMMENTS,
        &[],
        C_LINE,
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "typescript",
        "typescript",
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        C_COMMENTS,
        &[],
        C_LINE,
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "typescript",
        "tsx",
        tree_sitter_typescript::LANGUAGE_TSX,
        C_COMMENTS,
        &[],
        C_LINE,
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "go",
        "go",
        tree_sitter_go::LANGUAGE,
        C_COMMENTS,
        &[],
        &[lm("//", false, GoDoc)],
        &[bm("/*", "*/", false, GoDoc)],
        Docstrings::None,
        true
    ),
    spec!(
        "c",
        "c",
        tree_sitter_c::LANGUAGE,
        C_COMMENTS,
        &[],
        &[
            lm("///", true, DocTags),
            lm("//!", true, DocTags),
            lm("//", false, Markdown)
        ],
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "java",
        "java",
        tree_sitter_java::LANGUAGE,
        &["line_comment", "block_comment"],
        &[],
        SLASH_DOC_LINE,
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "ruby",
        "ruby",
        tree_sitter_ruby::LANGUAGE,
        C_COMMENTS,
        &[],
        HASH_LINE,
        &[],
        Docstrings::None,
        true
    ),
    spec!(
        "bash",
        "bash",
        tree_sitter_bash::LANGUAGE,
        C_COMMENTS,
        &[],
        HASH_LINE,
        &[],
        Docstrings::None,
        true
    ),
    spec!(
        "toml",
        "toml",
        tree_sitter_toml_ng::LANGUAGE,
        C_COMMENTS,
        &[],
        HASH_LINE,
        &[],
        Docstrings::None,
        true
    ),
    spec!(
        "yaml",
        "yaml",
        tree_sitter_yaml::LANGUAGE,
        C_COMMENTS,
        &[],
        HASH_LINE,
        &[],
        Docstrings::None,
        true
    ),
    spec!(
        "css",
        "css",
        tree_sitter_css::LANGUAGE,
        &["comment", "js_comment"],
        &[],
        &[],
        &[bm("/*", "*/", false, Markdown)],
        Docstrings::None,
        true
    ),
    spec!(
        "lua",
        "lua",
        tree_sitter_lua::LANGUAGE,
        C_COMMENTS,
        &[],
        &[lm("---", true, Markdown), lm("--", false, Markdown)],
        &[],
        Docstrings::None,
        false
    ),
    spec!(
        "cpp",
        "cpp",
        tree_sitter_cpp::LANGUAGE,
        C_COMMENTS,
        &[],
        &[
            lm("///", true, DocTags),
            lm("//!", true, DocTags),
            lm("//", false, Markdown)
        ],
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "c-sharp",
        "c-sharp",
        tree_sitter_c_sharp::LANGUAGE,
        C_COMMENTS,
        &[],
        &[lm("///", true, XmlDoc), lm("//", false, Markdown)],
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "swift",
        "swift",
        tree_sitter_swift::LANGUAGE,
        &["comment", "multiline_comment"],
        &[],
        SLASH_DOC_LINE,
        &[
            bm("/**", "*/", true, Markdown),
            bm("/*", "*/", false, Markdown)
        ],
        Docstrings::None,
        false
    ),
    spec!(
        "kotlin",
        "kotlin",
        tree_sitter_kotlin_ng::LANGUAGE,
        &["line_comment", "block_comment"],
        &[],
        C_LINE,
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "php",
        "php",
        tree_sitter_php::LANGUAGE_PHP,
        C_COMMENTS,
        &[],
        &[lm("//", false, Markdown), lm("#", false, Markdown)],
        C_BLOCKS,
        Docstrings::None,
        false
    ),
    spec!(
        "zig",
        "zig",
        tree_sitter_zig::LANGUAGE,
        C_COMMENTS,
        &[],
        SLASH_DOC_LINE,
        &[],
        Docstrings::None,
        false
    ),
    spec!(
        "haskell",
        "haskell",
        tree_sitter_haskell::LANGUAGE,
        &["comment", "haddock"],
        &[],
        // Haddock's `-- |` is only on the first line, so it is part of the body.
        &[lm("--", false, Markdown)],
        &[],
        Docstrings::None,
        false
    ),
    spec!(
        "elixir",
        "elixir",
        tree_sitter_elixir::LANGUAGE,
        C_COMMENTS,
        &[],
        HASH_LINE,
        &[],
        Docstrings::None,
        true
    ),
];

/// File extensions (and a few well-known file names) for each language.
const EXTENSIONS: &[(&str, &[&str])] = &[
    ("rust", &["rs"]),
    ("python", &["py", "pyi", "pyw"]),
    ("javascript", &["js", "mjs", "cjs", "jsx"]),
    ("typescript", &["ts", "mts", "cts"]),
    ("tsx", &["tsx"]),
    ("go", &["go"]),
    ("c", &["c", "h"]),
    ("cpp", &["cc", "cpp", "cxx", "hpp", "hh", "hxx"]),
    ("java", &["java"]),
    ("c-sharp", &["cs"]),
    ("ruby", &["rb", "rake", "gemspec"]),
    ("bash", &["sh", "bash", "zsh"]),
    ("toml", &["toml"]),
    ("yaml", &["yml", "yaml"]),
    ("css", &["css"]),
    ("lua", &["lua"]),
    ("swift", &["swift"]),
    ("kotlin", &["kt", "kts"]),
    ("php", &["php"]),
    ("zig", &["zig"]),
    ("haskell", &["hs"]),
    ("elixir", &["ex", "exs"]),
];

pub fn by_name(name: &str) -> Option<&'static LangSpec> {
    let name = match name {
        "rs" => "rust",
        "py" => "python",
        "js" | "jsx" => "javascript",
        "ts" => "typescript",
        "sh" | "shell" | "zsh" => "bash",
        "csharp" | "cs" | "c#" => "c-sharp",
        "c++" => "cpp",
        "yml" => "yaml",
        "rb" => "ruby",
        "kt" => "kotlin",
        "hs" => "haskell",
        "ex" | "exs" => "elixir",
        other => other,
    };
    LANGS.iter().find(|l| l.name == name)
}

pub fn by_extension(ext: &str) -> Option<&'static LangSpec> {
    let ext = ext.to_ascii_lowercase();
    EXTENSIONS
        .iter()
        .find(|(_, exts)| exts.contains(&ext.as_str()))
        .and_then(|(name, _)| by_name(name))
}

/// Names of all languages compiled into this build.
pub fn available() -> impl Iterator<Item = &'static str> {
    LANGS.iter().map(|l| l.name)
}
