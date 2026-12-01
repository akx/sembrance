use super::*;

fn fmt_lang(lang: &str, src: &str, scope: Scope) -> String {
    let spec = by_name(lang).unwrap();
    let opts = CodeOptions {
        core: Options::default(),
        scope,
    };
    let (out, report) = format(src, spec, &opts).unwrap();
    assert!(!report.reverted, "verification failed:\n{src}");
    let (again, _) = format(&out, spec, &opts).unwrap();
    assert_eq!(again, out, "not idempotent");
    out
}

fn fmt(lang: &str, src: &str) -> String {
    fmt_lang(lang, src, Scope::All)
}

#[test]
fn rust_doc_comments() {
    let src = r#"//! Crate docs. Second sentence.

/// Parses the input. Returns an error if it is malformed, which happens when the
/// input contains a byte sequence that is not valid UTF-8 or the header is missing.
///
/// ```
/// let x = parse("a. b. c"); // Code. Untouched.
/// ```
///
/// - Item one. Two.
pub fn parse(s: &str) -> Result<(), ()> {
    // A plain comment. With two sentences.
    let x = "// not a comment. Really."; // Trailing comment. Untouched.
    // SAFETY: the pointer is valid. It was just allocated.
    Ok(())
}
"#;
    let expected = r#"//! Crate docs.
//! Second sentence.

/// Parses the input.
/// Returns an error if it is malformed, which happens
/// when the input contains a byte sequence that is not valid UTF-8
/// or the header is missing.
///
/// ```
/// let x = parse("a. b. c"); // Code. Untouched.
/// ```
///
/// - Item one.
///   Two.
pub fn parse(s: &str) -> Result<(), ()> {
    // A plain comment.
    // With two sentences.
    let x = "// not a comment. Really."; // Trailing comment. Untouched.
    // SAFETY: the pointer is valid.
    // It was just allocated.
    Ok(())
}
"#;
    assert_eq!(fmt("rust", src), expected);
}

#[test]
fn doc_only_scope() {
    let src = "/// Doc. Comment.\nfn f() {\n    // Plain. Comment.\n}\n";
    assert_eq!(
        fmt_lang("rust", src, Scope::DocOnly),
        "/// Doc.\n/// Comment.\nfn f() {\n    // Plain. Comment.\n}\n"
    );
}

#[test]
fn skips_directives_license_and_code() {
    let src = "// Copyright 2024 Someone. All rights reserved.\n// Licensed under MIT. See LICENSE.\n\n// eslint-disable-next-line no-console. Yes.\nconsole.log(1);\n// const x = foo(bar);\n// if (x) { y(); }\n// return z;\nlet a = 1;\n";
    assert_eq!(fmt("javascript", src), src);
}

#[test]
fn jsdoc_block() {
    let src = r#"/**
 * Adds numbers. Fast.
 *
 * @param {number} a The first number, which must be finite and not NaN, or else the result is undefined.
 * @param {number} b The second. See {@link Foo bar baz}.
 * @example
 * add(1, 2). then(x)
 * @returns {number} The sum.
 */
function add(a, b) { return a + b; }
"#;
    let expected = r#"/**
 * Adds numbers.
 * Fast.
 *
 * @param {number} a The first number, which must be finite and not NaN,
 * or else the result is undefined.
 * @param {number} b The second.
 * See {@link Foo bar baz}.
 * @example
 * add(1, 2). then(x)
 * @returns {number} The sum.
 */
function add(a, b) { return a + b; }
"#;
    assert_eq!(fmt("javascript", src), expected);
}

#[test]
fn python_docstrings_and_comments() {
    let src = r#"#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Module docs. Two sentences.

More here. And more.
"""

import os  # noqa: F401. Trailing.


def f(x):
    """Compute the value. Quickly.

    Args:
        x (int): The input. Must be positive.

    >>> f(1). real
    1
    """
    # Comment one. Comment two.
    s = """Not a docstring. Really."""
    return x  # type: ignore


class C:
    """One-line docstring. Stays."""

    def g(self):
        r'''Raw docstring. Works too.
        '''
"#;
    let expected = r#"#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Module docs.
Two sentences.

More here.
And more.
"""

import os  # noqa: F401. Trailing.


def f(x):
    """Compute the value.
    Quickly.

    Args:
        x (int): The input.
            Must be positive.

    >>> f(1). real
    1
    """
    # Comment one.
    # Comment two.
    s = """Not a docstring. Really."""
    return x  # type: ignore


class C:
    """One-line docstring. Stays."""

    def g(self):
        r'''Raw docstring.
        Works too.
        '''
"#;
    assert_eq!(fmt("python", src), expected);
}

#[test]
fn go_doc_comments() {
    let src = "// Package foo does things. It is great.\n//\n//\tcode := here() // Untouched. Yes.\n//\n//go:generate stringer -type=Foo\npackage foo\n\n// Foo returns a value. Always.\n//nolint:errcheck\nfunc Foo() int { return 1 }\n";
    let expected = "// Package foo does things.\n// It is great.\n//\n//\tcode := here() // Untouched. Yes.\n//\n//go:generate stringer -type=Foo\npackage foo\n\n// Foo returns a value.\n// Always.\n//nolint:errcheck\nfunc Foo() int { return 1 }\n";
    assert_eq!(fmt("go", src), expected);
}

#[test]
fn block_comment_plain_and_star() {
    let src = "int x;\n/* A plain block. With text.\n   More text here. */\nint y;\n\n    /*\n     * Starred block. Two.\n     */\nint z;\n";
    let expected = "int x;\n/* A plain block.\n   With text.\n   More text here. */\nint y;\n\n    /*\n     * Starred block.\n     * Two.\n     */\nint z;\n";
    assert_eq!(fmt("c", src), expected);
}

#[test]
fn hard_wrapped_comment_rejoined() {
    let src = "fn f() {\n    // This comment was wrapped by an editor at a narrow\n    // width. It should be rejoined into sentences, and then\n    // split again.\n}\n";
    let expected = "fn f() {\n    // This comment was wrapped by an editor at a narrow width.\n    // It should be rejoined into sentences, and then split again.\n}\n";
    assert_eq!(fmt("rust", src), expected);
}

#[test]
fn sembrance_off_directive() {
    let src = "// sembrance: off\n// Keep. This.\n// sembrance: on\n// Split. This.\n";
    assert_eq!(
        fmt("rust", src),
        "// sembrance: off\n// Keep. This.\n// sembrance: on\n// Split.\n// This.\n"
    );
}

#[test]
fn crlf_line_endings() {
    let src = "// One. Two.\r\nfn f() {}\r\n";
    assert_eq!(fmt("rust", src), "// One.\r\n// Two.\r\nfn f() {}\r\n");
}

#[test]
fn unlimited_width_comments() {
    let spec = by_name("rust").unwrap();
    let opts = CodeOptions {
        core: Options {
            width: sembrance_core::UNLIMITED,
            ..Options::default()
        },
        scope: Scope::All,
    };
    let src = "fn f() {\n    // This comment was wrapped by an editor at a narrow\n    // width. It should be rejoined into sentences, and then\n    // not split again, however long the sentences are, because there is no limit at all.\n}\n";
    let (out, _) = format(src, spec, &opts).unwrap();
    assert_eq!(
        out,
        "fn f() {\n    // This comment was wrapped by an editor at a narrow width.\n    // It should be rejoined into sentences, and then not split again, however long the sentences are, because there is no limit at all.\n}\n"
    );
}

#[test]
fn all_grammars_load() {
    for spec in langs::LANGS {
        let mut p = Parser::new();
        p.set_language(&(spec.language)())
            .unwrap_or_else(|e| panic!("{}: {e}", spec.name));
    }
}

#[test]
fn shell_and_yaml() {
    assert_eq!(
        fmt("bash", "#!/bin/sh\n# Does things. Quickly.\necho hi\n"),
        "#!/bin/sh\n# Does things.\n# Quickly.\necho hi\n"
    );
    assert_eq!(
        fmt(
            "yaml",
            "# Config file. Edit me.\nkey: \"# not. a comment\"\n"
        ),
        "# Config file.\n# Edit me.\nkey: \"# not. a comment\"\n"
    );
}

#[test]
fn jsdoc_tag_headers_stay_together() {
    let src = "/**\n * Legacy.\n * @param {Array<import('./internal').ComponentChildren>} rest Optional component children\n */\nfunction f(rest) {}\n";
    let out = fmt("javascript", src);
    assert!(
        out.contains("@param {Array<import('./internal').ComponentChildren>} rest"),
        "{out}"
    );
}

#[test]
fn output_blocks_and_markers_untouched() {
    let src = "package main\n\nfunc main() {\n\t//!-part1\n\t//!+part2\n}\n\n/*\n//!+output\n$ go build example.com/x\n$ ./x\nhello.go:1:9: \"main\" defines <nil>\nhello.go:5:6: \"main\" defines func hello.main()\n//!-output\n*/\n";
    assert_eq!(fmt("go", src), src);
}

#[cfg(feature = "c-sharp")]
#[test]
fn csharp_xml_doc() {
    let src = "/// <summary>\n/// Sums things. Fast.\n/// </summary>\n/// <param name=\"x\">The input. Any value.</param>\nclass C {}\n";
    assert_eq!(
        fmt("c-sharp", src),
        "/// <summary>\n/// Sums things.\n/// Fast.\n/// </summary>\n/// <param name=\"x\">The input.\n/// Any value.</param>\nclass C {}\n"
    );
}
