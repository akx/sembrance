//! Comments that must never be rewrapped: tool directives, license headers,
//! commented-out code, decorative rules.

/// Prefixes (matched against the comment body, after the marker and
/// whitespace) of directives for linters, formatters and compilers.
const DIRECTIVES: &[&str] = &[
    "noqa",
    "type:",
    "pragma",
    "pylint:",
    "fmt:",
    "isort:",
    "mypy:",
    "pyright:",
    "ruff:",
    "flake8:",
    "nosec",
    "eslint",
    "prettier-ignore",
    "@ts-",
    "@flow",
    "@jsx",
    "@refresh",
    "jshint",
    "jscs:",
    "global ",
    "istanbul ",
    "c8 ",
    "v8 ",
    "biome-ignore",
    "deno-",
    "dprint-",
    "tslint:",
    "webpackChunkName",
    "go:",
    "nolint",
    "+build",
    "clang-format",
    "NOLINT",
    "cppcheck",
    "coverity",
    "shellcheck",
    "rubocop:",
    "frozen_string_literal:",
    "encoding:",
    "coding:",
    "coding=",
    "-*-",
    "vim:",
    "vi:",
    "ex:",
    "SPDX-",
    "region",
    "endregion",
    "#region",
    "#endregion",
    "<reference",
    "<amd-",
    "@license",
    "@preserve",
    "sembrance:",
    "sembrance-",
    "cspell:",
    "spell-checker:",
    "codespell:",
    "typos:",
    "harper:",
    "rustfmt::",
    "clippy::",
    "@generated",
    "Code generated",
    "DO NOT EDIT",
    "language=",
    "@formatter:",
    "noinspection",
    "ReSharper",
    "NOSONAR",
    "lint:",
    "markdownlint",
    "yamllint",
    "hadolint",
    "tflint",
    "checkov:",
    "trunk-ignore",
    "gitleaks:",
];

pub fn is_directive(body: &str) -> bool {
    let b = body.trim_start();
    DIRECTIVES.iter().any(|d| b.starts_with(d))
        // `TODO(name):` style markers are fine, but Go-style `//foo:bar` directives
        // (marker immediately followed by `word:`) are not prose.
        || is_tight_directive(body)
}

/// `//go:generate`, `//export Foo`, `//line foo.go:1`: no space after the marker.
fn is_tight_directive(body: &str) -> bool {
    if body.starts_with(' ') || body.is_empty() {
        return false;
    }
    let word: String = body.chars().take_while(|c| !c.is_whitespace()).collect();
    if matches!(word.as_str(), "export" | "extern" | "line") {
        return true;
    }
    match word.split_once(':') {
        Some((a, b)) => {
            !a.is_empty()
                && a.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                && b.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        }
        None => false,
    }
}

/// A line made only of punctuation (`-----`, `=====`, `*****`) or a box border.
pub fn is_decoration(body: &str) -> bool {
    let t = body.trim();
    t.len() >= 3
        && t.chars()
            .all(|c| !c.is_alphanumeric() && !c.is_whitespace())
        || t.starts_with('|') && t.ends_with('|') && t.len() > 2
        || t.starts_with('+') && t.ends_with('+') && t.contains('-')
}

pub fn mentions_license(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "license",
        "licence",
        "copyright",
        "spdx-",
        "(c) ",
        "©",
        "all rights reserved",
    ]
    .iter()
    .any(|k| lower.contains(k))
}

/// Whether a line of a comment looks like source code rather than prose.
pub fn looks_like_code(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return false;
    }
    // Shell prompts and compiler output (`file.go:12:3: message`).
    if t.starts_with("$ ") || t.starts_with("% ") || t.starts_with(">>> ") || t.starts_with("//") {
        return true;
    }
    let first = t.split_whitespace().next().unwrap_or("");
    if first.matches(':').count() >= 2 && first.contains('.') {
        return true;
    }
    if t.ends_with(';') && !t.ends_with("&nbsp;")
        || t.ends_with('{')
        || t.ends_with("};")
        || t == "}"
        || t.starts_with("}")
        || t.ends_with(" =>")
        || t.ends_with("):") && !t.contains(' ')
    {
        return true;
    }
    const KEYWORDS: &[&str] = &[
        "fn ", "let ", "def ", "import ", "from ", "return ", "class ", "pub ", "use ", "var ",
        "const ", "func ", "#include", "#define", "#if", "#endif", "elif ", "else:", "try:",
        "except", "struct ", "enum ", "impl ", "package ", "public ", "private ", "static ",
        "print(", "println!", "console.", "self.", "this.",
    ];
    if KEYWORDS.iter().any(|k| t.starts_with(k))
        && (t.contains('(') || t.contains('=') || t.contains(':') || t.contains('{'))
    {
        return true;
    }
    // Assignments and calls with no spaces around words: `x = foo(bar)`.
    let symbols = t.chars().filter(|c| "(){}[]=;<>&|$".contains(*c)).count();
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    symbols * 4 > letters.max(1) && symbols >= 3
}

/// A group is treated as commented-out code if enough of its lines look like code.
pub fn is_commented_code<'a>(lines: impl Iterator<Item = &'a str>) -> bool {
    let (mut code, mut total) = (0, 0);
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        total += 1;
        if looks_like_code(line) {
            code += 1;
        }
    }
    total > 0 && code * 3 >= total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directives() {
        assert!(is_directive(" noqa: E501"));
        assert!(is_directive(" type: ignore[attr-defined]"));
        assert!(is_directive("go:generate stringer"));
        assert!(is_directive("nolint:errcheck"));
        assert!(is_directive(" eslint-disable-next-line no-console"));
        assert!(is_directive(" SPDX-License-Identifier: MIT"));
        assert!(!is_directive(" TODO: fix this"));
        assert!(!is_directive(" SAFETY: the pointer is valid."));
        assert!(!is_directive(" Note: this is prose."));
    }

    #[test]
    fn code_detection() {
        assert!(looks_like_code("let x = foo(bar);"));
        assert!(looks_like_code("if (x) {"));
        assert!(looks_like_code("}"));
        assert!(!looks_like_code("This explains what the function does."));
        assert!(!looks_like_code(
            "Returns `None` if the input is empty (see below)."
        ));
        assert!(is_commented_code(
            ["fn main() {", "    run();", "}"].into_iter()
        ));
        assert!(!is_commented_code(
            ["Some prose here, and", "more prose."].into_iter()
        ));
    }

    #[test]
    fn decorations() {
        assert!(is_decoration(" ---------"));
        assert!(is_decoration("=========="));
        assert!(!is_decoration(" A heading"));
    }
}
