//! Output naming (OUT-07/08/09): file and folder names that are valid on Windows and Linux.
//!
//! Sanitisation, in order: NFC normalise; strip control characters; replace `<>:"/\|?*`
//! with `-`; collapse whitespace; truncate to 120 graphemes **and** 200 UTF-8 bytes without
//! splitting a grapheme (filesystems limit names to 255 bytes, which 120 emoji would exceed);
//! trim trailing dots and spaces; fall back to `Untitled`; suffix Windows reserved device
//! names with `_`.

use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// Maximum length, in graphemes, of the stem of a generated name.
pub const MAX_STEM_CHARS: usize = 120;
/// Maximum length, in UTF-8 bytes, of the stem. Leaves room for ` (99)` and an extension
/// within the 255-byte limit of common filesystems.
pub const MAX_STEM_BYTES: usize = 200;
/// Extension of chapter files.
pub const CHAPTER_EXTENSION: &str = "mp3";

const FORBIDDEN: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn is_reserved(stem: &str) -> bool {
    RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem))
}

/// Keep whole graphemes while both limits hold.
fn truncate_graphemes(s: &str, max_graphemes: usize, max_bytes: usize) -> String {
    let mut out = String::new();
    for (i, g) in s.graphemes(true).enumerate() {
        if i >= max_graphemes || out.len() + g.len() > max_bytes {
            break;
        }
        out.push_str(g);
    }
    out
}

fn sanitize_limited(s: &str, limit: usize, byte_limit: usize) -> String {
    let cleaned: String = s
        .nfc()
        .filter(|c| !c.is_control())
        .map(|c| if FORBIDDEN.contains(&c) { '-' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let truncated = truncate_graphemes(&collapsed, limit, byte_limit);
    let trimmed = truncated.trim_end_matches(['.', ' ']).trim_start();
    let mut out = if trimmed.is_empty() {
        "Untitled".to_string()
    } else {
        trimmed.to_string()
    };
    // Windows treats `CON`, `CON.txt` and `con` alike, so check the part before the first dot.
    let head_len = out.find('.').unwrap_or(out.len());
    if is_reserved(&out[..head_len]) {
        out.insert(head_len, '_');
    }
    out
}

/// Sanitise one path component (a title, a book folder name).
pub fn sanitize_component(s: &str) -> String {
    sanitize_limited(s, MAX_STEM_CHARS, MAX_STEM_BYTES)
}

/// Folder name for a book. Uses the same sanitiser as chapter files.
pub fn book_folder_name(title: &str) -> String {
    sanitize_component(title)
}

/// Digits used to pad the chapter index: `max(3, digits(total))`.
pub fn pad_width(total: usize) -> usize {
    total.to_string().len().max(3)
}

/// `NNN - Title`, without extension. `index` is the 1-based position of the file.
pub fn chapter_file_stem(index: usize, total: usize, title: &str) -> String {
    let prefix = format!("{index:0width$} - ", width = pad_width(total));
    let chars = MAX_STEM_CHARS.saturating_sub(prefix.chars().count()).max(1);
    let bytes = MAX_STEM_BYTES.saturating_sub(prefix.len()).max(4);
    format!("{prefix}{}", sanitize_limited(title, chars, bytes))
}

/// `NNN - Title.mp3`.
pub fn chapter_file_name(index: usize, total: usize, title: &str) -> String {
    format!(
        "{}.{CHAPTER_EXTENSION}",
        chapter_file_stem(index, total, title)
    )
}

/// Make `stem.ext` unique within `taken` (compared case-insensitively, as on Windows) by
/// appending ` (2)`, ` (3)` and so on, and record the result in `taken`.
pub fn unique_file_name(stem: &str, ext: &str, taken: &mut HashSet<String>) -> String {
    let full = |s: &str| {
        if ext.is_empty() {
            s.to_string()
        } else {
            format!("{s}.{ext}")
        }
    };
    let mut candidate = full(stem);
    let mut n = 2;
    while taken.contains(&candidate.to_lowercase()) {
        let suffix = format!(" ({n})");
        let room = MAX_STEM_CHARS.saturating_sub(suffix.chars().count());
        let base = truncate_graphemes(stem, room, MAX_STEM_BYTES.saturating_sub(suffix.len()));
        candidate = full(&format!("{}{suffix}", base.trim_end_matches(['.', ' '])));
        n += 1;
    }
    taken.insert(candidate.to_lowercase());
    candidate
}

/// Independent check that a name is acceptable on both Windows and Linux. Used by tests as
/// the oracle for the sanitiser, and available for validating user-supplied names.
pub fn is_valid_file_name(name: &str) -> bool {
    // 255 bytes on ext4 and most Linux filesystems, 255 UTF-16 units on NTFS.
    if name.is_empty() || name.len() > 255 || name.encode_utf16().count() > 255 {
        return false;
    }
    if name
        .chars()
        .any(|c| c.is_control() || FORBIDDEN.contains(&c))
    {
        return false;
    }
    if name.starts_with(' ') || name.ends_with(' ') || name.ends_with('.') {
        return false;
    }
    let head = name.split('.').next().unwrap_or(name);
    !is_reserved(head)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn replaces_forbidden_characters_and_collapses_whitespace() {
        assert_eq!(
            sanitize_component("What? Why: <now> \"here\"/there\\x|y*"),
            "What- Why- -now- -here--there-x-y-"
        );
        assert_eq!(sanitize_component("  a \t\n b   c  "), "a b c");
    }

    #[test]
    fn strips_control_characters() {
        assert_eq!(sanitize_component("a\u{0}b\u{7}c\u{1b}d"), "abcd");
    }

    #[test]
    fn trims_trailing_dots_and_spaces_and_falls_back() {
        assert_eq!(sanitize_component("The End..."), "The End");
        assert_eq!(sanitize_component(" . . "), "Untitled");
        assert_eq!(sanitize_component(""), "Untitled");
        assert_eq!(sanitize_component("???"), "---");
    }

    #[test]
    fn suffixes_windows_reserved_names() {
        for n in ["CON", "con", "Nul", "COM1", "lpt9", "AUX"] {
            assert_eq!(sanitize_component(n), format!("{n}_"));
        }
        assert_eq!(sanitize_component("CON.txt"), "CON_.txt");
        assert_eq!(sanitize_component("CONSOLE"), "CONSOLE");
        assert_eq!(sanitize_component("COM10"), "COM10");
    }

    #[test]
    fn normalises_to_nfc() {
        // "e" + combining acute becomes the single precomposed character.
        assert_eq!(sanitize_component("Cafe\u{301}"), "Caf\u{e9}");
    }

    #[test]
    fn truncates_without_splitting_graphemes() {
        let family = "👨‍👩‍👧"; // one grapheme, several scalar values
        let long = family.repeat(200);
        let out = sanitize_component(&long);
        // 25 bytes per family emoji, so the byte limit (200) bites before 120 graphemes.
        assert_eq!(out.graphemes(true).count(), MAX_STEM_BYTES / family.len());
        assert!(out.len() <= MAX_STEM_BYTES);
        assert!(out.graphemes(true).all(|g| g == family));
        let ascii = sanitize_component(&"a".repeat(500));
        assert_eq!(ascii.chars().count(), MAX_STEM_CHARS);
    }

    #[test]
    fn index_is_padded_to_at_least_three_digits() {
        assert_eq!(chapter_file_name(1, 10, "Intro"), "001 - Intro.mp3");
        assert_eq!(chapter_file_name(42, 999, "x"), "042 - x.mp3");
        assert_eq!(chapter_file_name(7, 1000, "x"), "0007 - x.mp3");
        assert_eq!(chapter_file_name(12345, 12345, "x"), "12345 - x.mp3");
        assert_eq!(pad_width(5), 3);
        assert_eq!(pad_width(1000), 4);
    }

    #[test]
    fn chapter_stem_never_exceeds_the_limit() {
        let stem = chapter_file_stem(1, 10, &"x".repeat(500));
        assert_eq!(stem.chars().count(), MAX_STEM_CHARS);
        assert!(stem.starts_with("001 - xxx"));
        let wide = chapter_file_stem(1, 10, &"漢".repeat(500));
        assert!(wide.len() <= MAX_STEM_BYTES, "{}", wide.len());
    }

    #[test]
    fn collisions_get_numeric_suffixes_case_insensitively() {
        let mut taken = HashSet::new();
        assert_eq!(
            unique_file_name("001 - Intro", "mp3", &mut taken),
            "001 - Intro.mp3"
        );
        assert_eq!(
            unique_file_name("001 - Intro", "mp3", &mut taken),
            "001 - Intro (2).mp3"
        );
        assert_eq!(
            unique_file_name("001 - INTRO", "mp3", &mut taken),
            "001 - INTRO (3).mp3"
        );
        assert_eq!(unique_file_name("Other", "mp3", &mut taken), "Other.mp3");
    }

    #[test]
    fn collision_suffix_respects_the_length_limit() {
        let mut taken = HashSet::new();
        let stem = "y".repeat(MAX_STEM_CHARS);
        unique_file_name(&stem, "mp3", &mut taken);
        let second = unique_file_name(&stem, "mp3", &mut taken);
        assert!(second.ends_with(" (2).mp3"));
        assert!(second.trim_end_matches(".mp3").chars().count() <= MAX_STEM_CHARS);
        assert!(second.len() <= 255);
    }

    #[test]
    fn oracle_rejects_what_it_should() {
        for bad in [
            "", "a/b", "a:b", "x.", "x ", " x", "CON", "con.txt", "a\u{1}b", "q?",
        ] {
            assert!(!is_valid_file_name(bad), "{bad:?}");
        }
        for good in ["001 - Intro.mp3", "第一章.mp3", "CONSOLE", "a.b"] {
            assert!(is_valid_file_name(good), "{good:?}");
        }
    }

    proptest! {
        #[test]
        fn any_title_yields_a_valid_chapter_file_name(
            title in "\\PC{0,300}",
            total in 1usize..200_000,
            index_seed in 0usize..200_000,
        ) {
            let index = 1 + index_seed % total;
            let name = chapter_file_name(index, total, &title);
            prop_assert!(is_valid_file_name(&name), "{name:?}");
            let prefix = format!("{:0w$}", index, w = pad_width(total));
            prop_assert!(name.starts_with(&prefix));
            let stem = chapter_file_stem(index, total, &title);
            prop_assert!(stem.graphemes(true).count() <= MAX_STEM_CHARS);
            prop_assert!(stem.len() <= MAX_STEM_BYTES + 1, "{} bytes", stem.len());
        }

        #[test]
        fn any_text_yields_a_valid_folder_name(title in ".{0,400}") {
            let name = book_folder_name(&title);
            prop_assert!(is_valid_file_name(&name), "{name:?}");
            prop_assert!(name.graphemes(true).count() <= MAX_STEM_CHARS + 1);
            prop_assert!(name.len() <= MAX_STEM_BYTES + 1);
        }

        #[test]
        fn sanitising_is_idempotent(title in "\\PC{0,200}") {
            let once = sanitize_component(&title);
            prop_assert_eq!(sanitize_component(&once), once);
        }

        #[test]
        fn unique_names_never_collide_and_stay_valid(
            titles in proptest::collection::vec("[a-zA-Z ]{0,6}", 1..40)
        ) {
            let mut taken = HashSet::new();
            let mut seen = HashSet::new();
            for t in &titles {
                let stem = chapter_file_stem(1, 40, t);
                let name = unique_file_name(&stem, CHAPTER_EXTENSION, &mut taken);
                prop_assert!(is_valid_file_name(&name), "{name:?}");
                prop_assert!(seen.insert(name.to_lowercase()), "duplicate {name:?}");
            }
        }
    }
}
