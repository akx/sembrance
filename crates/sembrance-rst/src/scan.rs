//! A block scanner for reStructuredText.
//!
//! It is not a reST parser. It follows docutils' block rules (indentation,
//! markers, the second-line checks of the `Text` state) just closely enough
//! to find paragraphs whose line breaks may change, and treats everything
//! else as opaque: titles, tables, literal and doctest blocks, line blocks,
//! comments, targets, and directives except those known to contain prose.
//!
//! Inside a paragraph, docutils only looks at the first line (to decide
//! what kind of block it is) and the second (title underline, indentation),
//! so a paragraph can be rewrapped freely as long as its first word stays
//! first, no new line is indented, and no new line is a lone run of
//! punctuation.

/// One source line, without its line ending.
pub struct Line<'a> {
    pub text: &'a str,
    /// Byte offset of the line in the source.
    pub start: usize,
    /// The line ends in `\r\n`.
    pub cr: bool,
}

pub struct Doc<'a> {
    pub lines: Vec<Line<'a>>,
}

impl<'a> Doc<'a> {
    pub fn new(src: &'a str) -> Self {
        let mut lines = Vec::new();
        let mut start = 0;
        for raw in src.split_inclusive('\n') {
            let text = raw.strip_suffix('\n').unwrap_or(raw);
            let (text, cr) = match text.strip_suffix('\r') {
                Some(t) => (t, true),
                None => (text, false),
            };
            lines.push(Line { text, start, cr });
            start += raw.len();
        }
        Doc { lines }
    }

    /// Character column of byte `byte` in line `idx`, with tabs expanded to
    /// multiples of 8 as docutils does.
    fn col(&self, idx: usize, byte: usize) -> usize {
        let mut c = 0;
        for ch in self.lines[idx].text[..byte].chars() {
            c = if ch == '\t' { (c / 8 + 1) * 8 } else { c + 1 };
        }
        c
    }

    pub fn scan(&self) -> Scan {
        let mut s = Scanner {
            doc: self,
            paras: Vec::new(),
            signature: Vec::new(),
        };
        let all: Vec<Rl> = (0..self.lines.len())
            .map(|idx| Rl {
                idx,
                pre: 0,
                base: 0,
            })
            .collect();
        s.region(&all, 0, None, false, false);
        Scan {
            paras: s.paras,
            signature: s.signature,
        }
    }
}

/// A line as seen from inside a nested region (a list item, a directive
/// body): its content starts at byte `pre`, whose column is `base`.
#[derive(Clone, Copy, Debug)]
pub struct Rl {
    pub idx: usize,
    pub pre: usize,
    pub base: usize,
}

/// A paragraph that may be rewrapped. Every line's text starts at its `pre`.
pub struct Para {
    pub lines: Vec<Rl>,
    /// Prefix for new continuation lines.
    pub cont: String,
    /// The paragraph is a directive's argument or first-line content, where
    /// a line starting with `:` would become an option.
    pub head: bool,
}

/// What the scanner saw, in order, used to check that formatting did not
/// change the document's structure.
#[derive(Debug, PartialEq, Eq)]
pub enum Sig {
    /// Nesting depth and whitespace-collapsed text.
    Para(usize, String),
    /// Nesting depth, kind and text.
    Opaque(usize, &'static str, String),
}

pub struct Scan {
    pub paras: Vec<Para>,
    pub signature: Vec<Sig>,
}

/// Directives whose content (after the first blank line) is body elements.
const PROSE_CONTENT: &[&str] = &[
    // docutils
    "attention",
    "caution",
    "danger",
    "error",
    "hint",
    "important",
    "note",
    "tip",
    "warning",
    "admonition",
    "topic",
    "sidebar",
    "epigraph",
    "highlights",
    "pull-quote",
    "compound",
    "container",
    "figure",
    "list-table",
    // Sphinx
    "seealso",
    "todo",
    "versionadded",
    "versionchanged",
    "versionremoved",
    "deprecated",
    "only",
    "glossary",
    "hlist",
    "centered",
    // Sphinx domain objects (`py:function`, `c:macro`, ...)
    "function",
    "method",
    "class",
    "attribute",
    "data",
    "exception",
    "module",
    "decorator",
    "decoratormethod",
    "classmethod",
    "staticmethod",
    "abstractmethod",
    "coroutinefunction",
    "coroutinemethod",
    "property",
    "type",
    "macro",
    "member",
    "var",
    "struct",
    "union",
    "enum",
    "enumerator",
    "concept",
    "envvar",
    "option",
    "cmdoption",
    "describe",
    "object",
    "confval",
    "event",
    "directive",
    "role",
    // CPython's documentation
    "deprecated-removed",
    "impl-detail",
    "audit-event",
    "opcode",
    "pdbcommand",
    "2to3fixer",
];

/// What the text right after a directive's name is.
#[derive(Clone, Copy)]
enum Head {
    /// The start of the content (admonitions take no arguments).
    Content,
    /// An argument that is inline text, after this many other arguments
    /// (`.. versionchanged:: 3.4 Text...`).
    Inline(usize),
}

fn prose_head(name: &str) -> Option<Head> {
    Some(match name {
        "attention" | "caution" | "danger" | "error" | "hint" | "important" | "note" | "tip"
        | "warning" | "seealso" | "todo" => Head::Content,
        "impl-detail" => Head::Inline(0),
        "versionadded" | "versionchanged" | "versionremoved" | "deprecated" => Head::Inline(1),
        "deprecated-removed" => Head::Inline(2),
        _ => return None,
    })
}

struct Scanner<'d, 'a> {
    doc: &'d Doc<'a>,
    paras: Vec<Para>,
    signature: Vec<Sig>,
}

/// A line made of one repeated 7-bit punctuation character (a section
/// underline or overline, or a transition).
pub fn is_adornment(t: &str) -> bool {
    let t = t.trim_end();
    let mut chars = t.chars();
    match chars.next() {
        Some(c) if c.is_ascii_punctuation() => chars.all(|x| x == c),
        _ => false,
    }
}

fn is_bullet(t: &str) -> Option<usize> {
    let c = t.chars().next()?;
    if !matches!(c, '*' | '+' | '-' | '•' | '‣' | '⁃') {
        return None;
    }
    let rest = &t[c.len_utf8()..];
    let spaces = rest.len() - rest.trim_start_matches(' ').len();
    (rest.is_empty() || spaces > 0).then_some(c.len_utf8() + spaces)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Seq {
    Arabic,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
    Auto,
}

/// An enumerator (`1.`, `a)`, `(iv)`, `#.`) at the start of `t`, followed
/// by spaces or the end of the line: returns its length including the
/// spaces, the sequence, the ordinal and the format (prefix and suffix).
fn enumerator(t: &str) -> Option<(usize, Seq, u32, (&'static str, &'static str))> {
    let paren = t.starts_with('(');
    let body = &t[paren as usize..];
    let k = body
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '#'))
        .unwrap_or(body.len());
    let label = &body[..k];
    let after = &body[k..];
    let fmt: (&'static str, &'static str) = if paren {
        after.starts_with(')').then_some(("(", ")"))?
    } else if after.starts_with('.') {
        ("", ".")
    } else if after.starts_with(')') {
        ("", ")")
    } else {
        return None;
    };
    let (seq, ord) = if label == "#" {
        (Seq::Auto, 0)
    } else if !label.is_empty() && label.len() <= 9 && label.bytes().all(|b| b.is_ascii_digit()) {
        (Seq::Arabic, label.parse().ok()?)
    } else if label == "i" {
        (Seq::LowerRoman, 1)
    } else if label == "I" {
        (Seq::UpperRoman, 1)
    } else if label.len() == 1 && label.as_bytes()[0].is_ascii_lowercase() {
        (Seq::LowerAlpha, (label.as_bytes()[0] - b'a' + 1) as u32)
    } else if label.len() == 1 && label.as_bytes()[0].is_ascii_uppercase() {
        (Seq::UpperAlpha, (label.as_bytes()[0] - b'A' + 1) as u32)
    } else if label.len() > 1 && label.bytes().all(|b| b"ivxlcdm".contains(&b)) {
        (Seq::LowerRoman, from_roman(&label.to_ascii_uppercase())?)
    } else if label.len() > 1 && label.bytes().all(|b| b"IVXLCDM".contains(&b)) {
        (Seq::UpperRoman, from_roman(label)?)
    } else {
        return None;
    };
    let end = paren as usize + k + 1;
    let rest = &t[end..];
    let spaces = rest.len() - rest.trim_start_matches(' ').len();
    (rest.is_empty() || spaces > 0).then_some((end + spaces, seq, ord, fmt))
}

const ROMAN: &[(u32, &str)] = &[
    (1000, "M"),
    (900, "CM"),
    (500, "D"),
    (400, "CD"),
    (100, "C"),
    (90, "XC"),
    (50, "L"),
    (40, "XL"),
    (10, "X"),
    (9, "IX"),
    (5, "V"),
    (4, "IV"),
    (1, "I"),
];

fn to_roman(mut n: u32) -> String {
    let mut s = String::new();
    for &(v, r) in ROMAN {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

/// A valid (canonical) roman numeral.
fn from_roman(s: &str) -> Option<u32> {
    let mut rest = s;
    let mut n = 0;
    for &(v, r) in ROMAN {
        while let Some(r2) = rest.strip_prefix(r) {
            n += v;
            rest = r2;
        }
    }
    (rest.is_empty() && n > 0 && n < 5000 && to_roman(n) == s).then_some(n)
}

fn make_enumerator(seq: Seq, ord: u32) -> Option<String> {
    Some(match seq {
        Seq::Arabic => ord.to_string(),
        Seq::LowerAlpha if ord <= 26 => ((b'a' + ord as u8 - 1) as char).to_string(),
        Seq::UpperAlpha if ord <= 26 => ((b'A' + ord as u8 - 1) as char).to_string(),
        Seq::LowerRoman => to_roman(ord).to_lowercase(),
        Seq::UpperRoman => to_roman(ord),
        Seq::Auto => "#".into(),
        _ => return None,
    })
}

/// docutils' field marker: `:name:` followed by spaces or the end of line.
/// Returns its length including the spaces.
pub fn field_marker(t: &str) -> Option<usize> {
    let b = t.as_bytes();
    if b.first() != Some(&b':') || matches!(b.get(1), None | Some(b':' | b' ')) {
        return None;
    }
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b':' => match b.get(i + 1) {
                None | Some(b' ') => {
                    if b[i - 1] == b' ' {
                        return None;
                    }
                    let spaces = b[i + 1..].iter().take_while(|&&c| c == b' ').count();
                    return Some(i + 1 + spaces);
                }
                Some(b'`') => return None,
                _ => i += 1,
            },
            _ => i += 1,
        }
    }
    None
}

fn is_simple_table_border(t: &str) -> bool {
    let t = t.trim_end();
    t.starts_with('=') && t.contains(' ') && t.bytes().all(|b| b == b'=' || b == b' ')
}

/// Paragraphs starting like this are left alone: a different line break in
/// their first line could turn them into an option list, a field list, an
/// enumerated list or a table.
fn risky_start(t: &str) -> bool {
    let first = t.split([' ', '\t']).next().unwrap_or("");
    t.starts_with(['-', '+', '/', ':', '=', '.', '>', '#', '|', '—', '―'])
        || is_adornment(first)
        || enumerator(first).is_some()
}

fn blank_out(s: &str) -> String {
    s.chars()
        .map(|c| if c == '\t' { '\t' } else { ' ' })
        .collect()
}

impl<'a> Scanner<'_, 'a> {
    fn line(&self, l: Rl) -> &'a str {
        self.doc.lines[l.idx].text
    }

    fn content(&self, l: Rl) -> &'a str {
        &self.line(l)[l.pre..]
    }

    fn blank(&self, l: Rl) -> bool {
        self.content(l).trim().is_empty()
    }

    fn indent(&self, l: Rl) -> usize {
        let c = self.content(l);
        let ws = c.len() - c.trim_start_matches([' ', '\t']).len();
        self.doc.col(l.idx, l.pre + ws).saturating_sub(l.base)
    }

    /// The line seen from a region indented `by` more columns.
    fn shift(&self, l: Rl, by: usize) -> Rl {
        let target = l.base + by;
        let line = self.line(l).as_bytes();
        let mut pre = l.pre;
        while pre < line.len()
            && matches!(line[pre], b' ' | b'\t')
            && self.doc.col(l.idx, pre) < target
        {
            pre += 1;
        }
        Rl {
            idx: l.idx,
            pre,
            base: target,
        }
    }

    /// The line seen from a region starting `off` bytes into its content.
    fn at(&self, l: Rl, off: usize) -> Rl {
        let pre = l.pre + off;
        Rl {
            idx: l.idx,
            pre,
            base: self.doc.col(l.idx, pre),
        }
    }

    fn prefix(&self, l: Rl) -> String {
        self.line(l)[..l.pre].to_string()
    }

    /// The end of the block made of line `i` and the indented (or blank)
    /// lines after it, without trailing blank lines.
    fn indented_end(&self, ls: &[Rl], i: usize) -> usize {
        let mut j = i + 1;
        while j < ls.len() && (self.blank(ls[j]) || self.indent(ls[j]) > 0) {
            j += 1;
        }
        while j > i + 1 && self.blank(ls[j - 1]) {
            j -= 1;
        }
        j
    }

    fn until_blank(&self, ls: &[Rl], i: usize) -> usize {
        let mut j = i + 1;
        while j < ls.len() && !self.blank(ls[j]) {
            j += 1;
        }
        j
    }

    /// The end of a block that may contain blank lines followed by indented
    /// ones: it ends at a blank line followed by an unindented line.
    fn block_end(&self, ls: &[Rl], i: usize) -> usize {
        let mut j = i + 1;
        while j < ls.len() {
            if !self.blank(ls[j]) && self.indent(ls[j]) == 0 && self.blank(ls[j - 1]) {
                break;
            }
            j += 1;
        }
        while j > i + 1 && self.blank(ls[j - 1]) {
            j -= 1;
        }
        j
    }

    /// The lines `from..to` shifted by their smallest indentation, and that
    /// indentation.
    fn dedent(&self, ls: &[Rl], from: usize, to: usize) -> (Vec<Rl>, Option<usize>) {
        let m = ls[from..to]
            .iter()
            .filter(|l| !self.blank(**l))
            .map(|l| self.indent(*l))
            .min();
        let shifted = ls[from..to]
            .iter()
            .map(|l| self.shift(*l, m.unwrap_or(0)))
            .collect();
        (shifted, m)
    }

    fn opaque(&mut self, ls: &[Rl], depth: usize, kind: &'static str) {
        let text: Vec<&str> = ls.iter().map(|l| self.content(*l)).collect();
        self.signature
            .push(Sig::Opaque(depth, kind, text.join("\n")));
    }

    /// A marker whose line continues with a paragraph: only the marker
    /// itself is fixed.
    fn marker(&mut self, l: Rl, len: usize, depth: usize, kind: &'static str) {
        let text = self.content(l)[..len].trim_end().to_string();
        self.signature.push(Sig::Opaque(depth, kind, text));
    }

    fn para(&mut self, lines: Vec<Rl>, depth: usize, cont: String, head: bool) {
        let text: Vec<&str> = lines.iter().map(|l| self.content(*l)).collect();
        let text = text.join(" ");
        self.signature.push(Sig::Para(
            depth,
            text.split_whitespace().collect::<Vec<_>>().join(" "),
        ));
        let tabbed =
            cont.contains('\t') || lines.iter().any(|l| self.line(*l)[..l.pre].contains('\t'));
        if !tabbed {
            self.paras.push(Para { lines, cont, head });
        }
    }

    /// Scan a region: lines whose content starts at their `pre`, at
    /// relative indentation 0. `default_cont` is the prefix for new lines
    /// when no line after the first shows it.
    ///
    /// In a `first_known` region (a field body, a footnote) the indentation
    /// of the lines after the first is their smallest one, so it depends on
    /// the first paragraph's continuation lines when nothing else is at it.
    /// With `head_first`, the region starts with a directive's head, where a
    /// line starting with `:` would be an option.
    fn region(
        &mut self,
        ls: &[Rl],
        depth: usize,
        default_cont: Option<String>,
        first_known: bool,
        head_first: bool,
    ) {
        let n = ls.len();
        if n == 0 {
            return;
        }
        let cont = ls
            .iter()
            .skip(1)
            .find(|l| !self.blank(**l) && self.doc.col(l.idx, l.pre) == l.base)
            .map(|l| self.prefix(*l))
            .or(default_cont)
            .unwrap_or_else(|| self.prefix(ls[0]));
        let mut ignore_next = false;
        let mut i = 0;
        while i < n {
            if self.blank(ls[i]) {
                i += 1;
                continue;
            }
            let t = self.content(ls[i]);
            if self.indent(ls[i]) > 0 {
                // A block quote (or the rest of something we did not
                // recognize).
                let mut j = i + 1;
                while j < n && (self.blank(ls[j]) || self.indent(ls[j]) > 0) {
                    j += 1;
                }
                while self.blank(ls[j - 1]) {
                    j -= 1;
                }
                if ignore_next {
                    self.opaque(&ls[i..j], depth, "ignored");
                    ignore_next = false;
                } else {
                    let (inner, _) = self.dedent(ls, i, j);
                    self.region(&inner, depth + 1, None, false, false);
                }
                i = j;
                continue;
            }
            let trimmed = t.trim_end();
            if trimmed == ".. sembrance-ignore-start" {
                let j = (i + 1..n)
                    .find(|&k| {
                        self.indent(ls[k]) == 0
                            && self.content(ls[k]).trim_end() == ".. sembrance-ignore-end"
                    })
                    .map_or(n, |k| k + 1);
                self.opaque(&ls[i..j], depth, "ignored");
                i = j;
                continue;
            }
            if trimmed == ".. sembrance-ignore" {
                self.opaque(&ls[i..i + 1], depth, "comment");
                ignore_next = true;
                i += 1;
                continue;
            }
            if ignore_next {
                let j = self.block_end(ls, i);
                self.opaque(&ls[i..j], depth, "ignored");
                ignore_next = false;
                i = j;
                continue;
            }
            if t == ".." || t.starts_with(".. ") {
                i = self.explicit(ls, i, depth);
                continue;
            }
            if t == "__" || t.starts_with("__ ") {
                let j = self.indented_end(ls, i);
                self.opaque(&ls[i..j], depth, "target");
                i = j;
                continue;
            }
            if let Some(m) = is_bullet(t) {
                i = self.item(ls, i, m, depth);
                continue;
            }
            if is_adornment(t) {
                // An overline title, a transition, or a one-column table.
                let j = if i + 2 < n
                    && !self.blank(ls[i + 1])
                    && self.content(ls[i + 2]).trim_end() == trimmed
                {
                    i + 3
                } else {
                    self.until_blank(ls, i)
                };
                self.opaque(&ls[i..j], depth, "adornment");
                i = j;
                continue;
            }
            if t.starts_with("+-") || t.starts_with("+=") {
                let j = self.until_blank(ls, i);
                self.opaque(&ls[i..j], depth, "table");
                i = j;
                continue;
            }
            if is_simple_table_border(t) {
                let j = (i + 1..n)
                    .find(|&k| {
                        is_simple_table_border(self.content(ls[k]))
                            && (k + 1 == n || self.blank(ls[k + 1]))
                    })
                    .map_or_else(|| self.until_blank(ls, i), |k| k + 1);
                self.opaque(&ls[i..j], depth, "table");
                i = j;
                continue;
            }
            if t == ">>>" || t.starts_with(">>> ") || t == "|" || t.starts_with("| ") {
                let j = self.until_blank(ls, i);
                self.opaque(&ls[i..j], depth, "lines");
                i = j;
                continue;
            }
            if let Some((m, seq, ord, (pre, suf))) = enumerator(t) {
                // docutils: an enumerated list item must be followed by a
                // blank line, an indented line or the next item.
                let valid = i + 1 == n || self.blank(ls[i + 1]) || self.indent(ls[i + 1]) > 0 || {
                    let next = self.content(ls[i + 1]);
                    let auto = format!("{pre}#{suf} ");
                    make_enumerator(seq, ord + 1)
                        .is_some_and(|e| next.starts_with(&format!("{pre}{e}{suf} ")))
                        || next.starts_with(&auto)
                };
                if valid {
                    i = self.item(ls, i, m, depth);
                    continue;
                }
            }
            if let Some(m) = field_marker(t) {
                let end = self.indented_end(ls, i);
                let first = self.at(ls[i], m);
                let (rest, _) = self.dedent(ls, i + 1, end);
                let mut body = vec![first];
                body.extend(rest);
                let default = format!("{}   ", blank_out(&self.prefix(ls[i])));
                self.marker(ls[i], m, depth, "field");
                self.region(&body, depth + 1, Some(default), true, false);
                i = end;
                continue;
            }
            // Plain text from here on, as docutils' `Text` state sees it.
            // A section title: the next line is an underline.
            if i + 1 < n
                && !self.blank(ls[i + 1])
                && self.indent(ls[i + 1]) == 0
                && is_adornment(self.content(ls[i + 1]))
            {
                self.opaque(&ls[i..i + 2], depth, "title");
                i += 2;
                continue;
            }
            // A definition list item: the next line is indented.
            if i + 1 < n && !self.blank(ls[i + 1]) && self.indent(ls[i + 1]) > 0 {
                let end = self.indented_end(ls, i);
                self.opaque(&ls[i..i + 1], depth, "term");
                let (def, _) = self.dedent(ls, i + 1, end);
                self.region(&def, depth + 1, None, false, false);
                i = end;
                continue;
            }
            // A paragraph runs to a blank line or a change of indentation.
            let mut j = i + 1;
            while j < n && !self.blank(ls[j]) && self.indent(ls[j]) == 0 {
                j += 1;
            }
            let unexpected_indent = j < n && !self.blank(ls[j]) && self.indent(ls[j]) > 0;
            let sets_indent = first_known
                && i == 0
                && j > 1
                && ls[j..].iter().any(|l| !self.blank(*l))
                && ls[j..]
                    .iter()
                    .all(|l| self.blank(*l) || self.indent(*l) > 0);
            // A line of punctuation inside the paragraph could become its
            // second line, a title underline, when the lines above it join.
            let punct_line = ls[i + 1..j].iter().any(|l| is_adornment(self.content(*l)));
            if unexpected_indent || punct_line || sets_indent || risky_start(t) {
                self.opaque(&ls[i..j], depth, "text");
            } else {
                let lines = ls[i..j].to_vec();
                let pcont = if j > i + 1 {
                    self.prefix(ls[i + 1])
                } else {
                    cont.clone()
                };
                self.para(lines, depth, pcont, head_first && i == 0);
            }
            let literal = self.content(ls[j - 1]).trim_end().ends_with("::");
            i = j;
            if literal {
                let mut k = i;
                while k < n && self.blank(ls[k]) {
                    k += 1;
                }
                if k < n && self.indent(ls[k]) > 0 {
                    let mut e = k + 1;
                    while e < n && (self.blank(ls[e]) || self.indent(ls[e]) > 0) {
                        e += 1;
                    }
                    while self.blank(ls[e - 1]) {
                        e -= 1;
                    }
                    self.opaque(&ls[k..e], depth, "literal");
                    i = e;
                } else if k < n
                    && self
                        .content(ls[k])
                        .starts_with(|c: char| c.is_ascii_punctuation())
                {
                    let e = self.until_blank(ls, k);
                    self.opaque(&ls[k..e], depth, "literal");
                    i = e;
                }
            }
        }
    }

    /// A bullet or enumerated list item whose marker (with the spaces after
    /// it) is `m` bytes long. Its body is the text after the marker and the
    /// following lines indented at least as far.
    fn item(&mut self, ls: &[Rl], i: usize, m: usize, depth: usize) -> usize {
        let first = self.at(ls[i], m);
        let textcol = first.base - ls[i].base;
        let mut end = i + 1;
        while end < ls.len() && (self.blank(ls[end]) || self.indent(ls[end]) >= textcol) {
            end += 1;
        }
        while end > i + 1 && self.blank(ls[end - 1]) {
            end -= 1;
        }
        let mut body = vec![first];
        body.extend(ls[i + 1..end].iter().map(|l| self.shift(*l, textcol)));
        let default = blank_out(&self.line(first)[..first.pre]);
        self.marker(ls[i], m, depth, "item");
        self.region(&body, depth + 1, Some(default), false, false);
        end
    }

    /// Explicit markup: footnotes, citations, targets, substitution
    /// definitions, directives and comments.
    fn explicit(&mut self, ls: &[Rl], i: usize, depth: usize) -> usize {
        let t = self.content(ls[i]);
        // An empty comment does not take the indented block after it.
        if t.trim_end() == ".." && (i + 1 == ls.len() || self.blank(ls[i + 1])) {
            self.opaque(&ls[i..i + 1], depth, "comment");
            return i + 1;
        }
        let end = self.indented_end(ls, i);
        let rest = t[2..].trim_start_matches(' ');
        let rest_at = t.len() - rest.len();
        let default = format!("{}   ", blank_out(&self.prefix(ls[i])));

        // Footnote or citation: `.. [label] body`.
        if let Some(label) = rest.strip_prefix('[')
            && let Some(close) = label.find(']')
            && close > 0
            && !label[..close].contains(char::is_whitespace)
            && (label[close + 1..].is_empty() || label[close + 1..].starts_with(' '))
        {
            let after = &label[close + 1..];
            let off = rest_at + 1 + close + 1 + (after.len() - after.trim_start().len());
            let first = self.at(ls[i], off);
            let (others, _) = self.dedent(ls, i + 1, end);
            let mut body = vec![first];
            body.extend(others);
            self.marker(ls[i], off, depth, "footnote");
            self.region(&body, depth + 1, Some(default), true, false);
            return end;
        }

        // Directive: `.. name:: arguments`.
        let directive = rest.find("::").and_then(|k| {
            let name = &rest[..k];
            let after = &rest[k + 2..];
            let ok = !name.is_empty()
                && name.starts_with(|c: char| c.is_ascii_alphanumeric())
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_:.+".contains(c))
                && (after.is_empty() || after.starts_with(' '));
            ok.then_some((name, rest_at + k + 2))
        });
        let Some((name, args_at)) = directive else {
            // A target, a substitution definition or a comment.
            self.opaque(&ls[i..end], depth, "explicit");
            return end;
        };
        let local = name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase();
        let blank_at = (i + 1..end).find(|&k| self.blank(ls[k])).unwrap_or(end);
        let (all, m) = self.dedent(ls, i + 1, end);
        let head_lines = &all[..blank_at - (i + 1)];
        let content = if blank_at < end {
            &all[blank_at + 1 - (i + 1)..]
        } else {
            &[][..]
        };

        // The head: the directive line and the lines up to the first blank.
        // Options (`:name: value`) end it; so does any line that starts with
        // `:`, since a change at its end could make it an option.
        let opts_from = head_lines
            .iter()
            .position(|l| self.content(*l).starts_with(':'))
            .unwrap_or(head_lines.len());
        let line_rest = &t[args_at..];
        let args_off = args_at + (line_rest.len() - line_rest.trim_start().len());
        match prose_head(&local) {
            // Admonitions take no arguments: the text on the directive line,
            // the head and the content are all content, one region.
            Some(Head::Content) if opts_from == head_lines.len() => {
                self.marker(ls[i], args_off, depth, "directive");
                if args_off < t.trim_end().len() {
                    let mut body = vec![self.at(ls[i], args_off)];
                    body.extend(all.iter().copied());
                    self.region(&body, depth + 1, Some(default), true, true);
                } else {
                    self.region(&all, depth + 1, None, false, true);
                }
                return end;
            }
            Some(Head::Inline(skip)) => {
                match self.inline_head(ls[i], args_off, skip, &all, opts_from) {
                    Some((off, lines)) => {
                        self.marker(ls[i], off, depth, "directive");
                        let pcont = if lines.len() > 1 {
                            self.prefix(lines[1])
                        } else {
                            // Any indentation continues the head; use the block's.
                            all.iter()
                                .find(|l| !self.blank(**l))
                                .filter(|_| m.is_some())
                                .map_or(default, |l| self.prefix(*l))
                        };
                        self.para(lines, depth + 1, pcont, true);
                        self.opaque(&head_lines[opts_from..], depth, "options");
                    }
                    None => self.opaque(&ls[i..blank_at], depth, "directive"),
                }
            }
            _ => self.opaque(&ls[i..blank_at], depth, "directive"),
        }
        if PROSE_CONTENT.contains(&local.as_str()) {
            self.region(content, depth + 1, None, false, false);
        } else if !content.is_empty() {
            self.opaque(content, depth, "directive content");
        }
        end
    }

    /// The paragraph of a directive whose head is inline text: from the
    /// directive line after `skip` arguments, through the head's lines
    /// before `opts_from`. `all` is the rest of the directive block.
    fn inline_head(
        &self,
        line: Rl,
        args_off: usize,
        skip: usize,
        all: &[Rl],
        opts_from: usize,
    ) -> Option<(usize, Vec<Rl>)> {
        let t = self.content(line);
        let mut off = args_off;
        for _ in 0..skip {
            let r = &t[off..];
            let w = r.find(' ').unwrap_or(r.len());
            if w == 0 {
                return None;
            }
            let r = &r[w..];
            off += w + (r.len() - r.trim_start().len());
        }
        let first_on_line = off < t.trim_end().len();
        let mut lines = Vec::new();
        if first_on_line {
            lines.push(self.at(line, off));
        }
        for l in &all[..opts_from] {
            if self.indent(*l) > 0 {
                return None;
            }
            lines.push(*l);
        }
        // Joining the head's continuation lines into the directive line
        // must not change the indentation of the block.
        let rest = &all[opts_from..];
        let others_deeper = rest.iter().any(|l| !self.blank(*l))
            && rest.iter().all(|l| self.blank(*l) || self.indent(*l) > 0);
        if lines.is_empty() || first_on_line && lines.len() > 1 && others_deeper {
            return None;
        }
        Some((off, lines))
    }
}
