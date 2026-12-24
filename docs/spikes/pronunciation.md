# Spike: pronouncing Chinese names (2026-12-19)

**Question:** how can the app make Piper's English voices say romanised Chinese
names (pinyin) properly, without changing the book's text? Outcome: ADR-024,
PRD §6.4a, architecture §4.5.

## What Piper does today

Piper (legacy `2023.11.14-2`, `en_GB-alan-low`) phonemizes with eSpeak's
English rules. `piper --debug` prints the phonemes:

| Written | Piper phonemes | Heard as |
|---|---|---|
| Long Chen | `lˈɒŋ tʃˈɛn` | "long chen" |
| Zhou Yaoyang | `ʒˈuː jˌeɪəjˈæŋ` | "zhoo yay-uh-yang" |
| Qi | `kˈaɪ` | "kai" |
| Xia | `zˈiə` | "zeer" |
| Xuantian | `kʃuːˈænʃən` | "kshoo-anshun" |

## Phoneme markup does not work

eSpeak accepts `[[…]]` phoneme input, but Piper passes text to
`espeak_TextToPhonemes`, which does not honour it: `[[l'UN tS'@n]]` comes out
as the letters "L-U-N T-S…". Piper's `--json-input` accepts only text, not
phonemes. **Respelling with ordinary letters is the only lever**, and it
works for any engine.

## Respellings checked against Piper's phonemes

Method: `echo "<word>." | piper -m <voice> -f /dev/null --debug` and read the
`Converting … phoneme(s) to ids:` line. Findings that shaped the rules in
`crates/core/src/pronounce/pinyin.rs`:

* **Consonant + `y` reads as "eye"**: `Tyen` → `tˈaɪən`, `Shyah` → `ʃˈaɪɐ`.
  Spell an `ee` before the glide instead: `Teeyen` → `tˈiːjən`, `Sheeyah` →
  `ʃˈiːjɐ`.
* **Consonant + `w` is spelled out** except after g, k, d, t and s: `Lwaw` →
  `ˈɛlwˈɔː`, `Hwah` → `ˈeɪtʃwˈɑː`, `Shwen` → `ˌɛsˈeɪtʃwˈɛn`. Insert `oo`:
  `Loowaw` → `lˈuːwɔː`, `Hoowahng` → `hˈuːwɑːŋ`. `Gwaw`, `Kwahng`, `Dwahn`
  and `Swaw` are fine.
* **`ow` is ambiguous** (`Bow`, `Low`, `Show` → "oh"); `au` is always "ow"
  (`Bau` → `bˈaʊ`). So `ao` → `au`, standalone `ao` → `ouw`.
* **`Shew` reads "show"**, so `xu` → `shoo`.
* **`Jung` reads like German** (`jˈʊŋ`), so `zheng` → `djung` (`dʒˈʌŋ`).
* **`ai` after a consonant** → `-ye` (`Bye`, `Lye`, `Tsye` all `aɪ`); joined
  into a longer word (`Beyechir`) it breaks, which is one reason syllables are
  hyphenated.
* **Hyphens between syllables** give each one its full vowel (`Yow-yahng` →
  `jˈaʊjˈɑːŋ`, but `Yowyahng` → `jˈaʊɪˌɑːŋ`). Mandarin gives every syllable
  full weight, so this is also closer to the original.
* **`Shir`** for `shi` (`ʃˈɜː`) is an approximation of the buzzed vowel;
  `Shr` is spelled out as letters.

## Detection on a real book

`n2a pronounce` on a 4.2-million-character xianxia translation (342 spine
documents) finds 177 names in about 8 s (debug build). The top 40 were all
real names or terms. Remaining false positives are rare English words used
only in capitalised titles (for example `Mixing`, `Mule` inside a technique
name) with 2–3 uses; the user ignores them. `Queen` and `Eroding` were removed
by the vowel-initial rule. Names written with an apostrophe (`Tang Wan'er`)
are matched up to the apostrophe (`Tang Wan`), which still sounds right.

## Cloud voices (not adopted)

ElevenLabs v4, Turbo 2.5 and Gemini TTS were sampled through a third-party
API on the same passage. They sound more natural, but still read names as
English words unless respelled (ElevenLabs read "Shi Feng" as "Xue Feng").
Estimated cost for this book was about $120–250 (Gemini roughly $40, not
tested). Cloud services remain a V1 non-goal (PRD §4); the respelling list
helps both kinds of engine.
