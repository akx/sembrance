use super::*;
use sembrance_core::Mode;

fn fmt_w(src: &str, width: usize) -> String {
    let opts = Options {
        width,
        ..Options::default()
    };
    let (out, report) = format_with(src, &opts, Flavor::Plain);
    assert_eq!(
        report.reverted, 0,
        "reverted paragraphs for:\n{src}\n---\n{out}"
    );
    assert!(verify::same_rendering(src, &out));
    let again = format(&out, &opts);
    assert_eq!(again, out, "not idempotent");
    out
}

fn fmt(src: &str) -> String {
    fmt_w(src, 80)
}

#[test]
fn simple_paragraph() {
    assert_eq!(
        fmt("# Title\n\nFirst sentence. Second sentence.\n"),
        "# Title\n\nFirst sentence.\nSecond sentence.\n"
    );
}

#[test]
fn leaves_other_blocks() {
    let src = "---\ntitle: Hi. There.\n---\n\n# Heading. Two.\n\n```\nCode. More code.\n```\n\n| a. b. | c |\n|---|---|\n| d. e. | f |\n\n<div>\nHtml. Block.\n</div>\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn list_items() {
    assert_eq!(
        fmt("- One. Two.\n- Three.\n\n1. Four. Five.\n10. Six. Seven.\n"),
        "- One.\n  Two.\n- Three.\n\n1. Four.\n   Five.\n10. Six.\n    Seven.\n"
    );
}

#[test]
fn loose_list_and_nested() {
    assert_eq!(
        fmt("- One. Two.\n\n  Para two. Yes.\n\n  - Nested. Item.\n"),
        "- One.\n  Two.\n\n  Para two.\n  Yes.\n\n  - Nested.\n    Item.\n"
    );
}

#[test]
fn task_list() {
    assert_eq!(
        fmt("- [ ] Do this. Then that.\n- [x] Done. Yes.\n"),
        "- [ ] Do this.\n      Then that.\n- [x] Done.\n      Yes.\n"
    );
}

#[test]
fn blockquote() {
    assert_eq!(
        fmt("> Quoted. Text here.\n>\n> > Nested. Quote.\n"),
        "> Quoted.\n> Text here.\n>\n> > Nested.\n> > Quote.\n"
    );
}

#[test]
fn keeps_existing_prefix_style() {
    assert_eq!(
        fmt("> Quoted text, and\n> more. Next one.\n"),
        "> Quoted text, and more.\n> Next one.\n"
    );
    // Lazy continuation stays lazy.
    assert_eq!(
        fmt("> Quoted text, and\nmore. Next one.\n"),
        "> Quoted text, and more.\nNext one.\n"
    );
}

#[test]
fn code_spans_are_atomic() {
    let src = "Run `cargo build --release. Now` first. Then `cargo test`.\n";
    assert_eq!(
        fmt(src),
        "Run `cargo build --release. Now` first.\nThen `cargo test`.\n"
    );
}

#[test]
fn code_span_across_lines() {
    let src = "Run `cargo\nbuild` now, and then\nwait.\n";
    assert_eq!(fmt(src), "Run `cargo build` now, and then wait.\n");
}

#[test]
fn hard_breaks_kept() {
    let src = "Line one  \nline two\\\nline three. Next.\n";
    assert_eq!(fmt(src), "Line one  \nline two\\\nline three.\nNext.\n");
}

#[test]
fn line_start_hazards() {
    // Breaking before "-" or "1." would start a list; before "#" a heading.
    let src = "The value is - as noted - unchanged. It went from 1. to 2. today.\n";
    let out = fmt(src);
    for line in out.lines() {
        assert!(
            !line.starts_with("- ") && !line.starts_with("2. ") && !line.starts_with("1. "),
            "{out}"
        );
    }
}

#[test]
fn hazard_during_clause_split() {
    // The best clause break would put "#" at a line start.
    let src = "This sentence is long enough that it must be split somewhere near the middle,\n# of course not before a hash mark.\n";
    // That is a heading in the source, so nothing to do; but in one paragraph:
    let src2 = "This sentence is long enough that it must be split somewhere near the middle, # of course not before a hash mark.\n";
    assert_eq!(fmt(src), src);
    let out = fmt(src2);
    assert!(out.lines().all(|l| !l.starts_with('#')), "{out}");
}

#[test]
fn links_and_images() {
    let src = "See [the documentation for this. It is long](https://example.com/docs). An ![image alt. Text](x.png) here.\n";
    assert_eq!(
        fmt(src),
        // Sentence ends inside link text are not split: the link stays readable.
        "See [the documentation for this. It is long](https://example.com/docs).\nAn ![image alt. Text](x.png) here.\n"
    );
}

#[test]
fn footnotes() {
    let src = "Text[^1]. More.\n\n[^1]: The note. It has two sentences.\n";
    assert_eq!(
        fmt(src),
        "Text[^1].\nMore.\n\n[^1]: The note.\n      It has two sentences.\n"
    );
}

#[test]
fn ignore_directives() {
    let src = "<!-- sembrance-ignore-start -->\n\nOne. Two.\n\n<!-- sembrance-ignore-end -->\n\nThree. Four.\n\n<!-- sembrance-ignore -->\nFive. Six.\n\nSeven. Eight.\n";
    assert_eq!(
        fmt(src),
        "<!-- sembrance-ignore-start -->\n\nOne. Two.\n\n<!-- sembrance-ignore-end -->\n\nThree.\nFour.\n\n<!-- sembrance-ignore -->\nFive. Six.\n\nSeven.\nEight.\n"
    );
}

#[test]
fn width_split_with_prefix() {
    let src = "> - This item is in a quote and a list, and it is long enough that it needs a clause break somewhere.\n";
    assert_eq!(
        fmt(src),
        "> - This item is in a quote and a list,\n>   and it is long enough that it needs a clause break somewhere.\n"
    );
}

#[test]
fn hard_wrapped_input() {
    let src = "This paragraph was hard-wrapped by an editor at a narrow width, so\nits line breaks fall in arbitrary places. A semantic formatter should\nrejoin them.\n";
    assert_eq!(
        fmt(src),
        "This paragraph was hard-wrapped by an editor at a narrow width,\nso its line breaks fall in arbitrary places.\nA semantic formatter should rejoin them.\n"
    );
}

#[test]
fn reflow_mode() {
    let opts = Options {
        mode: Mode::Reflow,
        ..Options::default()
    };
    assert_eq!(format("Short,\nclause.\n", &opts), "Short, clause.\n");
}

#[test]
fn crlf_untouched_outside() {
    let src = "# T\r\n\r\nOne. Two.\r\n";
    let out = format(src, &Options::default());
    assert!(out.starts_with("# T\r\n\r\n"));
    assert!(verify::same_rendering(src, &out));
}

#[test]
fn doc_tags_flavor() {
    let opts = Options {
        width: 40,
        ..Options::default()
    };
    let src = "Returns the {@link Foo bar baz} value. Always.\n\n@param x the input, which is used for things @see other\n";
    let (out, report) = format_with(src, &opts, Flavor::DocTags);
    assert_eq!(report.reverted, 0);
    assert!(out.contains("{@link Foo bar baz}"), "{out}");
    assert!(
        out.lines().filter(|l| l.starts_with('@')).count() == 1,
        "{out}"
    );
}

#[test]
fn render_equivalence_on_samples() {
    let samples = [
        "Hello *emphasis. Across* sentences. **Strong, and long, text** here.\n",
        "A <span title=\"a b\">tag. Here</span>. Done.\n",
        "Math $a + b. c$ inline. More.\n",
        "Escapes \\* here. And \\# there.\n",
        "Autolink <https://example.com/a.b>. Next.\n",
        "Setext heading. Two\n===\n\nPara. After.\n",
        "* Star item. Two.\n+ Plus item. Two.\n",
        "Term with trailing spaces at end.   \nNext line. Here.\n",
    ];
    for s in samples {
        fmt(s);
    }
}
