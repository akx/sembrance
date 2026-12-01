//! Clause boundary classification.
//!
//! Every gap between two words gets a [`Class`]: how good a place it is for a
//! line break when a sentence has to be split.
//! This is a rule-based approximation of clause structure using punctuation
//! and function words; it never needs a parser or a model.

use crate::Word;

/// Kinds of break opportunity, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    /// End of a sentence. Always a break.
    Sentence,
    /// After `;`, `:` or a spaced dash: an independent clause ends.
    Strong,
    /// After a comma, before a coordinating conjunction (", and").
    CoordComma,
    /// After a comma, before a subordinator or relative pronoun (", which").
    SubordComma,
    /// Before a subordinating conjunction without a comma ("because").
    Subord,
    /// After any other comma.
    Comma,
    /// Before an opening or after a closing parenthesis.
    Paren,
    /// After a comma between short items of an enumeration ("A, B, C").
    List,
    /// Before a coordinating conjunction without a comma.
    Conj,
    /// Before a prepositional phrase, an infinitive or a bare "that".
    Phrase,
    /// Before an article: a noun phrase starts.
    Det,
    /// Between two ordinary words.
    Word,
    /// Somewhere a break looks wrong, such as before a dash or a closing
    /// parenthesis.
    Avoid,
}

impl Class {
    /// Cost of breaking here, compared with other breaks in the same sentence.
    pub fn penalty(self) -> f64 {
        match self {
            Class::Sentence => 0.0,
            // A bonus: once a sentence has to be split, every independent
            // clause boundary should be used (SemBr rule 5).
            Class::Strong => -20.0,
            Class::CoordComma => 18.0,
            Class::SubordComma => 20.0,
            Class::Subord => 32.0,
            Class::Comma => 40.0,
            Class::Paren => 48.0,
            Class::List => 120.0,
            Class::Conj => 90.0,
            Class::Phrase => 115.0,
            Class::Det => 170.0,
            Class::Word => 250.0,
            Class::Avoid => 400.0,
        }
    }

    /// Whether an existing line break of this class looks deliberate,
    /// so that `Mode::Keep` preserves it.
    pub fn meaningful(self) -> bool {
        self <= Class::List
    }
}

pub const COORDINATORS: &[&str] = &["and", "but", "or", "nor", "so", "yet", "for"];

pub const SUBORDINATORS: &[&str] = &[
    "because", "although", "though", "while", "whereas", "unless", "since", "if", "when",
    "whenever", "where", "wherever", "which", "who", "whom", "whose", "until", "after", "before",
    "once", "so that", "provided", "whether",
];

/// Prepositions that can introduce a relative clause ("in which", "of whom").
pub const PREPOSITIONS: &[&str] = &[
    "in", "on", "at", "by", "for", "with", "from", "to", "of", "under", "over", "through",
    "during", "about", "after", "before", "into", "upon", "within", "without", "between", "among",
    "against", "towards", "toward", "via",
];

/// Adverbs that attach to the clause they introduce ("only when", "even if").
const FOCUS: &[&str] = &[
    "only",
    "even",
    "just",
    "especially",
    "particularly",
    "mainly",
    "mostly",
    "except",
    "simply",
    "exactly",
    "precisely",
];

/// Words a line should not end with: articles, prepositions, and
/// abbreviations that introduce what follows.
const STICKY: &[&str] = &[
    "a", "an", "the", "e.g.", "i.e.", "cf.", "vs.", "viz.", "mr.", "mrs.", "ms.", "dr.", "prof.",
    "st.", "fig.", "eq.", "no.", "sec.", "ch.", "vol.", "pp.", "approx.",
];

const OPENERS: &[char] = &['"', '\'', '“', '‘', '(', '[', '*', '_', '«'];
const CLOSERS: &[char] = &['"', '\'', '”', '’', ')', ']', '*', '_', '»', '~'];

fn is_dash(word: &str) -> bool {
    matches!(word, "—" | "–" | "--" | "---")
}

/// The word with surrounding quotes, brackets and emphasis markers removed, lowercased.
fn bare_lower(word: &str) -> String {
    word.trim_start_matches(OPENERS)
        .trim_end_matches(CLOSERS)
        .trim_end_matches([',', '.', ';', ':', '!', '?'])
        .to_lowercase()
}

/// The last character of the word that is not a closing quote, bracket or
/// emphasis marker.
fn last_punct(word: &str) -> Option<char> {
    word.trim_end_matches(CLOSERS).chars().last()
}

/// Classify the gap between `a` and `b`; `c` is the word after `b`, if any.
pub fn classify(a: &str, b: &str, c: Option<&str>) -> Class {
    if is_dash(b) {
        return Class::Avoid;
    }
    if is_dash(a) {
        return Class::Strong;
    }
    // A word that is only a closing bracket belongs to the line above.
    if b.chars()
        .all(|c| CLOSERS.contains(&c) || ",.;:!?".contains(c))
    {
        return Class::Avoid;
    }
    let b_lower = bare_lower(b);
    let b_starts_paren = b.starts_with('(');
    let a_word = a.trim_start_matches(OPENERS).to_lowercase();
    if STICKY.contains(&a_word.as_str()) || PREPOSITIONS.contains(&a_word.as_str()) {
        return Class::Avoid;
    }
    // "in which", "of whom": the clause starts at the preposition;
    // "only when", "even if": at the adverb.
    let relative = |w: &str| matches!(w, "which" | "whom" | "whose");
    let c_lower = c.map(bare_lower);
    let c_subord = c.is_some_and(|c| is_subordinator(&bare_lower(c), "", c));
    let b_lower =
        if PREPOSITIONS.contains(&b_lower.as_str()) && c_lower.as_deref().is_some_and(relative) {
            "which".to_string()
        } else if FOCUS.contains(&b_lower.as_str()) && c_subord {
            c_lower.unwrap()
        } else {
            b_lower
        };
    let b_subord = is_subordinator(&b_lower, &a_word, b);
    match last_punct(a) {
        Some(';') => return Class::Strong,
        // Not after a URL scheme or a lone label like "e.g.:".
        Some(':') if !a.ends_with("://") => return Class::Strong,
        Some(',') => {
            if COORDINATORS.contains(&b_lower.as_str()) {
                return Class::CoordComma;
            }
            if b_subord || b_lower == "that" {
                return Class::SubordComma;
            }
            return Class::Comma;
        }
        _ => {}
    }
    if b_subord && !b_starts_paren {
        // "and if", "only when": the clause starts before the first word.
        if FOCUS.contains(&a_word.as_str())
            || COORDINATORS.contains(&a_word.as_str()) && a_word != "for"
        {
            return Class::Word;
        }
        return Class::Subord;
    }
    // "or if": as good as a break before the subordinator.
    if COORDINATORS.contains(&b_lower.as_str()) && b_lower != "for" && c_subord {
        return Class::Subord;
    }
    if b_starts_paren || a.ends_with(')') {
        return Class::Paren;
    }
    if COORDINATORS.contains(&b_lower.as_str()) && b_lower != "for" {
        return Class::Conj;
    }
    // "of" binds to the noun before it ("the nature of", "instead of").
    if b_lower != "of"
        && (PREPOSITIONS.contains(&b_lower.as_str())
            || matches!(
                b_lower.as_str(),
                "that" | "than" | "as" | "like" | "out" | "per"
            ))
    {
        return Class::Phrase;
    }
    if matches!(b_lower.as_str(), "a" | "an" | "the" | "of") {
        return Class::Det;
    }
    Class::Word
}

/// Whether `word` (lowercased and bare: `lower`) introduces a subordinate
/// clause, given the word before it.
fn is_subordinator(lower: &str, prev_lower: &str, word: &str) -> bool {
    if !SUBORDINATORS.contains(&lower) {
        return false;
    }
    // "more than once", "at least once", "do it once.": an adverb.
    if lower == "once" {
        let adverb = matches!(
            prev_lower,
            "than" | "at" | "least" | "more" | "only" | "just" | "all" | "exactly"
        ) || word.ends_with(|c: char| ",.;:)".contains(c));
        return !adverb;
    }
    true
}

/// Classify every gap of a sentence-segmented paragraph.
/// `sentence_ends[i]` marks gaps that end a sentence.
pub fn classify_all(words: &[Word], sentence_ends: &[bool]) -> Vec<Class> {
    let mut classes: Vec<Class> = (0..words.len().saturating_sub(1))
        .map(|i| {
            if sentence_ends[i] {
                Class::Sentence
            } else {
                classify(
                    words[i].sentence_text(),
                    words[i + 1].sentence_text(),
                    words.get(i + 2).map(Word::sentence_text),
                )
            }
        })
        .collect();
    demote_enumerations(&mut classes);
    classes
}

/// Commas that separate short items ("red, green, and blue") are list
/// separators, not clause boundaries.
fn demote_enumerations(classes: &mut [Class]) {
    let is_comma = |c: Class| matches!(c, Class::Comma | Class::CoordComma | Class::SubordComma);
    let mut prev_comma: Option<usize> = None;
    let mut demote = vec![false; classes.len()];
    for i in 0..classes.len() {
        if classes[i] == Class::Sentence {
            prev_comma = None;
            continue;
        }
        if is_comma(classes[i]) {
            // A list closed by ", and" does not continue past it.
            if let Some(p) = prev_comma
                && i - p <= 3
                && classes[p] != Class::CoordComma
            {
                demote[p] = true;
                demote[i] = true;
            }
            prev_comma = Some(i);
        }
    }
    for (c, d) in classes.iter_mut().zip(demote) {
        // ", which" after a list is still a good break.
        if d && *c != Class::SubordComma {
            *c = Class::List;
        }
    }
}

/// Parenthesis nesting depth after each word, used to discourage breaking
/// inside a parenthetical.
pub fn paren_depths(words: &[Word]) -> Vec<u32> {
    let mut depth: i32 = 0;
    words
        .iter()
        .map(|w| {
            for c in w.sentence_text().chars() {
                match c {
                    '(' => depth += 1,
                    ')' => depth = (depth - 1).max(0),
                    _ => {}
                }
            }
            depth as u32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes() {
        assert_eq!(classify("file,", "and", None), Class::CoordComma);
        assert_eq!(classify("file,", "which", None), Class::SubordComma);
        assert_eq!(classify("this;", "that", None), Class::Strong);
        assert_eq!(classify("note:", "it", None), Class::Strong);
        assert_eq!(classify("see", "https://x", None), Class::Word);
        assert_eq!(classify("fails", "because", None), Class::Subord);
        assert_eq!(classify("this", "—", None), Class::Avoid);
        assert_eq!(classify("—", "then", None), Class::Strong);
        assert_eq!(classify("word", "(aside", None), Class::Paren);
        assert_eq!(classify("aside)", "and", None), Class::Paren);
        assert_eq!(classify("cats", "and", None), Class::Conj);
        assert_eq!(classify("information", "about", None), Class::Phrase);
        assert_eq!(classify("provides", "a", None), Class::Det);
        assert_eq!(classify("“quoted,”", "but", None), Class::CoordComma);
        assert_eq!(classify("text,", "in", Some("which")), Class::SubordComma);
        assert_eq!(classify("in", "which", Some("you")), Class::Avoid);
        assert_eq!(classify("e.g.", "when", None), Class::Avoid);
        assert_eq!(classify("the", "file", None), Class::Avoid);
        assert_eq!(classify("than", "once", Some("if")), Class::Word);
        assert_eq!(classify("returns", "once", Some("it")), Class::Subord);
        assert_eq!(classify("lookups", "and", Some("only")), Class::Conj);
        assert_eq!(classify("and", "only", Some("when")), Class::Word);
        assert_eq!(classify("only", "when", None), Class::Word);
        assert_eq!(classify("available", "or", Some("if")), Class::Subord);
        assert_eq!(classify("or", "if", None), Class::Word);
        assert_eq!(classify("works,", "even", Some("if")), Class::SubordComma);
    }

    #[test]
    fn enumerations() {
        let words: Vec<Word> = "We like red, green, and blue, but not grey."
            .split(' ')
            .map(Word::new)
            .collect();
        let ends = vec![false; words.len() - 1];
        let classes = classify_all(&words, &ends);
        assert_eq!(classes[2], Class::List); // red,
        assert_eq!(classes[3], Class::List); // green, and
        assert_eq!(classes[5], Class::CoordComma); // blue, but
    }
}
