//! Mandarin pinyin (without tone marks): syllable segmentation and English-reader respelling.
//!
//! The respellings are tuned for the eSpeak English phonemizer that Piper voices use. Every
//! syllable spelling here was checked against Piper's phoneme output (see the pronunciation
//! notes in `docs/spikes/pronunciation.md`); syllables of one word are joined with `-`, which
//! makes eSpeak give each one its full vowel, as Mandarin does.

/// Every Mandarin syllable, sorted, so [`is_syllable`] can binary-search. `v` stands for `ü`.
const SYLLABLES: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "ba", "bai", "ban", "bang", "bao", "bei", "ben", "beng", "bi",
    "bian", "biao", "bie", "bin", "bing", "bo", "bu", "ca", "cai", "can", "cang", "cao", "ce",
    "cen", "ceng", "cha", "chai", "chan", "chang", "chao", "che", "chen", "cheng", "chi", "chong",
    "chou", "chu", "chua", "chuai", "chuan", "chuang", "chui", "chun", "chuo", "ci", "cong", "cou",
    "cu", "cuan", "cui", "cun", "cuo", "da", "dai", "dan", "dang", "dao", "de", "dei", "den",
    "deng", "di", "dian", "diao", "die", "ding", "diu", "dong", "dou", "du", "duan", "dui", "dun",
    "duo", "e", "ei", "en", "eng", "er", "fa", "fan", "fang", "fei", "fen", "feng", "fo", "fou",
    "fu", "ga", "gai", "gan", "gang", "gao", "ge", "gei", "gen", "geng", "gong", "gou", "gu",
    "gua", "guai", "guan", "guang", "gui", "gun", "guo", "ha", "hai", "han", "hang", "hao", "he",
    "hei", "hen", "heng", "hong", "hou", "hu", "hua", "huai", "huan", "huang", "hui", "hun", "huo",
    "ji", "jia", "jian", "jiang", "jiao", "jie", "jin", "jing", "jiong", "jiu", "ju", "juan",
    "jue", "jun", "ka", "kai", "kan", "kang", "kao", "ke", "ken", "keng", "kong", "kou", "ku",
    "kua", "kuai", "kuan", "kuang", "kui", "kun", "kuo", "la", "lai", "lan", "lang", "lao", "le",
    "lei", "leng", "li", "lia", "lian", "liang", "liao", "lie", "lin", "ling", "liu", "long",
    "lou", "lu", "luan", "lun", "luo", "lv", "lve", "ma", "mai", "man", "mang", "mao", "me", "mei",
    "men", "meng", "mi", "mian", "miao", "mie", "min", "ming", "miu", "mo", "mou", "mu", "na",
    "nai", "nan", "nang", "nao", "ne", "nei", "nen", "neng", "ni", "nian", "niang", "niao", "nie",
    "nin", "ning", "niu", "nong", "nou", "nu", "nuan", "nuo", "nv", "nve", "o", "ou", "pa", "pai",
    "pan", "pang", "pao", "pei", "pen", "peng", "pi", "pian", "piao", "pie", "pin", "ping", "po",
    "pou", "pu", "qi", "qia", "qian", "qiang", "qiao", "qie", "qin", "qing", "qiong", "qiu", "qu",
    "quan", "que", "qun", "ran", "rang", "rao", "re", "ren", "reng", "ri", "rong", "rou", "ru",
    "ruan", "rui", "run", "ruo", "sa", "sai", "san", "sang", "sao", "se", "sen", "seng", "sha",
    "shai", "shan", "shang", "shao", "she", "shei", "shen", "sheng", "shi", "shou", "shu", "shua",
    "shuai", "shuan", "shuang", "shui", "shun", "shuo", "si", "song", "sou", "su", "suan", "sui",
    "sun", "suo", "ta", "tai", "tan", "tang", "tao", "te", "teng", "ti", "tian", "tiao", "tie",
    "ting", "tong", "tou", "tu", "tuan", "tui", "tun", "tuo", "wa", "wai", "wan", "wang", "wei",
    "wen", "weng", "wo", "wu", "xi", "xia", "xian", "xiang", "xiao", "xie", "xin", "xing", "xiong",
    "xiu", "xu", "xuan", "xue", "xun", "ya", "yan", "yang", "yao", "ye", "yi", "yin", "ying", "yo",
    "yong", "you", "yu", "yuan", "yue", "yun", "za", "zai", "zan", "zang", "zao", "ze", "zei",
    "zen", "zeng", "zha", "zhai", "zhan", "zhang", "zhao", "zhe", "zhei", "zhen", "zheng", "zhi",
    "zhong", "zhou", "zhu", "zhua", "zhuai", "zhuan", "zhuang", "zhui", "zhun", "zhuo", "zi",
    "zong", "zou", "zu", "zuan", "zui", "zun", "zuo",
];

/// Initials, longest first so `zh` wins over `z`.
const INITIALS: &[&str] = &[
    "zh", "ch", "sh", "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "r",
    "z", "c", "s", "y", "w",
];

/// Longest syllable, in bytes (`chuang`, `shuang`, `zhuang`).
const MAX_SYLLABLE_LEN: usize = 6;

pub fn is_syllable(s: &str) -> bool {
    SYLLABLES.binary_search(&s).is_ok()
}

/// Split an ASCII word into pinyin syllables, using as few syllables as possible.
/// Case is ignored. Returns `None` when the word is not entirely pinyin.
///
/// Only the first syllable may start with `a`, `e` or `o`: pinyin writes an apostrophe
/// before such a syllable inside a word (`Xi'an`), so `Queen` is not `que` + `en`.
pub fn segment(word: &str) -> Option<Vec<String>> {
    if word.is_empty() || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let w = word.to_ascii_lowercase();
    let n = w.len();
    // best[i] = fewest-syllable split of w[..i], as the start of each syllable.
    let mut best: Vec<Option<Vec<usize>>> = vec![None; n + 1];
    best[0] = Some(Vec::new());
    for i in 0..n {
        let Some(prefix) = best[i].clone() else {
            continue;
        };
        if i > 0 && matches!(w.as_bytes()[i], b'a' | b'e' | b'o') {
            continue;
        }
        for j in (i + 1)..=(i + MAX_SYLLABLE_LEN).min(n) {
            if !is_syllable(&w[i..j]) {
                continue;
            }
            let better = best[j].as_ref().is_none_or(|b| prefix.len() + 1 < b.len());
            if better {
                let mut starts = prefix.clone();
                starts.push(i);
                best[j] = Some(starts);
            }
        }
    }
    let starts = best[n].take()?;
    let mut out = Vec::with_capacity(starts.len());
    for (k, &s) in starts.iter().enumerate() {
        let e = starts.get(k + 1).copied().unwrap_or(n);
        out.push(w[s..e].to_string());
    }
    Some(out)
}

fn split(s: &str) -> (&str, &str) {
    for ini in INITIALS {
        if let Some(rest) = s.strip_prefix(ini)
            && !rest.is_empty()
        {
            return (ini, rest);
        }
    }
    ("", s)
}

/// True when a syllable could hardly be English: a `zh`, `x`, `q`, `z` or `c` (not `ch`)
/// initial, or a typically Mandarin final such as `ao`, `uo`, `iang` or `ong`.
pub fn is_distinctive_syllable(s: &str) -> bool {
    let (ini, fin) = split(s);
    if matches!(ini, "zh" | "x" | "q" | "z" | "c") || matches!(s, "yu" | "yun" | "yuan" | "yue") {
        return true;
    }
    matches!(
        fin,
        "ao" | "ou"
            | "ui"
            | "iu"
            | "uo"
            | "ian"
            | "iao"
            | "iang"
            | "iong"
            | "uang"
            | "uan"
            | "ong"
            | "eng"
            | "ang"
            | "ai"
            | "ei"
            | "ia"
            | "ie"
            | "ue"
            | "v"
            | "ve"
    )
}

/// True when the word starts with a sound English words don't start with (`zh`, `x`, `q`
/// without `u`). Such a word is pinyin even when the book also uses it in lowercase (`qi`).
pub fn has_foreign_initial(word: &str) -> bool {
    let w = word.to_ascii_lowercase();
    w.starts_with("zh") || w.starts_with('x') || (w.starts_with('q') && !w.starts_with("qu"))
}

/// Initial consonants, as an English reader would spell them.
fn initial_sound(ini: &str) -> &str {
    match ini {
        "zh" | "j" => "j",
        "q" | "ch" => "ch",
        "x" | "sh" => "sh",
        "c" => "ts",
        other => other,
    }
}

/// Consonants English happily clusters with `w` (`gw`, `kw`, `dw`, `tw`, `sw`). After any
/// other consonant eSpeak spells the letters out (`Lwaw` → "L-waw"), so `oo` is inserted.
fn clusters_with_w(ini: &str) -> bool {
    matches!(ini, "g" | "k" | "d" | "t" | "s")
}

/// Respell one syllable (lowercase pinyin) for an English reader.
pub fn respell_syllable(s: &str) -> String {
    let whole = match s {
        // y- and w- syllables, which are spelled with a glide rather than an initial.
        "yi" => Some("ee"),
        "ya" => Some("yah"),
        "ye" => Some("yeh"),
        "yao" => Some("yau"),
        "you" => Some("yoh"),
        "yan" => Some("yen"),
        "yin" => Some("een"),
        "yang" => Some("yahng"),
        "ying" => Some("ying"),
        "yong" => Some("yoong"),
        "yu" => Some("yew"),
        "yue" => Some("yooweh"),
        "yuan" => Some("yoowen"),
        "yun" => Some("yoon"),
        "yo" => Some("yaw"),
        "wu" => Some("woo"),
        "wa" => Some("wah"),
        "wo" => Some("waw"),
        "wai" => Some("wye"),
        "wei" => Some("way"),
        "wan" => Some("wahn"),
        "wen" => Some("wun"),
        "wang" => Some("wahng"),
        "weng" => Some("wung"),
        // The buzzed vowel after zh/ch/sh/r and z/c/s.
        "zhi" => Some("jir"),
        "chi" => Some("chir"),
        "shi" => Some("shir"),
        "ri" => Some("rir"),
        "zi" => Some("zuh"),
        "ci" => Some("tsuh"),
        "si" => Some("suh"),
        // Vowel-only syllables.
        "a" => Some("ah"),
        "ai" => Some("eye"),
        "an" => Some("ahn"),
        "ang" => Some("ahng"),
        "ao" => Some("ouw"),
        "e" => Some("uh"),
        "ei" => Some("ay"),
        "en" => Some("un"),
        "eng" => Some("ung"),
        "er" => Some("ar"),
        "o" => Some("aw"),
        "ou" => Some("oh"),
        // `zheng` as "jung" is read like German "Jung".
        "zheng" => Some("djung"),
        _ => None,
    };
    if let Some(w) = whole {
        return w.to_string();
    }
    let (ini, fin) = split(s);
    let head = initial_sound(ini);
    let umlaut = matches!(ini, "j" | "q" | "x");
    let tail: String = match fin {
        "u" if umlaut => "oo".into(),
        "ue" if umlaut => "ooweh".into(),
        "uan" if umlaut => "oowen".into(),
        "un" if umlaut => "eeyoon".into(),
        "v" => "ew".into(),
        "ve" => "ooweh".into(),
        // i-glides: consonant + y reads as "eye" (Tyen → "tie-en"), so spell "ee" + y.
        "ia" => "eeyah".into(),
        "ie" => "eeyeh".into(),
        "iao" => "eeyau".into(),
        "iu" => "eeyoh".into(),
        "ian" => "eeyen".into(),
        "iang" => "eeyahng".into(),
        "iong" => "eeyoong".into(),
        "ua" | "uo" | "uai" | "ui" | "uan" | "uang" => {
            let glide = match fin {
                "ua" => "wah",
                "uo" => "waw",
                "uai" => "wye",
                "ui" => "way",
                "uan" => "wahn",
                _ => "wahng",
            };
            if clusters_with_w(ini) {
                glide.into()
            } else {
                format!("oo{glide}")
            }
        }
        "a" => "ah".into(),
        "o" => "aw".into(),
        "e" => "uh".into(),
        "ai" => "ye".into(),
        "ei" => "ay".into(),
        "ao" => "au".into(),
        "ou" => "oh".into(),
        "an" => "ahn".into(),
        "en" => "un".into(),
        "ang" => "ahng".into(),
        "eng" => "ung".into(),
        "ong" => "oong".into(),
        "i" => "ee".into(),
        "in" => "een".into(),
        "ing" => "ing".into(),
        "u" => "oo".into(),
        "un" => "oon".into(),
        other => other.into(),
    };
    format!("{head}{tail}")
}

/// Respell a pinyin word (one or more syllables) for an English reader, keeping the case of
/// its first letter. Returns `None` when the word is not pinyin.
pub fn respell_word(word: &str) -> Option<String> {
    let syllables = segment(word)?;
    let joined = syllables
        .iter()
        .map(|s| respell_syllable(s))
        .collect::<Vec<_>>()
        .join("-");
    let capital = word.chars().next().is_some_and(char::is_uppercase);
    if !capital {
        return Some(joined);
    }
    let mut chars = joined.chars();
    Some(match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => joined,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syllable_table_is_sorted_and_unique() {
        assert!(SYLLABLES.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn segments_names() {
        assert_eq!(segment("Yaoyang").unwrap(), ["yao", "yang"]);
        assert_eq!(segment("Tianxiao").unwrap(), ["tian", "xiao"]);
        assert_eq!(segment("FengFu").unwrap(), ["feng", "fu"]);
        assert_eq!(
            segment("Xian").unwrap(),
            ["xian"],
            "fewest syllables wins over xi-an"
        );
        assert!(
            segment("Palace").is_some(),
            "English words can look like pinyin"
        );
        assert!(segment("Brother").is_none());
        assert!(
            segment("Queen").is_none(),
            "no vowel-initial syllable inside a word"
        );
        assert_eq!(segment("Aowu").unwrap(), ["ao", "wu"]);
        assert!(segment("Lü").is_none(), "non-ASCII is not handled");
        assert!(segment("").is_none());
    }

    #[test]
    fn respells_the_tested_names() {
        let cases = [
            ("Long", "Loong"),
            ("Chen", "Chun"),
            ("Li", "Lee"),
            ("Hao", "Hau"),
            ("Zhou", "Joh"),
            ("Yaoyang", "Yau-yahng"),
            ("Shi", "Shir"),
            ("Feng", "Fung"),
            ("Qi", "Chee"),
            ("qi", "chee"),
            ("Tianxiao", "Teeyen-sheeyau"),
            ("Xia", "Sheeyah"),
            ("Luo", "Loowaw"),
            ("Huang", "Hoowahng"),
            ("Guo", "Gwaw"),
            ("Xuantian", "Shoowen-teeyen"),
            ("Baichi", "Bye-chir"),
            ("Zheng", "Djung"),
            ("Cang", "Tsahng"),
            ("Yun", "Yoon"),
            ("Jiang", "Jeeyahng"),
            ("Xu", "Shoo"),
            ("Wei", "Way"),
        ];
        for (written, spoken) in cases {
            assert_eq!(respell_word(written).as_deref(), Some(spoken), "{written}");
        }
    }

    #[test]
    fn every_syllable_respells_to_ascii_letters() {
        for s in SYLLABLES {
            let r = respell_syllable(s);
            assert!(
                !r.is_empty() && r.bytes().all(|b| b.is_ascii_lowercase()),
                "{s} → {r}"
            );
        }
    }

    #[test]
    fn distinctive_syllables() {
        for s in ["zhou", "xin", "qi", "hao", "long", "yun", "cang", "guo"] {
            assert!(is_distinctive_syllable(s), "{s}");
        }
        for s in ["ben", "dan", "li", "ling", "ti", "na", "ken"] {
            assert!(!is_distinctive_syllable(s), "{s}");
        }
    }

    #[test]
    fn foreign_initials() {
        assert!(has_foreign_initial("qi"));
        assert!(has_foreign_initial("Xiao"));
        assert!(has_foreign_initial("Zhou"));
        assert!(!has_foreign_initial("queen"));
        assert!(!has_foreign_initial("long"));
    }
}
