//! Chapter numbers: digits, decimals, Roman numerals and English number words.

use serde::{Deserialize, Serialize};

/// A chapter number as the book shows it (`label`) plus its numeric value when known.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterNumber {
    pub label: String,
    pub value: Option<f64>,
}

impl ChapterNumber {
    /// A number from a plain value; the label is the shortest decimal form.
    pub fn from_value(value: f64) -> Self {
        let label = if value.fract() == 0.0 && value.abs() < 1e15 {
            format!("{}", value as i64)
        } else {
            format!("{value}")
        };
        Self {
            label,
            value: Some(value),
        }
    }

    /// Parse a label such as `12`, `12.5`, `IV`, `Twenty-One` or `One hundred and five`.
    /// Surrounding whitespace and trailing `.`, `:` or `)` are ignored. Returns `None` when
    /// the text is not recognisably a number (use [`ChapterNumber::label_only`] to keep it).
    pub fn parse(text: &str) -> Option<Self> {
        let label = text.trim().trim_end_matches(['.', ':', ')', ',']).trim();
        if label.is_empty() {
            return None;
        }
        let value = parse_decimal(label)
            .or_else(|| parse_roman(label))
            .or_else(|| parse_words(label))?;
        Some(Self {
            label: label.to_string(),
            value: Some(value),
        })
    }

    /// Keep a user-typed label whose value cannot be determined.
    pub fn label_only(text: &str) -> Option<Self> {
        let label = text.trim();
        (!label.is_empty()).then(|| Self {
            label: label.to_string(),
            value: None,
        })
    }

    /// `parse`, falling back to a label without a value.
    pub fn parse_or_label(text: &str) -> Option<Self> {
        Self::parse(text).or_else(|| Self::label_only(text))
    }
}

fn parse_decimal(s: &str) -> Option<f64> {
    let mut parts = s.split('.');
    let int = parts.next()?;
    let frac = parts.next();
    if parts.next().is_some() || int.is_empty() || !int.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if let Some(f) = frac
        && (f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    s.parse().ok()
}

fn roman_value(c: char) -> Option<u32> {
    Some(match c.to_ascii_uppercase() {
        'I' => 1,
        'V' => 5,
        'X' => 10,
        'L' => 50,
        'C' => 100,
        'D' => 500,
        'M' => 1000,
        _ => return None,
    })
}

fn to_roman(mut n: u32) -> String {
    const TABLE: [(u32, &str); 13] = [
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
    let mut out = String::new();
    for (v, s) in TABLE {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

fn parse_roman(s: &str) -> Option<f64> {
    // Mixed case ("Xi") is not a numeral; all-upper or all-lower only.
    let upper = s.chars().all(|c| c.is_ascii_uppercase());
    let lower = s.chars().all(|c| c.is_ascii_lowercase());
    if !(upper || lower) {
        return None;
    }
    let vals: Vec<i32> = s
        .chars()
        .map(|c| roman_value(c).map(|v| v as i32))
        .collect::<Option<_>>()?;
    let mut total = 0i32;
    for (i, &v) in vals.iter().enumerate() {
        if vals.get(i + 1).is_some_and(|&next| next > v) {
            total -= v;
        } else {
            total += v;
        }
    }
    // Accept only the canonical spelling, so "IIII" and "VX" are rejected.
    (total > 0 && total < 4000 && to_roman(total as u32).eq_ignore_ascii_case(s))
        .then_some(total as f64)
}

fn small_word(w: &str) -> Option<u32> {
    Some(match w {
        "zero" => 0,
        "one" | "first" => 1,
        "two" | "second" => 2,
        "three" | "third" => 3,
        "four" | "fourth" => 4,
        "five" | "fifth" => 5,
        "six" | "sixth" => 6,
        "seven" | "seventh" => 7,
        "eight" | "eighth" => 8,
        "nine" | "ninth" => 9,
        "ten" | "tenth" => 10,
        "eleven" | "eleventh" => 11,
        "twelve" | "twelfth" => 12,
        "thirteen" | "thirteenth" => 13,
        "fourteen" | "fourteenth" => 14,
        "fifteen" | "fifteenth" => 15,
        "sixteen" | "sixteenth" => 16,
        "seventeen" | "seventeenth" => 17,
        "eighteen" | "eighteenth" => 18,
        "nineteen" | "nineteenth" => 19,
        _ => return None,
    })
}

fn tens_word(w: &str) -> Option<u32> {
    Some(match w {
        "twenty" | "twentieth" => 20,
        "thirty" | "thirtieth" => 30,
        "forty" | "fortieth" => 40,
        "fifty" | "fiftieth" => 50,
        "sixty" | "sixtieth" => 60,
        "seventy" | "seventieth" => 70,
        "eighty" | "eightieth" => 80,
        "ninety" | "ninetieth" => 90,
        _ => return None,
    })
}

fn parse_words(s: &str) -> Option<f64> {
    let lower = s.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|t| !t.is_empty() && *t != "and")
        .collect();
    if tokens.is_empty() {
        return None;
    }
    let (mut total, mut current) = (0u32, 0u32);
    for t in tokens {
        if let Some(n) = small_word(t) {
            current += n;
        } else if let Some(n) = tens_word(t) {
            current += n;
        } else if t == "hundred" || t == "hundredth" {
            current = current.max(1) * 100;
        } else if t == "thousand" || t == "thousandth" {
            total += current.max(1) * 1000;
            current = 0;
        } else {
            return None;
        }
    }
    Some((total + current) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Option<f64> {
        ChapterNumber::parse(s).and_then(|n| n.value)
    }

    #[test]
    fn digits_and_decimals() {
        assert_eq!(v("12"), Some(12.0));
        assert_eq!(v("007"), Some(7.0));
        assert_eq!(v("12.5"), Some(12.5));
        assert_eq!(v(" 3: "), Some(3.0));
        assert_eq!(v("12."), Some(12.0), "a trailing dot is punctuation");
        assert_eq!(v("1.2.3"), None);
        assert_eq!(v("-4"), None);
        assert_eq!(v(".5"), None);
    }

    #[test]
    fn roman_numerals() {
        assert_eq!(v("IV"), Some(4.0));
        assert_eq!(v("XLII"), Some(42.0));
        assert_eq!(v("MCMXCIV"), Some(1994.0));
        assert_eq!(v("iv"), Some(4.0));
        assert_eq!(v("Iv"), None, "mixed case is not a numeral");
        assert_eq!(v("IIII"), None);
        assert_eq!(v("VX"), None);
        assert_eq!(v("ABC"), None);
    }

    #[test]
    fn english_number_words() {
        assert_eq!(v("One"), Some(1.0));
        assert_eq!(v("twelve"), Some(12.0));
        assert_eq!(v("Twenty-One"), Some(21.0));
        assert_eq!(v("ninety nine"), Some(99.0));
        assert_eq!(v("One hundred"), Some(100.0));
        assert_eq!(v("One hundred and five"), Some(105.0));
        assert_eq!(v("two hundred forty-two"), Some(242.0));
        assert_eq!(v("one thousand two hundred"), Some(1200.0));
        assert_eq!(v("Third"), Some(3.0));
        assert_eq!(v("twenty-first"), Some(21.0));
        assert_eq!(v("zero"), Some(0.0));
        assert_eq!(v("oneish"), None);
        assert_eq!(v("and"), None);
    }

    #[test]
    fn label_is_preserved() {
        let n = ChapterNumber::parse("  Twenty-One:").expect("number");
        assert_eq!(n.label, "Twenty-One");
        assert_eq!(n.value, Some(21.0));
    }

    #[test]
    fn labels_without_a_value_are_kept() {
        assert_eq!(ChapterNumber::parse("Final"), None);
        let n = ChapterNumber::parse_or_label(" Final ").expect("label");
        assert_eq!((n.label.as_str(), n.value), ("Final", None));
        assert!(ChapterNumber::parse_or_label("   ").is_none());
    }

    #[test]
    fn from_value_formats_whole_numbers_without_a_fraction() {
        assert_eq!(ChapterNumber::from_value(12.0).label, "12");
        assert_eq!(ChapterNumber::from_value(12.5).label, "12.5");
    }

    #[test]
    fn roman_round_trip_for_every_value() {
        for n in 1..4000u32 {
            assert_eq!(parse_roman(&to_roman(n)), Some(n as f64), "{n}");
        }
    }
}
