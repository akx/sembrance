use sembrance_core::{Mode, Options};

use crate::{format, format_with_report};

fn opts(width: usize) -> Options {
    Options {
        width,
        ..Options::default()
    }
}

/// Format at `width`, check idempotency and that nothing was reverted.
fn fmt(src: &str, width: usize) -> String {
    let (out, report) = format_with_report(src, &opts(width));
    assert_eq!(report.reverted, 0, "reverted:\n{src}");
    let again = format(&out, &opts(width));
    assert_eq!(out, again, "not idempotent:\n{out}");
    out
}

#[test]
fn paragraphs() {
    assert_eq!(
        fmt("First sentence here. Second\nsentence, which wraps.\n", 80),
        "First sentence here.\nSecond sentence, which wraps.\n"
    );
}

#[test]
fn titles_and_tables_untouched() {
    let src = "Title. Here\n===========\n\n=====  =====\nA. B.  C. D.\n\n=====  =====\nx. y   z. w\n=====  =====\n\n+------+\n| A. B |\n+------+\n";
    assert_eq!(fmt(src, 80), src);
}

#[test]
fn overline_title_and_transition() {
    let src = "=======\nA. B. C\n=======\n\nText. More.\n\n----\n\nEnd. Done.\n";
    assert_eq!(
        fmt(src, 80),
        "=======\nA. B. C\n=======\n\nText.\nMore.\n\n----\n\nEnd.\nDone.\n"
    );
}

#[test]
fn bullet_and_enumerated_lists() {
    let src = "- One. Two.\n- Three, which is long enough to need wrapping at forty.\n\n1. Alpha. Beta.\n2. Gamma.\n\n#. Auto. Item.\n";
    assert_eq!(
        fmt(src, 40),
        "- One.\n  Two.\n- Three, which is long enough\n  to need wrapping at forty.\n\n1. Alpha.\n   Beta.\n2. Gamma.\n\n#. Auto.\n   Item.\n"
    );
}

#[test]
fn enumerator_lookalike_is_left_alone() {
    // Not a list (the next line is neither blank, indented nor "B."), so a
    // paragraph whose first line must keep its shape.
    let src = "A. Einstein was a physicist. He\nwas born in Ulm.\n";
    assert_eq!(fmt(src, 80), src);
}

#[test]
fn field_lists() {
    let src = ":param x: The value. Must be positive.\n:returns: Nothing at all. Really.\n:raises ValueError: If x is negative,\n   or zero.\n";
    assert_eq!(
        fmt(src, 80),
        ":param x: The value.\n   Must be positive.\n:returns: Nothing at all.\n   Really.\n:raises ValueError: If x is negative,\n   or zero.\n"
    );
}

#[test]
fn definition_lists() {
    let src = "term\n    Definition one. Definition two.\n\nother : classifier\n    Text.\n";
    assert_eq!(
        fmt(src, 80),
        "term\n    Definition one.\n    Definition two.\n\nother : classifier\n    Text.\n"
    );
}

#[test]
fn literal_blocks() {
    let src = "Example. Like this::\n\n    code. more code.\n    x = 1\n\nAfter. Text.\n\nQuoted::\n\n> a. b.\n> c.\n";
    assert_eq!(
        fmt(src, 80),
        "Example.\nLike this::\n\n    code. more code.\n    x = 1\n\nAfter.\nText.\n\nQuoted::\n\n> a. b.\n> c.\n"
    );
}

#[test]
fn block_quotes() {
    let src = "Para.\n\n    Quoted. Text.\n\n    -- Attribution. Name\n";
    assert_eq!(
        fmt(src, 80),
        "Para.\n\n    Quoted.\n    Text.\n\n    -- Attribution. Name\n"
    );
}

#[test]
fn directives() {
    let src = "\
.. note:: First. Second.

   More. Text.

.. code-block:: python

   x = 1. y = 2.

.. versionchanged:: 3.4
   The *foo* parameter. Was added.

.. deprecated-removed:: 3.4 3.8 Use bar. Instead.

.. function:: foo(a, b)
              bar(c)
   :noindex:

   Do things. Well.

.. toctree::
   :maxdepth: 2

   intro. one
   two
";
    assert_eq!(
        fmt(src, 80),
        "\
.. note:: First.
   Second.

   More.
   Text.

.. code-block:: python

   x = 1. y = 2.

.. versionchanged:: 3.4
   The *foo* parameter.
   Was added.

.. deprecated-removed:: 3.4 3.8 Use bar.
   Instead.

.. function:: foo(a, b)
              bar(c)
   :noindex:

   Do things.
   Well.

.. toctree::
   :maxdepth: 2

   intro. one
   two
"
    );
}

#[test]
fn directive_head_options() {
    let src = ".. note:: Text. More text.\n   :class: special\n\n   Body. Here.\n";
    assert_eq!(
        fmt(src, 80),
        ".. note:: Text. More text.\n   :class: special\n\n   Body.\n   Here.\n"
    );
}

#[test]
fn footnotes_comments_targets() {
    let src = ".. [1] A note. With two sentences.\n.. [#f] Auto. Numbered.\n\n.. A comment. Not touched.\n   Still. The comment.\n\n.. _target: https://example.com/a. b\n\n.. |sub| replace:: one. two.\n";
    assert_eq!(
        fmt(src, 80),
        ".. [1] A note.\n   With two sentences.\n.. [#f] Auto.\n   Numbered.\n\n.. A comment. Not touched.\n   Still. The comment.\n\n.. _target: https://example.com/a. b\n\n.. |sub| replace:: one. two.\n"
    );
}

#[test]
fn doctest_and_line_blocks() {
    let src = ">>> f(1). g()\n2\n\n| Line one. Two.\n| Line three.\n";
    assert_eq!(fmt(src, 80), src);
}

#[test]
fn inline_markup_atomic() {
    let src = "Use ``foo.  bar()``. Then :func:`os.path.join`. See `the docs <https://x.y/z>`_ for more.\n";
    assert_eq!(
        fmt(src, 80),
        "Use ``foo.  bar()``.\nThen :func:`os.path.join`.\nSee `the docs <https://x.y/z>`_ for more.\n"
    );
}

#[test]
fn no_underline_or_escape_breaks() {
    // A line made of "---" alone would turn the line above into a title.
    let out = fmt(
        "aaaa bbbb cccc dddd eeee ---- ffff gggg hhhh iiii jjjj kkkk llll\n",
        30,
    );
    for line in out.lines() {
        assert!(!is_punct_line(line), "{out}");
    }
    let src = "Escaped\\\nnewline stays.\n";
    assert_eq!(fmt(src, 80), src);
}

fn is_punct_line(line: &str) -> bool {
    crate::scan::is_adornment(line)
}

#[test]
fn unexpected_indentation_left_alone() {
    let src = "Para one. Line two.\nline three.\n    indented. text.\n";
    let out = fmt(src, 80);
    assert!(
        out.starts_with("Para one. Line two.\nline three.\n"),
        "{out}"
    );
}

#[test]
fn nested_lists_and_items_with_paragraphs() {
    let src = "- Outer. Item.\n\n  Second para. Of outer.\n\n  * Inner. Item.\n";
    assert_eq!(
        fmt(src, 80),
        "- Outer.\n  Item.\n\n  Second para.\n  Of outer.\n\n  * Inner.\n    Item.\n"
    );
}

#[test]
fn ignore_directives() {
    let src = ".. sembrance-ignore\n\nKeep. This.\n\nWrap. This.\n\n.. sembrance-ignore-start\n\nKeep. Too.\n\n.. sembrance-ignore-end\n\nAnd. This.\n";
    assert_eq!(
        fmt(src, 80),
        ".. sembrance-ignore\n\nKeep. This.\n\nWrap.\nThis.\n\n.. sembrance-ignore-start\n\nKeep. Too.\n\n.. sembrance-ignore-end\n\nAnd.\nThis.\n"
    );
}

#[test]
fn crlf_preserved() {
    assert_eq!(
        fmt("One. Two.\r\nThree.\r\n", 80),
        "One.\r\nTwo. Three.\r\n".replace("Two. Three.", "Two.\r\nThree.")
    );
}

#[test]
fn keep_mode_keeps_clause_breaks() {
    let src = "This sentence is short,\nbut it was broken on purpose.\n";
    assert_eq!(fmt(src, 80), src);
    let reflow = Options {
        mode: Mode::Reflow,
        ..opts(80)
    };
    assert_eq!(
        format(src, &reflow),
        "This sentence is short, but it was broken on purpose.\n"
    );
}

#[test]
fn unchanged_paragraphs_keep_their_bytes() {
    // Two spaces after a period, and trailing spaces, survive when the
    // breaks do not change.
    let src = "One sentence.  \nAnother.\n";
    assert_eq!(fmt(src, 80), src);
}

#[test]
fn punctuation_line_never_becomes_an_underline() {
    // Joining the first two lines would make "----" the second line, an
    // underline that turns the first into a title.
    let src = "Some words here,\nand more words\n----\nend of it.\n";
    assert_eq!(fmt(src, 80), src);
}

#[test]
fn directive_head_stops_at_colon_lines() {
    // Any line starting with `:` might become an option when its end changes.
    let src =
        ".. versionchanged:: 3.4\n   Some text. More.\n   :not an option; value |sub|\n   :\n";
    assert_eq!(
        fmt(src, 80),
        ".. versionchanged:: 3.4\n   Some text.\n   More.\n   :not an option; value |sub|\n   :\n"
    );
}

#[test]
fn first_known_indent_is_kept() {
    // The body's indentation is 3 only because of "more."; joining it would
    // turn the block quote into a paragraph.
    let src = ".. [1] Text.\n   more.\n\n    Quoted. Text.\n";
    let out = fmt(src, 80);
    assert!(out.starts_with(".. [1] Text.\n   more.\n"), "{out}");
    let src = ".. note:: Text.\n   more.\n\n    Quoted. Text.\n";
    let out = fmt(src, 80);
    assert!(out.starts_with(".. note:: Text.\n   more.\n"), "{out}");
}

#[test]
fn admonition_head_is_content() {
    // The line after `.. note::` is content, here a directive.
    let src = ".. note::\n   .. index:: pair: integer; representation\n\n   Text. More.\n";
    assert_eq!(
        fmt(src, 30),
        ".. note::\n   .. index:: pair: integer; representation\n\n   Text.\n   More.\n"
    );
    let src = ".. note:: First. Then\n   - a list? No, text.\n";
    assert_eq!(
        fmt(src, 80),
        ".. note:: First.\n   Then\n   - a list?\n   No, text.\n"
    );
}

#[test]
fn bullet_before_underline() {
    // docutils checks for a bullet before a title underline, so joining
    // this item does not make "-" an underline.
    let src = "* - Joined\n    item.\n  -\n  - other\n";
    assert_eq!(fmt(src, 80), "* - Joined item.\n  -\n  - other\n");
}
