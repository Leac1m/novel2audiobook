//! The title pattern table (ADR-019). English first; patterns are data so other languages can
//! be added without touching the detector.

use std::sync::LazyLock;

use n2a_core::{ChapterNumber, SectionKind};
use regex::Regex;

/// What a title says about its section.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Matched {
    pub kind: Option<SectionKind>,
    pub number: Option<ChapterNumber>,
    /// Name of the rule that matched, shown as evidence.
    pub pattern: Option<&'static str>,
}

/// (name, regex over the lower-cased title with apostrophes normalised, kind)
const KIND_TABLE: &[(&str, &str, SectionKind)] = &[
    ("toc", r"^(table of )?contents?\b", SectionKind::Toc),
    (
        "copyright",
        r"^(copyright|legal notice|colophon|imprint|all rights reserved)\b",
        SectionKind::Copyright,
    ),
    (
        "dedication",
        r"^(dedication|dedicated to)\b",
        SectionKind::Dedication,
    ),
    (
        "prologue",
        r"^(prologue|prolog|prelude)\b",
        SectionKind::Prologue,
    ),
    (
        "interlude",
        r"^(interlude|intermission)\b",
        SectionKind::Interlude,
    ),
    (
        "epilogue",
        r"^(epilogue|epilog|postlude)\b",
        SectionKind::Epilogue,
    ),
    (
        "afterword",
        r"^(afterword|afterward)\b",
        SectionKind::Afterword,
    ),
    (
        "author-note",
        r"^(authors?'?s?'? notes?|translators?'?s?'? notes?|a/n|notes? from the (author|translator))\b",
        SectionKind::AuthorNote,
    ),
    (
        "bonus",
        r"^(bonus|side[- ]?story|extras?|omake|gaiden|short story)\b",
        SectionKind::Bonus,
    ),
    (
        "bonus-special",
        r"^special( (chapter|story|episode|edition))?\s*$",
        SectionKind::Bonus,
    ),
    (
        "front-matter",
        r"^(title page|half[- ]?title|cover|front ?matter|frontispiece|epigraph|praise for|preface|foreword|introduction|maps?|illustrations?|list of characters|character list|dramatis personae)\s*$",
        SectionKind::FrontMatter,
    ),
    (
        "back-matter",
        r"^(about the (author|translator|publisher)|acknowledg(e)?ments?|glossary|appendix|appendices|also by|other books|newsletter|bibliography|sneak peek|coming soon|thank you for reading|further reading)\b",
        SectionKind::BackMatter,
    ),
    (
        "back-matter-exact",
        r"^(index|notes|endnotes|credits|preview|permissions)\s*$",
        SectionKind::BackMatter,
    ),
];

static KINDS: LazyLock<Vec<(&'static str, Regex, SectionKind)>> = LazyLock::new(|| {
    KIND_TABLE
        .iter()
        .filter_map(|(n, p, k)| Regex::new(p).ok().map(|r| (*n, r, *k)))
        .collect()
});

static CHAPTER_WORD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(chapter|chap|ch)\b\.?\s*(.*)$").ok());
static BARE_DIGITS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(\d+(?:\.\d+)?)\s*(?:[.:)\-–—]|\s|$)").ok());
static CJK: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^第\s*([0-9０-９零〇一二三四五六七八九十百千两兩]+)\s*[章话話回节節卷]").ok()
});

/// How many table rules compiled (a test asserts this equals the table length).
pub fn compiled_rule_count() -> usize {
    KINDS.len()
}

fn normalise(s: &str) -> String {
    s.trim().replace(['’', '‘', '`'], "'").to_lowercase()
}

/// Match a title (a heading or a contents label).
pub fn match_title(title: &str) -> Matched {
    let t = title.trim();
    let norm = normalise(t);
    for (name, re, kind) in KINDS.iter() {
        if re.is_match(&norm) {
            return Matched {
                kind: Some(*kind),
                number: None,
                pattern: Some(name),
            };
        }
    }
    if let Some(re) = CJK.as_ref()
        && let Some(c) = re.captures(t)
        && let Some(tok) = c.get(1)
        && let Some(value) = cjk_value(tok.as_str())
    {
        return Matched {
            kind: Some(SectionKind::Chapter),
            number: Some(ChapterNumber {
                label: tok.as_str().to_string(),
                value: Some(value),
            }),
            pattern: Some("cjk-chapter"),
        };
    }
    if let Some(re) = CHAPTER_WORD.as_ref()
        && let Some(c) = re.captures(&norm_keep_case(t))
        && let Some(rest) = c.get(2)
        && let Some(n) = number_from_head(rest.as_str(), true)
    {
        return Matched {
            kind: Some(SectionKind::Chapter),
            number: Some(n),
            pattern: Some("chapter-word"),
        };
    }
    if let Some(re) = BARE_DIGITS.as_ref()
        && let Some(c) = re.captures(t)
        && let Some(tok) = c.get(1)
        && let Some(n) = ChapterNumber::parse(tok.as_str())
    {
        return Matched {
            kind: None,
            number: Some(n),
            pattern: Some("bare-number"),
        };
    }
    // A bare Roman numeral only when it is the whole title ("IV", "XII.").
    if let Some(n) =
        ChapterNumber::parse(t).filter(|n| n.label.chars().all(|c| c.is_ascii_alphabetic()))
    {
        let upper = n.label.chars().all(|c| c.is_ascii_uppercase());
        if upper && n.value.is_some() && !n.label.is_empty() && is_roman(&n.label) {
            return Matched {
                kind: None,
                number: Some(n),
                pattern: Some("bare-roman"),
            };
        }
    }
    Matched::default()
}

fn is_roman(s: &str) -> bool {
    s.chars().all(|c| "IVXLCDM".contains(c))
}

/// Case-insensitive keyword matching needs the original text for the number's label, so the
/// regex runs on a lower-cased copy only for the keyword; here we lower-case just the keyword.
fn norm_keep_case(t: &str) -> String {
    let lower = t.to_lowercase();
    // Keep the original characters after the keyword; the keyword is ASCII so offsets match.
    let kw_len = ["chapter", "chap", "ch"]
        .iter()
        .find(|k| lower.starts_with(**k))
        .map(|k| k.len())
        .unwrap_or(0);
    if kw_len == 0 {
        return t.to_string();
    }
    format!("{}{}", &lower[..kw_len], &t[kw_len..])
}

/// Find a number at the start of `rest` (the text after "Chapter"): cut at the first strong
/// separator, then try the longest word prefix that parses.
fn number_from_head(rest: &str, allow_prefix: bool) -> Option<ChapterNumber> {
    let chars: Vec<(usize, char)> = rest.char_indices().collect();
    let mut end = rest.len();
    for (k, &(i, c)) in chars.iter().enumerate() {
        let next = chars.get(k + 1).map(|x| x.1);
        let cut = matches!(c, ':' | '—' | '–' | ')' | '|')
            || (c == '.' && !next.is_some_and(|n| n.is_ascii_digit()))
            || (c == '-'
                && next.is_some_and(char::is_whitespace)
                && k > 0
                && chars[k - 1].1.is_whitespace());
        if cut {
            end = i;
            break;
        }
    }
    let head = rest[..end].trim();
    let words: Vec<&str> = head.split_whitespace().collect();
    let max = if allow_prefix {
        words.len().min(6)
    } else {
        words.len().min(1)
    };
    (1..=max)
        .rev()
        .find_map(|n| ChapterNumber::parse(&words[..n].join(" ")))
}

fn cjk_value(s: &str) -> Option<f64> {
    let fixed: String = s
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
            _ => c,
        })
        .collect();
    if fixed.chars().all(|c| c.is_ascii_digit()) {
        return fixed.parse().ok();
    }
    let (mut total, mut cur) = (0u32, 0u32);
    for c in fixed.chars() {
        let digit = match c {
            '零' | '〇' => Some(0),
            '一' => Some(1),
            '二' | '两' | '兩' => Some(2),
            '三' => Some(3),
            '四' => Some(4),
            '五' => Some(5),
            '六' => Some(6),
            '七' => Some(7),
            '八' => Some(8),
            '九' => Some(9),
            _ => None,
        };
        if let Some(d) = digit {
            cur = d;
            continue;
        }
        let unit = match c {
            '十' => 10,
            '百' => 100,
            '千' => 1000,
            _ => return None,
        };
        total += if cur == 0 { 1 } else { cur } * unit;
        cur = 0;
    }
    Some((total + cur) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(t: &str) -> Option<f64> {
        match_title(t).number.and_then(|n| n.value)
    }
    fn kind(t: &str) -> Option<SectionKind> {
        match_title(t).kind
    }

    #[test]
    fn every_table_rule_compiles() {
        assert_eq!(compiled_rule_count(), KIND_TABLE.len());
        assert!(CHAPTER_WORD.is_some() && BARE_DIGITS.is_some() && CJK.is_some());
    }

    #[test]
    fn chapter_numbers_in_many_spellings() {
        for (t, v) in [
            ("Chapter 12", 12.0),
            ("Chapter 12: The Title", 12.0),
            ("CHAPTER 7", 7.0),
            ("Ch. 5", 5.0),
            ("Ch 5 - Something", 5.0),
            ("Chapter 10.5", 10.5),
            ("Chapter XII", 12.0),
            ("Chapter Twelve", 12.0),
            ("Chapter Twenty-One: x", 21.0),
            ("Chapter One The Start", 1.0),
            ("Chapter One hundred and five", 105.0),
            ("12. The Title", 12.0),
            ("12 The Title", 12.0),
            ("IV", 4.0),
            ("XII.", 12.0),
            ("第一章 开始", 1.0),
            ("第十章 终点", 10.0),
            ("第二十五章", 25.0),
            ("第12章", 12.0),
        ] {
            assert_eq!(num(t), Some(v), "{t}");
        }
    }

    #[test]
    fn non_numbers_do_not_match() {
        for t in [
            "The Beginning",
            "Chapter",
            "Chapter: Hello",
            "Chapters of my life",
            "Hello 12",
            "Mix",
            "i think so",
            "Chapter Mix",
        ] {
            assert_eq!(num(t), None, "{t}");
        }
    }

    #[test]
    fn numbered_chapters_are_chapters() {
        assert_eq!(kind("Chapter 3"), Some(SectionKind::Chapter));
        assert_eq!(kind("第三章"), Some(SectionKind::Chapter));
        assert_eq!(
            kind("12. Title"),
            None,
            "bare numbers carry a number, not a kind"
        );
        assert_eq!(match_title("Chapter 3").pattern, Some("chapter-word"));
    }

    #[test]
    fn kinds_from_titles() {
        for (t, k) in [
            ("Prologue", SectionKind::Prologue),
            ("Prologue: The Night Before", SectionKind::Prologue),
            ("Interlude", SectionKind::Interlude),
            ("Interlude: Elsewhere", SectionKind::Interlude),
            ("Epilogue", SectionKind::Epilogue),
            ("Afterword", SectionKind::Afterword),
            ("Author's Note", SectionKind::AuthorNote),
            ("Author’s Note", SectionKind::AuthorNote),
            ("Authors Notes", SectionKind::AuthorNote),
            ("A/N", SectionKind::AuthorNote),
            ("Bonus Chapter: The Lost Scene", SectionKind::Bonus),
            ("Side Story: Tea", SectionKind::Bonus),
            ("Extra 3", SectionKind::Bonus),
            ("Special", SectionKind::Bonus),
            ("Contents", SectionKind::Toc),
            ("Table of Contents", SectionKind::Toc),
            ("Copyright", SectionKind::Copyright),
            ("Dedication", SectionKind::Dedication),
            ("Cover", SectionKind::FrontMatter),
            ("Title Page", SectionKind::FrontMatter),
            ("Foreword", SectionKind::FrontMatter),
            ("About the Author", SectionKind::BackMatter),
            ("Acknowledgements", SectionKind::BackMatter),
            ("Acknowledgments", SectionKind::BackMatter),
            ("Glossary", SectionKind::BackMatter),
        ] {
            assert_eq!(kind(t), Some(k), "{t}");
        }
    }

    #[test]
    fn plain_story_titles_are_not_mistaken_for_matter() {
        for t in [
            "Introduction to Magic",
            "Special Thanks",
            "The Cover Story",
            "Notes on a Scandal",
            "Extraordinary",
        ] {
            assert!(
                !matches!(kind(t), Some(k) if k != SectionKind::Chapter),
                "{t}: {:?}",
                kind(t)
            );
        }
    }

    #[test]
    fn cjk_numerals() {
        for (s, v) in [
            ("一", 1.0),
            ("十", 10.0),
            ("十一", 11.0),
            ("二十", 20.0),
            ("二十五", 25.0),
            ("一百", 100.0),
            ("一百零五", 105.0),
            ("两", 2.0),
            ("１２", 12.0),
        ] {
            assert_eq!(cjk_value(s), Some(v), "{s}");
        }
        assert_eq!(cjk_value("abc"), None);
    }
}
