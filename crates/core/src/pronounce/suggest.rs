//! Suggest pronunciations for the Chinese (pinyin) names in a book.
//!
//! Deterministic and versioned ([`SUGGESTER_VERSION`]). Rules:
//!
//! * A **candidate word** is capitalised (`Chen`, or camel case like `FengFu`) and made
//!   entirely of pinyin syllables.
//! * A word is **English** when at least [`ENGLISH_LOWERCASE_SHARE`] of its uses in the book
//!   are lowercase (`long`, `ran`, `palace`), unless it starts with a sound English words
//!   don't start with (`qi`). The book is its own dictionary, so nothing is bundled.
//! * A **name** is a run of 1–[`MAX_NAME_WORDS`] candidate words separated by single spaces,
//!   with at least one non-English word and at least one distinctively Mandarin syllable.
//!   Once a book has [`RELAX_AFTER`] such names, the distinctive-syllable test is dropped, so
//!   plainer names like `Li` and `Ling` are accepted too.
//! * Lowercase pinyin terms with a foreign initial (`qi`) get their own entry.
//! * Runs of laughter (`Haha`, `Hehe`) are ignored. Fewer than [`MIN_OCCURRENCES`] uses are
//!   ignored.
//!
//! Spoken forms respell each pinyin word ([`super::pinyin::respell_word`]); multi-syllable
//! English words inside a name (`Yao Palace`) are kept as written.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::pinyin::{has_foreign_initial, is_distinctive_syllable, respell_word, segment};

/// Version of the suggestion rules. Bump it whenever their output changes.
pub const SUGGESTER_VERSION: u32 = 1;
/// Share of lowercase uses at or above which a word is treated as English.
pub const ENGLISH_LOWERCASE_SHARE: f64 = 0.05;
/// Longest name, in words.
pub const MAX_NAME_WORDS: usize = 3;
/// Fewest uses for a suggestion.
pub const MIN_OCCURRENCES: u32 = 2;
/// Distinctive names a book needs before plainer names are accepted.
pub const RELAX_AFTER: usize = 10;

const LAUGHTER: &[&str] = &[
    "ha", "he", "hei", "hai", "xi", "jie", "hu", "heng", "ya", "wa", "o", "e", "ai",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub written: String,
    pub spoken: String,
    /// Uses of this exact name in the book.
    pub occurrences: u32,
}

/// One word of the text, with what follows it up to the next word.
struct Word<'a> {
    text: &'a str,
    /// True when exactly one space separates it from the next word.
    joined_to_next: bool,
}

fn words(text: &str) -> Vec<Word<'_>> {
    let mut out: Vec<Word<'_>> = Vec::new();
    let mut start: Option<usize> = None;
    let mut gap_start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        if c.is_alphabetic() {
            if start.is_none() {
                if let (Some(last), Some(g)) = (out.last_mut(), gap_start) {
                    last.joined_to_next = &text[g..i] == " ";
                }
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            out.push(Word {
                text: &text[s..i],
                joined_to_next: false,
            });
            gap_start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push(Word {
            text: &text[s..],
            joined_to_next: false,
        });
    }
    out
}

/// Capitalised (`Chen`, or camel case like `FengFu`, but not `QI`) and entirely pinyin.
fn is_capitalised_candidate(w: &str) -> bool {
    let mut chars = w.chars();
    let first_upper = chars.next().is_some_and(|c| c.is_ascii_uppercase());
    let mut prev_upper = true;
    let mut ok = first_upper;
    for c in chars {
        if c.is_ascii_uppercase() && prev_upper {
            ok = false;
            break;
        }
        prev_upper = c.is_ascii_uppercase();
    }
    ok && !prev_upper && segment(w).is_some()
}

#[derive(Default)]
struct WordStats {
    lower: u32,
    total: u32,
}

#[derive(Default)]
struct RunStats {
    occurrences: u32,
    distinctive: bool,
}

/// Suggest pronunciations from a book's paragraphs (and titles), most used first.
pub fn suggest_pronunciations<S: AsRef<str>>(texts: &[S]) -> Vec<Suggestion> {
    let tokenised: Vec<Vec<Word<'_>>> = texts.iter().map(|t| words(t.as_ref())).collect();

    // Pass 1: how each word is cased across the book.
    let mut stats: HashMap<String, WordStats> = HashMap::new();
    for ws in &tokenised {
        for w in ws {
            let s = stats.entry(w.text.to_ascii_lowercase()).or_default();
            s.total += 1;
            if w.text.bytes().all(|b| b.is_ascii_lowercase()) {
                s.lower += 1;
            }
        }
    }
    let is_english = |w: &str| {
        if has_foreign_initial(w) {
            return false;
        }
        stats.get(&w.to_ascii_lowercase()).is_some_and(|s| {
            s.total > 0 && f64::from(s.lower) / f64::from(s.total) >= ENGLISH_LOWERCASE_SHARE
        })
    };
    let distinctive =
        |w: &str| segment(w).is_some_and(|ss| ss.iter().any(|s| is_distinctive_syllable(s)));

    // Pass 2: runs of capitalised pinyin words, and lowercase pinyin terms.
    let mut runs: BTreeMap<String, RunStats> = BTreeMap::new();
    for ws in &tokenised {
        let mut run: Vec<&str> = Vec::new();
        for (i, w) in ws.iter().enumerate() {
            if is_capitalised_candidate(w.text) {
                run.push(w.text);
            } else if w.text.bytes().all(|b| b.is_ascii_lowercase())
                && has_foreign_initial(w.text)
                && segment(w.text).is_some()
            {
                let r = runs.entry(w.text.to_string()).or_default();
                r.occurrences += 1;
                r.distinctive = true;
            }
            let run_ends =
                !is_capitalised_candidate(w.text) || !w.joined_to_next || i + 1 == ws.len();
            if run_ends && !run.is_empty() {
                if run.len() <= MAX_NAME_WORDS && run.iter().any(|w| !is_english(w)) {
                    let r = runs.entry(run.join(" ")).or_default();
                    r.occurrences += 1;
                    r.distinctive = run.iter().any(|w| distinctive(w));
                }
                run.clear();
            }
        }
    }

    let laughter = |name: &str| {
        name.split(' ')
            .all(|w| segment(w).is_some_and(|ss| ss.iter().all(|s| LAUGHTER.contains(&s.as_str()))))
    };
    let kept: Vec<(&String, &RunStats)> = runs
        .iter()
        .filter(|(name, r)| r.occurrences >= MIN_OCCURRENCES && !laughter(name))
        .collect();
    let relaxed = kept.iter().filter(|(_, r)| r.distinctive).count() >= RELAX_AFTER;

    let mut out: Vec<Suggestion> = kept
        .into_iter()
        .filter(|(_, r)| r.distinctive || relaxed)
        .filter_map(|(name, r)| {
            let spoken: Option<Vec<String>> = name
                .split(' ')
                .map(|w| {
                    let syllables = segment(w)?.len();
                    if syllables > 1 && is_english(w) {
                        Some(w.to_string())
                    } else {
                        respell_word(w)
                    }
                })
                .collect();
            Some(Suggestion {
                written: name.clone(),
                spoken: spoken?.join(" "),
                occurrences: r.occurrences,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.occurrences
            .cmp(&a.occurrences)
            .then_with(|| a.written.cmp(&b.written))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(s: &'a [Suggestion], written: &str) -> Option<&'a Suggestion> {
        s.iter().find(|x| x.written == written)
    }

    #[test]
    fn finds_names_and_keeps_english() {
        let texts = [
            "Long Chen looked at Li Hao for a long time.",
            "“Long Chen, you fool!” said Zhou Yaoyang.",
            "Li Hao ran. Zhou Yaoyang laughed at Long Chen.",
            "The spiritual qi of the Yao Palace was thick. Haha, said Li Hao. Haha.",
            "Long ago, his Qi Condensation grew in the Yao Palace. A palace of qi. Long Chen nodded.",
        ];
        let s = suggest_pronunciations(&texts);
        assert_eq!(find(&s, "Long Chen").unwrap().spoken, "Loong Chun");
        assert_eq!(find(&s, "Long Chen").unwrap().occurrences, 4);
        assert_eq!(find(&s, "Li Hao").unwrap().spoken, "Lee Hau");
        assert_eq!(find(&s, "Zhou Yaoyang").unwrap().spoken, "Joh Yau-yahng");
        assert_eq!(find(&s, "qi").unwrap().spoken, "chee");
        assert_eq!(
            find(&s, "Yao Palace").unwrap().spoken,
            "Yau Palace",
            "English word kept"
        );
        assert!(find(&s, "Haha").is_none(), "laughter");
        assert!(
            find(&s, "Long").is_none(),
            "an English word alone is not a name"
        );
        assert_eq!(s[0].written, "Long Chen", "most used first");
    }

    #[test]
    fn western_names_are_not_suggested() {
        let texts = [
            "Ben met Dan and Tina.",
            "Ben and Dan left; Tina stayed.",
            "Ben, Dan, Tina.",
        ];
        assert!(suggest_pronunciations(&texts).is_empty());
    }

    #[test]
    fn runs_break_at_punctuation_and_line_breaks() {
        let texts = [
            "Long Chen. Zhou Yaoyang",
            "Long Chen. Zhou Yaoyang",
            "Long Chen,\nZhou",
        ];
        let s = suggest_pronunciations(&texts);
        assert!(find(&s, "Long Chen Zhou Yaoyang").is_none());
        assert!(find(&s, "Zhou Yaoyang").is_some());
        assert!(find(&s, "Long Chen").is_some());
    }

    #[test]
    fn camel_case_words_and_all_caps() {
        let texts = ["The FengFu Star.", "The FengFu Star.", "QI QI QI"];
        let s = suggest_pronunciations(&texts);
        assert_eq!(find(&s, "FengFu").unwrap().spoken, "Fung-foo");
        assert!(find(&s, "QI").is_none());
    }

    #[test]
    fn plain_names_need_a_chinese_book() {
        let base = ["Li went home.", "Li slept."];
        assert!(find(&suggest_pronunciations(&base), "Li").is_none());

        let names = [
            "Zhou", "Xiao", "Qing", "Guo", "Huang", "Cang", "Zhao", "Xuan", "Yuan", "Jiang",
        ];
        let mut texts: Vec<String> = base.iter().map(|s| (*s).to_string()).collect();
        for n in names {
            texts.push(format!("{n} came."));
            texts.push(format!("{n} left."));
        }
        let s = suggest_pronunciations(&texts);
        assert_eq!(find(&s, "Li").unwrap().spoken, "Lee");
    }

    #[test]
    fn is_deterministic() {
        let texts = [
            "Gu Yang and Tu Fang met Chu Yao.",
            "Tu Fang, Gu Yang, Chu Yao.",
        ];
        let a = suggest_pronunciations(&texts);
        let b = suggest_pronunciations(&texts);
        assert_eq!(a, b);
    }

    #[test]
    fn empty_input() {
        assert!(suggest_pronunciations::<&str>(&[]).is_empty());
        assert!(suggest_pronunciations(&[""]).is_empty());
    }
}
