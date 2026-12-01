//! Choosing line breaks.
//!
//! Sentence ends, forced breaks and (in [`Mode::Keep`]) deliberate existing
//! breaks split a paragraph into segments.
//! A segment that fits the width stays on one line.
//! A segment that does not is split by a dynamic program that minimizes
//!
//! ```text
//! Σ break penalty (by clause class) + overflow cost + imbalance + short-line cost
//! ```
//!
//! so that one strong clause break beats several weak ones, and plain word
//! breaks are used only when no clause break can make the lines fit.

use crate::clause::{self, Class};
use crate::sentence::sentence_ends;
use crate::{Block, Mode, Options};

// Costs are integers in thousandths of a point, so that sums are exact and
// a second pass over the same text reaches exactly the same optimum.

/// Lines shorter than this many columns are penalized in a split segment.
const MIN_LINE: usize = 15;
const SHORT_LINE_COST: i64 = 40_000;
const SINGLE_WORD_COST: i64 = 150_000;
const OVERFLOW_BASE: i64 = 1_000_000;
const OVERFLOW_PER_COL: i64 = 60_000;
/// In lenient mode, going slightly over the width costs more than any clause
/// boundary break (`Paren` and better, up to 48 points) but less than a
/// break inside a clause (`Conj`, `Phrase`, `Det`, `Word`: 90 points and up),
/// so the extra room is only used to keep a clause in one piece.
const SOFT_OVERFLOW_BASE: i64 = 55_000;
const SOFT_OVERFLOW_PER_COL: i64 = 5_000;
const BALANCE_WEIGHT: i64 = 20_000;
const PAREN_COST: i64 = 40_000;

/// Cost of a (partial) layout, compared lexicographically: the real cost,
/// then an arbitrary but fixed per-gap tiebreaker so the optimum is unique.
type Cost = (i64, i64);

fn tiebreak(gap: usize) -> i64 {
    ((gap as u64).wrapping_mul(2_654_435_761) % 1_000_003) as i64
}
/// Never let the usable width drop below this, however deep the prefix.
const MIN_AVAIL: usize = 20;

/// Decide, for every gap in `block`, whether it becomes a line break.
pub fn layout(block: &Block, opts: &Options) -> Vec<bool> {
    let n = block.words.len();
    if n < 2 {
        return Vec::new();
    }
    let ends = sentence_ends(&block.words, opts);
    let classes = clause::classify_all(&block.words, &ends);
    let depths = clause::paren_depths(&block.words);

    let mut breaks = vec![false; n - 1];
    let mut allowed = vec![true; n - 1];
    for (i, gap) in block.gaps.iter().enumerate() {
        let class = classes[i];
        // An existing break was valid in the source, so a hazard check
        // (which is conservative) does not apply to it.
        allowed[i] = !gap.forbidden || gap.had_newline;
        // An existing break before a hazardous word (e.g. `@param` in a doc
        // comment) is structural: joining it would change meaning too.
        let structural = gap.had_newline && gap.forbidden;
        let kept = structural
            || match opts.mode {
                Mode::Keep => gap.had_newline && class.meaningful(),
                Mode::InsertOnly => gap.had_newline,
                Mode::Reflow => false,
            };
        let clause = opts.clause_breaks && class == Class::Strong;
        breaks[i] = gap.forced || kept || (allowed[i] && (class == Class::Sentence || clause));
    }

    let ctx = Ctx {
        block,
        classes: &classes,
        depths: &depths,
        allowed: &allowed,
        width: opts.width,
        tolerance: (opts.width * opts.lenient_percent as usize).div_ceil(100),
    };
    if opts.width == crate::UNLIMITED {
        // No limit: sentence, forced and kept breaks are all there is.
        return breaks;
    }
    let mut start = 0;
    for end in 0..n {
        if end == n - 1 || breaks[end] {
            ctx.split_segment(start, end, &mut breaks);
            start = end + 1;
        }
    }
    breaks
}

struct Ctx<'a> {
    block: &'a Block,
    classes: &'a [Class],
    depths: &'a [u32],
    allowed: &'a [bool],
    width: usize,
    /// Columns a line may exceed the width by, at a cost (lenient mode).
    tolerance: usize,
}

impl Ctx<'_> {
    fn avail(&self, first_word: usize) -> usize {
        let prefix = if first_word == 0 {
            self.block.first_prefix_width
        } else {
            self.block.cont_prefix_width
        };
        self.width.saturating_sub(prefix).max(MIN_AVAIL)
    }

    /// Lay out words `s..=e`, setting `breaks` for the gaps between them.
    fn split_segment(&self, s: usize, e: usize, breaks: &mut [bool]) {
        let words = &self.block.words;
        // Prefix sums of widths, so a line's width is O(1).
        let mut cum = Vec::with_capacity(e - s + 2);
        cum.push(0usize);
        for w in &words[s..=e] {
            cum.push(cum.last().unwrap() + w.width);
        }
        let line_width = |i: usize, j: usize| cum[j - s] - cum[i - s] + (j - i - 1);

        if line_width(s, e + 1) <= self.avail(s) || s == e {
            return;
        }

        // best[k]: minimal cost of laying out words s..k-1, with a line
        // ending just before word k. from[k]: where that last line starts.
        let len = e - s + 1;
        let mut best: Vec<Option<Cost>> = vec![None; len + 1];
        let mut from = vec![0usize; len + 1];
        best[0] = Some((0, 0));
        for j in (s + 1)..=(e + 1) {
            for i in s..j {
                if i > s && !self.allowed[i - 1] {
                    continue;
                }
                let Some((mut cost, mut tb)) = best[i - s] else {
                    continue;
                };
                cost += self.line_cost(i, j, line_width(i, j));
                if i > s {
                    cost += self.break_cost(i - 1);
                    tb += tiebreak(i - 1);
                }
                if best[j - s].is_none_or(|b| (cost, tb) < b) {
                    best[j - s] = Some((cost, tb));
                    from[j - s] = i;
                }
            }
        }
        let mut k = e + 1;
        while k > s {
            let i = from[k - s];
            if i > s {
                breaks[i - 1] = true;
            }
            k = i;
        }
    }

    fn break_cost(&self, gap: usize) -> i64 {
        let mut cost = (self.classes[gap].penalty() * 1000.0) as i64;
        if self.depths[gap] > 0 && self.classes[gap] != Class::Sentence {
            cost += PAREN_COST;
        }
        cost
    }

    fn line_cost(&self, i: usize, j: usize, width: usize) -> i64 {
        let avail = self.avail(i) as i64;
        let width_i = width as i64;
        let mut cost = 0;
        let over = width_i - avail;
        if over > 0 && over <= self.tolerance as i64 {
            cost += SOFT_OVERFLOW_BASE + SOFT_OVERFLOW_PER_COL * over;
        } else if over > 0 {
            // A single word that is too wide is unavoidable (spec rule 13);
            // charge it anyway, it is the same for every layout.
            cost += OVERFLOW_BASE + OVERFLOW_PER_COL * over;
        } else {
            let slack = avail - width_i;
            cost += BALANCE_WEIGHT * slack * slack / (avail * avail);
        }
        if j - i == 1 {
            cost += SINGLE_WORD_COST;
        }
        if width < MIN_LINE {
            cost += SHORT_LINE_COST;
        }
        cost
    }
}

#[cfg(test)]
mod tests {
    use crate::{Block, Mode, Options, format_plain};

    fn fmt(text: &str, width: usize, mode: Mode) -> String {
        let opts = Options {
            width,
            mode,
            ..Options::default()
        };
        format_plain(text, &opts)
    }

    #[test]
    fn sentences_split() {
        assert_eq!(
            fmt("One sentence. Another one! A third? Yes.", 80, Mode::Keep),
            "One sentence.\nAnother one!\nA third?\nYes."
        );
    }

    #[test]
    fn abbreviations_and_numbers() {
        let s = "See e.g. Fig. 3 for details. Version v1.2.3 costs 3.14 dollars. Dr. Smith agrees.";
        assert_eq!(
            fmt(s, 80, Mode::Keep),
            "See e.g. Fig. 3 for details.\nVersion v1.2.3 costs 3.14 dollars.\nDr. Smith agrees."
        );
    }

    #[test]
    fn clause_split_when_too_long() {
        let s = "The parser reads the whole file into memory before it starts, \
                 and then it walks the tree looking for paragraphs to rewrap.";
        assert_eq!(
            fmt(s, 80, Mode::Keep),
            "The parser reads the whole file into memory before it starts,\n\
             and then it walks the tree looking for paragraphs to rewrap."
        );
    }

    #[test]
    fn prefers_strong_breaks() {
        let s = "This tool has one job: it rewrites prose so that every sentence, \
                 and every long clause, starts on its own line.";
        assert_eq!(
            fmt(s, 80, Mode::Keep),
            "This tool has one job:\n\
             it rewrites prose so that every sentence,\n\
             and every long clause, starts on its own line."
        );
    }

    #[test]
    fn keep_meaningful_breaks() {
        let s = "We parse the file,\nand then we rewrite it.";
        assert_eq!(fmt(s, 80, Mode::Keep), s);
        assert_eq!(
            fmt(s, 80, Mode::Reflow),
            "We parse the file, and then we rewrite it."
        );
    }

    #[test]
    fn join_hard_wraps() {
        let s = "We parse the file, and then we\nrewrite it. Nothing else\nchanges.";
        assert_eq!(
            fmt(s, 80, Mode::Keep),
            "We parse the file, and then we rewrite it.\nNothing else changes."
        );
        assert_eq!(
            fmt(s, 80, Mode::InsertOnly),
            "We parse the file, and then we\nrewrite it.\nNothing else\nchanges."
        );
    }

    #[test]
    fn no_clause_split_inside_enumeration() {
        let s = "Supported formats include Markdown, reStructuredText, AsciiDoc, Org, LaTeX, \
                 and Typst, which are all parsed natively.";
        let out = fmt(s, 80, Mode::Keep);
        assert_eq!(
            out,
            "Supported formats include Markdown, reStructuredText, AsciiDoc,\n\
             Org, LaTeX, and Typst, which are all parsed natively."
        );
    }

    #[test]
    fn long_word_overflows() {
        let url =
            "https://example.com/a/very/long/path/that/does/not/fit/in/the/width/at/all/really";
        let s = format!("See {url} now.");
        // Breaking around the URL would leave one-word lines; keep it whole.
        assert_eq!(fmt(&s, 40, Mode::Keep), s);
        let s = format!("The documentation for this feature lives at {url} and is current.");
        assert_eq!(
            fmt(&s, 40, Mode::Keep),
            format!("The documentation for this feature lives\nat {url}\nand is current.")
        );
    }

    #[test]
    fn idempotent() {
        let inputs = [
            "The parser reads the whole file into memory before it starts, and then it walks the tree looking for paragraphs to rewrap, which is fast because the tree is small; nothing else happens.",
            "Short. Also short, but with a comma. And a third sentence that is a bit longer than the others, because it has to be.",
            "Words words words words words words words words words words words words words words words words words words words words.",
        ];
        for width in [30, 50, 80] {
            for mode in [Mode::Keep, Mode::Reflow] {
                for s in inputs {
                    let once = fmt(s, width, mode);
                    let twice = fmt(&once, width, Mode::Keep);
                    assert_eq!(once, twice, "width {width} mode {mode:?}");
                }
            }
        }
    }

    fn fmt_lenient(text: &str, width: usize, pct: u32) -> String {
        let opts = Options {
            width,
            lenient_percent: pct,
            ..Options::default()
        };
        format_plain(text, &opts)
    }

    #[test]
    fn lenient_keeps_a_clause_whole() {
        // 83 columns, with no clause boundary to break at.
        let s =
            "The formatter keeps the first sentence of each paragraph on one single output line.";
        assert_eq!(s.len(), 83);
        assert_ne!(fmt(s, 80, Mode::Keep), s);
        assert_eq!(fmt_lenient(s, 80, 10), s);
        // Too far over: split as usual.
        assert_ne!(fmt_lenient(s, 70, 10), s);
    }

    #[test]
    fn lenient_still_prefers_clause_boundaries() {
        let s =
            "The formatter keeps every sentence on a single line, and it wraps the rest of them.";
        let strict = fmt(s, 80, Mode::Keep);
        assert_eq!(
            strict,
            "The formatter keeps every sentence on a single line,\nand it wraps the rest of them."
        );
        assert_eq!(fmt_lenient(s, 80, 10), strict);
    }

    #[test]
    fn lenient_uses_room_instead_of_mid_clause_break() {
        // The clause after the comma is 66 columns: at width 60, strict mode
        // has to cut a clause somewhere; lenient mode lets it run over.
        let s =
            "When it splits, the formatter rewrites every paragraph of documentation carefully.";
        let strict = fmt(s, 60, Mode::Keep);
        let lenient = fmt_lenient(s, 60, 10);
        assert_eq!(
            strict,
            "When it splits, the formatter rewrites every paragraph\nof documentation carefully."
        );
        assert_eq!(
            lenient,
            "When it splits,\nthe formatter rewrites every paragraph of documentation carefully."
        );
    }

    #[test]
    fn lenient_idempotent() {
        let s = "The parser reads the whole file into memory before it starts and then it walks the tree looking for paragraphs to rewrap, which is fast because the tree is small.";
        for width in [40, 60, 80] {
            let once = fmt_lenient(s, width, 10);
            assert_eq!(fmt_lenient(&once, width, 10), once, "width {width}");
            for line in once.lines() {
                assert!(line.len() <= width + width / 10 + 1, "{line:?} at {width}");
            }
        }
    }

    #[test]
    fn unlimited_width() {
        let long = "The parser reads the whole file into memory before it starts, and then it walks the tree looking for paragraphs to rewrap, which is fast because the tree is small; nothing else happens. Next.";
        assert_eq!(
            fmt(long, crate::UNLIMITED, Mode::Keep),
            long.replace(" Next.", "\nNext.")
        );
        // Deliberate clause breaks are still kept, and hard wraps joined.
        let s = "We parse the file,\nand then we\nrewrite it.";
        assert_eq!(
            fmt(s, crate::UNLIMITED, Mode::Keep),
            "We parse the file,\nand then we rewrite it."
        );
        assert_eq!(
            fmt(s, crate::UNLIMITED, Mode::Reflow),
            "We parse the file, and then we rewrite it."
        );
        // --clause-breaks still applies.
        let opts = Options {
            width: crate::UNLIMITED,
            clause_breaks: true,
            ..Options::default()
        };
        assert_eq!(format_plain("One job: this.", &opts), "One job:\nthis.");
        // Lenient mode is meaningless but harmless.
        let opts = Options {
            width: crate::UNLIMITED,
            lenient_percent: 10,
            ..Options::default()
        };
        assert_eq!(format_plain(long, &opts), long.replace(" Next.", "\nNext."));
    }

    #[test]
    fn single_word_block() {
        let b = Block::from_text("hello");
        assert!(crate::layout(&b, &Options::default()).is_empty());
    }
}
