# sembrance

A fast formatter for [Semantic Line Breaks](https://sembr.org/):
one sentence per line, with long sentences split
where a person would split them, at clause boundaries.

It formats Markdown and reStructuredText files and the prose inside source code
(doc comments, docstrings and ordinary comments)
in more than a dozen programming languages,
using tree-sitter to find the comments.
It is a single binary with no runtime dependencies,
and it never changes anything but whitespace inside prose.

```console
$ sembrance README.md docs/ src/  # .md, .rst and source files
$ sembrance --check .          # exit 1 if anything would change (for CI)
$ sembrance --diff src/lib.rs  # show what would change
$ cat notes.md | sembrance     # stdin to stdout
```

## Installation

Prebuilt binaries for Linux, macOS and Windows are attached to each
[GitHub release](https://github.com/akx/sembrance/releases).
Each one has a build provenance attestation, which you can check with
`gh attestation verify sembrance-<target>.tar.gz --repo akx/sembrance`.

sembrance is not published on crates.io; to build from source, install it straight from the repository:

```console
$ cargo install --git https://github.com/akx/sembrance sembrance
$ cargo install --git https://github.com/akx/sembrance sembrance --features lang-all  # also C++, C#, Swift, Kotlin, PHP, Zig, Haskell, Elixir
```

## What it does

Given this hard-wrapped paragraph:

```markdown
Semantic line breaks are a technique for writing prose in plain text, in which
you break lines at the end of each sentence, and also at the end of clauses
where it makes sense. This makes diffs cleaner because a change to one clause
doesn't ripple through the rest of the paragraph; it also makes it easier to see
the structure of what you've written, e.g. when a sentence is too long. When the
sentence fits, though, it stays on one line.
```

`sembrance` produces:

```markdown
Semantic line breaks are a technique for writing prose in plain text,
in which you break lines at the end of each sentence,
and also at the end of clauses where it makes sense.
This makes diffs cleaner
because a change to one clause doesn't ripple through the rest of the paragraph;
it also makes it easier to see the structure of what you've written,
e.g. when a sentence is too long.
When the sentence fits, though, it stays on one line.
```

Every sentence starts a new line (SemBr rule 4).
A sentence that does not fit the width (80 columns by default,
prefixes included) is split at its best clause boundaries.
With `--width none` (or `0`) there is no limit:
every sentence goes on one line, and clause breaks stay only where you put them
(or everywhere, with `--clause-breaks`).
The preference order is roughly:

1. after `;`, `:` or a spaced dash;
2. after a comma before a conjunction
   (`, and`) or a relative clause (`, which`);
3. before a subordinate clause (`because`, `although`, `when`);
4. after any other comma, around parentheses;
5. before a preposition, an infinitive or `that`;
6. anywhere else, as a last resort.

A small dynamic program picks the combination of breaks
with the lowest total cost,
so one strong break beats several weak ones, and lines stay balanced.
It never breaks inside a hyphenated word, a code span or a link destination,
never leaves a line ending in "the" or "e.g.", and never splits an enumeration
("red, green, and blue") when there is a better place.

### Existing line breaks

By default, an existing line break is kept if it sits at a sentence
or clause boundary (someone probably put it there on purpose)
and joined otherwise (an editor probably hard-wrapped the text).
So text that is already in sembr comes back unchanged,
and hard-wrapped text is converted.

- `--reflow` ignores existing breaks and lays every paragraph out from scratch.
- `--insert-only` never removes a break, it only adds missing ones.
- `--clause-breaks` also breaks
  after every `;`, `:` and spaced dash, even in sentences that fit.

### Lenient line length

The width is a hard target by default,
so a clause that is a few columns too long gets cut somewhere in the middle.
With `--lenient`, a line may run up to 10% over the width
(or `--lenient=PCT` percent) when that keeps a clause in one piece.
Going over costs more than breaking at any clause boundary
(`;`, `, and`, `, which`, `because`, a comma), so those are still used first;
it costs less than breaking inside a clause
(before a preposition, an article, or between two words).
For example, at width 60:

```markdown
When it splits, the formatter rewrites every paragraph
of documentation carefully.
```

becomes, with `--lenient`:

```markdown
When it splits,
the formatter rewrites every paragraph of documentation carefully.
```

On the Rust book, `--lenient` produces about 2% fewer lines;
the extra lines it allows are all between 81 and 88 columns.

### Markdown

Only paragraphs are touched,
including those in lists, block quotes and footnotes.
Headings, tables, code blocks, HTML, front matter
and link definitions are left alone.

A new line break is never placed where it would change the document's structure,
for example before a `-`, `1.`, `#` or `>` that would start a list,
heading or quote.
After formatting, the document is parsed again with two independent parsers
(pulldown-cmark and comrak, which follows GitHub's cmark-gfm).
If either renders it differently in any way,
the offending paragraph is left as it was, with a warning.

### reStructuredText

`.rst` files get the same treatment as Markdown: only paragraphs change,
including those in bullet and enumerated lists, field lists (`:param x:`),
definition lists, block quotes and footnotes.
Titles, tables, literal blocks (after `::`), doctests, line blocks, comments,
targets and substitution definitions are left alone.

Directives are left alone unless they are known to contain prose:
admonitions (`.. note::`, `.. warning::`, `.. seealso::`),
Sphinx's `.. versionchanged::` family, containers like `.. topic::`
and `.. only::`,
and object descriptions (`.. function::`, `.. class::`, `.. py:method::`),
whose signatures are kept and whose bodies are formatted.
Code, `.. toctree::`, `.. math::`, `.. csv-table::`
and anything unknown are untouched.

reST decides what a block is from its first line and its indentation,
so new lines always keep the paragraph's indentation,
the first line keeps its first word,
and a line is never left holding only punctuation
(which would underline the line above as a title).
Paragraphs whose first line could turn into something else
(they start like an option, a field or an enumerated item) are not touched.

There is no reST parser in Rust, so `sembrance` uses its own block scanner,
which follows docutils' rules.
After formatting, the result is scanned again and a paragraph is left as it was
if the document's structure changed.
The scanner is also checked against docutils itself:
`scripts/rst_oracle.py` parses each formatted file
before and after with docutils
(Sphinx's roles and directives stubbed) and compares the document trees.
The Sphinx and CPython documentation, in five different modes,
parse the same before and after.

### Source code

`sembrance` rewraps own-line comments and doc comments,
keeping their comment markers and indentation.
Comments that trail code on the same line are never touched.

| Language | Doc comments | Body format |
|---|---|---|
| Rust, Swift, Zig | `///`, `//!`, `/** */` | Markdown (fences, lists, headings respected) |
| Python | docstrings, `#` | docstrings: reST, Google and NumPy sections, doctests, literal blocks |
| JavaScript, TypeScript, Java, Kotlin, PHP, C, C++ | `/** */` | JSDoc/Javadoc: `@param {T} name` kept together, `@example` untouched |
| Go | `//` | Go doc syntax: indented lines are code, never indented continuations |
| Ruby, shell, TOML, YAML, CSS, Lua, C#, Haskell, Elixir | comments | Markdown |

It skips tool directives
(`# noqa`, `// eslint-disable`, `//go:generate`, `# type: ignore`,
`// prettier-ignore` and many more), license headers, shebangs, decorative rules
(`// -----`), and groups of comments that look like commented-out code.

After editing, the file is parsed again with tree-sitter
and its tokens compared with the original;
if anything other than comments changed, the edit is dropped.

Run `sembrance --list-languages` to see which grammars are compiled in.
The default build includes the smaller grammars;
build with `--features lang-all` for C++, C#, Swift, Kotlin, PHP, Zig, Haskell
and Elixir (they add several megabytes each).

### Turning it off

- In Markdown, `<!-- sembrance-ignore -->` skips the next block,
  and `<!-- sembrance-ignore-start -->` … `<!-- sembrance-ignore-end -->` skips
  a region.
- In reStructuredText, the comments `.. sembrance-ignore`,
  `.. sembrance-ignore-start` and `.. sembrance-ignore-end` do the same.
- In code, a comment line `sembrance: off` … `sembrance: on` skips a region,
  and a docstring containing `sembrance: off` is skipped.

## Configuration

`sembrance` looks for `sembrance.toml`
or `.sembrance.toml` in the current directory and its parents.
Command-line options override it.

```toml
width = 80               # or "none" (or 0) for unlimited
mode = "keep"            # keep | reflow | insert-only
clause-breaks = false
lenient = 10             # percent a line may exceed width to keep a clause whole; 0 = strict
locale = "en"            # language of the prose, for sentence detection
extra-abbreviations = ["Ref", "Approx"]
comments = "all"         # all | doc-only | none
exclude = ["vendor/**", "CHANGELOG.md"]

[lang.python]
comments = "doc-only"
width = 88
```

Directories are walked respecting `.gitignore`.
Files named explicitly are always formatted,
and `.txt` files are formatted as plain text only when named explicitly.

### pre-commit

```yaml
- repo: https://github.com/akx/sembrance
  rev: v0.1.0
  hooks:
    - id: sembrance
```

## How it works

The workspace has five crates:

- `sembrance-core` is the engine.
  It knows nothing about file formats.
  It takes a paragraph as words and the gaps between them,
  finds sentence boundaries with Wikimedia's
  rule-based [sentencex](https://github.com/wikimedia/sentencex)
  (with code spans and URLs masked, and a pass that removes boundaries
  after abbreviations like "e.g." and "Fig."),
  classifies every other gap by clause type,
  and chooses breaks with an exact integer dynamic program.
- `sembrance-markdown` finds paragraphs with pulldown-cmark,
  computes each line's container prefix
  (`> `, list indentation), marks unsafe break points, and verifies the result.
- `sembrance-rst` scans reStructuredText blocks by docutils' rules,
  finds the paragraphs, and verifies the result the same way.
- `sembrance-code` finds comments with tree-sitter,
  groups adjacent comment lines,
  strips and restores the comment syntax, and hands the body
  to the Markdown, JSDoc, Go doc or Python docstring formatter.
- The root `sembrance` package is the binary: file walking (with `ignore`),
  parallel formatting (with `rayon`), `--check`, `--diff` and configuration.

The output is idempotent: formatting a formatted file changes nothing.
This is checked by randomized tests and on real repositories
(`scripts/corpus.sh` formats the Rust book, serde, requests, preact,
golang/example and the Sphinx and CPython documentation,
checks that a second run is a no-op,
that the code still compiles or parses to the same AST,
and that docutils parses every reST file the same way).

It is fast.
Formatting the Rust book's `src/` (2.7 MB of Markdown)
on an Apple Silicon laptop, measured with hyperfine:

| Tool | Time |
|---|---|
| sembrance | 28 ms |
| rumdl 0.3.5 (`reflow-mode = "semantic-line-breaks"`) | 103 ms |
| snapper-fmt 0.11.10 (`-w 80 --clause-breaks`) | 267 ms |

A single 3.7 MB document takes about 0.3 seconds on one core,
including both verification parsers.
CPython's `Doc/` directory (13.5 MB of reST) takes 0.15 seconds.

## Limitations

- Sentence and clause detection is rule-based.
  It is tuned for English;
  other languages get sentencex's sentence rules but English clause words.
- A sentence that starts with a lowercase word,
  or ends with an unknown abbreviation, may be joined to its neighbor.
  Add abbreviations with `extra-abbreviations`.
- One-line block comments and one-line docstrings are left on one line.
- Comments inside Markdown code fences are not formatted.
- In reST, paragraphs indented with tabs are left alone,
  and Sphinx directives from extensions are only formatted
  if they are in the built-in list of prose directives.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE)
or [MIT license](LICENSE-MIT) at your option.
