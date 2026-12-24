//! The word filter for a Chat with a stranger: a word on a list (`words/<language>.txt`, one word
//! a line, `#` for a comment) is shown as asterisks, one for each of its characters. Every list
//! applies to every line, since a stranger may write in any language. Words are compared folded:
//! lower case, without accents, with full-width letters made plain and with the common digit and
//! symbol stand-ins (`sh1t`, `$hit`) read as letters. Whole words only, so a town such as
//! Scunthorpe keeps its name, except in scripts written without spaces (Chinese, Japanese, Korean
//! syllables), where a listed word is found inside a longer run unless it overlaps an innocent
//! compound its list names on a `!` line (ぱちんこ, 生日). A letter written three times
//! or more where the listed word has it fewer times still matches (`fuuuck`). Doubled letters
//! do not: `slutt` (Norwegian "end") is not `slut`, nor `as` `ass`. It runs where the line is shown,
//! on the reader's machine, and the reader can turn it off in Settings → Online.
//!
//! shortcut: the lists had a machine review of each language (#337), not a speaker's; a list that masks an everyday word is fixed in its file.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Every list, by language code (the part of a locale before `-`).
const LISTS: &[(&str, &str)] = &[
    ("ca", include_str!("words/ca.txt")),
    ("cs", include_str!("words/cs.txt")),
    ("da", include_str!("words/da.txt")),
    ("de", include_str!("words/de.txt")),
    ("el", include_str!("words/el.txt")),
    ("en", include_str!("words/en.txt")),
    ("es", include_str!("words/es.txt")),
    ("et", include_str!("words/et.txt")),
    ("eu", include_str!("words/eu.txt")),
    ("fa", include_str!("words/fa.txt")),
    ("fi", include_str!("words/fi.txt")),
    ("fr", include_str!("words/fr.txt")),
    ("he", include_str!("words/he.txt")),
    ("hy", include_str!("words/hy.txt")),
    ("it", include_str!("words/it.txt")),
    ("ja", include_str!("words/ja.txt")),
    ("ka", include_str!("words/ka.txt")),
    ("ko", include_str!("words/ko.txt")),
    ("lt", include_str!("words/lt.txt")),
    ("lv", include_str!("words/lv.txt")),
    ("nl", include_str!("words/nl.txt")),
    ("no", include_str!("words/no.txt")),
    ("pl", include_str!("words/pl.txt")),
    ("sv", include_str!("words/sv.txt")),
    ("uk", include_str!("words/uk.txt")),
    ("zh", include_str!("words/zh.txt")),
];

struct Words {
    /// Folded words matched against a whole word.
    whole: HashSet<String>,
    /// The same words by their runs (`runs`): each run's letter, then each run's length.
    stretched: HashMap<String, Vec<Vec<usize>>>,
    /// Folded words in a script without spaces, matched inside a word.
    inside: Vec<String>,
    /// Folded innocent compounds (`!` lines) in a script without spaces: a match that overlaps
    /// one is not masked, so ぱちんこ (pachinko) keeps its ちんこ.
    innocent: Vec<String>,
}

static WORDS: LazyLock<Words> = LazyLock::new(|| {
    let mut words = Words { whole: HashSet::new(), stretched: HashMap::new(), inside: Vec::new(), innocent: Vec::new() };
    for word in LISTS.iter().flat_map(|(_, list)| list.lines().map(str::trim)) {
        let folded: String = fold(&word.trim_start_matches('!').chars().collect::<Vec<_>>()).into_iter().map(|(c, _)| c).collect();
        if let Some(innocent) = word.strip_prefix('!') {
            assert!(innocent.chars().any(unspaced), "only a script without spaces has innocent compounds: {word}");
            words.innocent.push(folded);
        } else if word.is_empty() || word.starts_with('#') {
            continue;
        } else if word.chars().any(unspaced) {
            words.inside.push(folded);
        } else {
            let (letters, lengths) = runs(&folded);
            words.stretched.entry(letters).or_default().push(lengths);
            words.whole.insert(folded);
        }
    }
    words
});

/// A character that can be part of a word, including the symbols that stand in for letters.
fn in_word(c: char) -> bool {
    c.is_alphanumeric() || is_combining_mark(c) || c == '@' || c == '$'
}

/// Han, kana and Hangul: scripts whose words are not set apart by spaces.
fn unspaced(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x3040..=0x30FF | 0x3130..=0x318F | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

/// The folded characters of a word, each with the index of the character it came from.
fn fold(word: &[char]) -> Vec<(char, usize)> {
    // Digits stand for letters only next to letters, so `1500` or `1-0` stay what they are.
    let leet = word.iter().any(|c| c.is_alphabetic());
    let mut out = Vec::new();
    for (i, &c) in word.iter().enumerate() {
        let c = match c {
            '0' if leet => 'o',
            '1' if leet => 'i',
            '3' if leet => 'e',
            '4' if leet => 'a',
            '@' => 'a',
            '5' | '$' if leet => 's',
            '7' if leet => 't',
            _ => c,
        };
        for f in c.to_lowercase().collect::<String>().nfkd().filter(|f| !is_combining_mark(*f)) {
            out.extend(f.to_lowercase().map(|f| (f, i)));
        }
    }
    out
}

/// A folded word as its runs of one letter: the letters once each (`fuuuck` gives `fuck`) and
/// how many times each is written.
fn runs(word: &str) -> (String, Vec<usize>) {
    let (mut letters, mut lengths) = (String::new(), Vec::new());
    let mut last = None;
    for c in word.chars() {
        if last == Some(c) {
            *lengths.last_mut().unwrap() += 1;
        } else {
            letters.push(c);
            lengths.push(1);
        }
        last = Some(c);
    }
    (letters, lengths)
}

/// Whether the folded word `s` is a listed word with some of its letters written three times or
/// more: a run of two is a letter of many everyday words.
fn stretched(s: &str) -> bool {
    let (letters, lengths) = runs(s);
    WORDS.stretched.get(&letters).is_some_and(|listed| listed.iter().any(|l| l.iter().zip(&lengths).all(|(l, n)| n == l || (*n >= 3 && n > l))))
}

/// `text` with every listed word masked.
pub fn mask(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut hide = vec![false; chars.len()];
    let mut i = 0;
    while i < chars.len() {
        if !in_word(chars[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && in_word(chars[i]) {
            i += 1;
        }
        let folded = fold(&chars[start..i]);
        let s: String = folded.iter().map(|(c, _)| c).collect();
        if WORDS.whole.contains(&s) || stretched(&s) {
            hide[start..i].fill(true);
            continue;
        }
        // Byte spans of the innocent compounds in this word.
        let innocent: Vec<(usize, usize)> =
            WORDS.innocent.iter().flat_map(|w| s.match_indices(w.as_str()).map(|(at, w)| (at, at + w.len()))).collect();
        for word in &WORDS.inside {
            for (at, _) in s.match_indices(word.as_str()) {
                if innocent.iter().any(|&(a, b)| a < at + word.len() && at < b) {
                    continue;
                }
                let first = s[..at].chars().count();
                let last = first + word.chars().count() - 1;
                hide[start + folded[first].1..=start + folded[last].1].fill(true);
            }
        }
    }
    chars.iter().zip(hide).map(|(&c, h)| if h { '*' } else { c }).collect()
}

#[cfg(test)]
mod tests {
    use super::{LISTS, WORDS, fold, in_word, mask, stretched};

    /// The listed words of a list, without comments and innocent compounds.
    fn entries(list: &str) -> impl Iterator<Item = &str> {
        list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('!'))
    }

    #[test]
    fn words_masks_listed_words_whatever_their_case() {
        assert_eq!(mask("what the fuck"), "what the ****");
        assert_eq!(mask("FUCK this"), "**** this");
        assert_eq!(mask("Shit!"), "****!");
        assert_eq!(mask("good game, well played"), "good game, well played");
    }

    #[test]
    fn words_masks_whole_words_only() {
        assert_eq!(mask("Scunthorpe and Penistone"), "Scunthorpe and Penistone");
        assert_eq!(mask("cunt"), "****");
        assert_eq!(mask("shitake"), "shitake");
    }

    #[test]
    fn words_counts_letters_not_bytes() {
        // Danish: a word with æ keeps one asterisk a letter, and the text around it is unchanged.
        assert_eq!(mask("din røvhul!"), "din ******!");
        assert_eq!(mask("ÆØÅ"), "ÆØÅ");
    }

    #[test]
    fn words_sees_through_accents_stand_ins_and_full_width_letters() {
        assert_eq!(mask("sh1t"), "****");
        assert_eq!(mask("$hit happens"), "**** happens");
        assert_eq!(mask("a55hole"), "*******");
        assert_eq!(mask("FÜCK"), "****");
        assert_eq!(mask("ｆｕｃｋ"), "****");
        assert_eq!(mask("cabron y cabrón"), "****** y ******");
        // Decomposed accents count as one character with their letter.
        assert_eq!(mask("encule\u{301}!"), "*******!");
    }

    #[test]
    fn words_sees_through_letters_written_more_than_once() {
        assert_eq!(mask("fuuuck, FUUUUCK"), "******, *******");
        assert_eq!(mask("shiiit happens"), "****** happens");
        assert_eq!(mask("kuuurwa"), "*******");
        // A letter written twice, or fewer times than the listed word has it, is another word.
        assert_eq!(mask("slutt, kunna, mosse"), "slutt, kunna, mosse");
        assert_eq!(mask("as good as it gets"), "as good as it gets");
        assert_eq!(mask("asshole, asssshole"), "*******, *********");
    }

    /// Every word of Bragd's own texts in every language: what its translators wrote, so
    /// everyday words of each language Bragd speaks.
    fn translated_words() -> Vec<(String, String)> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bragd-core/locales");
        let mut out = vec![];
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            let Some(locale) = path.file_name().unwrap().to_str().unwrap().strip_suffix(".json").map(str::to_string) else { continue };
            let mut texts = vec![serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap()).unwrap()];
            while let Some(v) = texts.pop() {
                match v {
                    serde_json::Value::String(text) => out.extend(text.split(|c| !in_word(c)).filter(|w| !w.is_empty()).map(|w| (locale.clone(), w.to_string()))),
                    serde_json::Value::Object(m) => texts.extend(m.into_iter().map(|(_, v)| v)),
                    serde_json::Value::Array(a) => texts.extend(a),
                    _ => {}
                }
            }
        }
        out
    }

    #[test]
    fn words_folding_repeated_letters_masks_no_word_of_bragds_own_texts() {
        let words = translated_words();
        assert!(words.len() > 100_000, "the texts were read: {}", words.len());
        let mut caught: Vec<_> = words
            .iter()
            .filter(|(_, w)| {
                let s: String = fold(&w.chars().collect::<Vec<_>>()).into_iter().map(|(c, _)| c).collect();
                !WORDS.whole.contains(&s) && stretched(&s)
            })
            .map(|(l, w)| format!("{l}: {w}"))
            .collect();
        caught.sort();
        caught.dedup();
        assert!(caught.is_empty(), "everyday words caught only by the folding: {caught:?}");
    }

    #[test]
    fn words_no_list_masks_a_word_of_bragds_own_texts() {
        let mut caught: Vec<_> = translated_words()
            .into_iter()
            .filter(|(_, w)| {
                let s: String = fold(&w.chars().collect::<Vec<_>>()).into_iter().map(|(c, _)| c).collect();
                WORDS.whole.contains(&s)
            })
            .map(|(l, w)| format!("{l}: {w}"))
            .collect();
        caught.sort();
        caught.dedup();
        assert!(caught.is_empty(), "everyday words of Bragd's own texts on a list: {caught:?}");
    }

    #[test]
    fn words_leaves_moves_scores_and_numbers_alone() {
        let game = "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O, 1-0, 1500, 5:30";
        assert_eq!(mask(game), game);
    }

    #[test]
    fn words_masks_every_language_but_not_everyday_words_of_another() {
        assert_eq!(mask("vaffanculo, kurwa, vittu"), "**********, *****, *****");
        // Words that are rude in one language and everyday in another stay.
        let everyday = "bitte, con el negro, la regina, les negres, sex brikker, dicke Luft, \
                        désolé du retard, mutta, fick, perse";
        assert_eq!(mask(everyday), everyday);
    }

    #[test]
    fn words_masks_the_languages_listed_from_toxicity_200() {
        assert_eq!(mask("malparit, γαμώτο, sitapea, putakume"), "********, ******, *******, ********");
        assert_eq!(mask("זונה, քունեմ, ყლე, šūdas, pizģec, хуйня"), "****, ******, ***, *****, ******, *****");
        // Everyday words of another of Bragd's languages stay, though the source lists hold them.
        let everyday = "Kekse kauen, ja hoor, in situ, bla bla, et sitat, lita på, tussi, keppi, lohi, munn, \
                        el piso, la folla, el pito, el potro, dios, el gimn, гімну, зелений, zilā";
        assert_eq!(mask(everyday), everyday);
    }

    #[test]
    fn words_every_language_bragd_ships_has_a_list() {
        let locales = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../bragd-core/locales")).unwrap();
        for name in locales.map(|e| e.unwrap().file_name().into_string().unwrap()) {
            let Some(locale) = name.strip_suffix(".json") else { continue };
            let lang = locale.split('-').next().unwrap();
            let lang = if matches!(lang, "nb" | "nn") { "no" } else { lang };
            assert!(LISTS.iter().any(|(l, _)| *l == lang), "no list for {lang}");
        }
    }

    #[test]
    fn words_finds_a_word_inside_a_run_of_han_or_hangul() {
        assert_eq!(mask("你他妈的"), "你***");
        assert_eq!(mask("이 씨발놈아"), "이 ***아");
        // A run without a listed word is left as it is: 妈妈的 is "mum's", not 他妈的.
        assert_eq!(mask("我妈妈的书, 可能性"), "我妈妈的书, 可能性");
    }

    #[test]
    fn words_leaves_a_listed_word_inside_an_innocent_compound_alone() {
        // Pachinko, "birthday, your mum..." and "complex kinds".
        for line in ["ぱちんこに行く", "生日你妈妈送的", "复杂种类"] {
            assert_eq!(mask(line), line);
        }
        assert_eq!(mask("ちんこ"), "***");
        assert_eq!(mask("日你妈"), "***");
        assert_eq!(mask("杂种"), "**");
        assert_eq!(mask("你这个杂种"), "你这个**");
    }

    #[test]
    fn words_every_list_is_one_word_a_line_for_a_language_bragd_ships() {
        let locales = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../bragd-core/locales"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect::<Vec<_>>();
        for (lang, list) in LISTS {
            // Norwegian's list serves both nb and nn.
            let lang = if *lang == "no" { "nb" } else { lang };
            assert!(locales.iter().any(|l| l.split(['-', '.']).next() == Some(lang)), "{lang}");
            for word in entries(list) {
                assert!(word.chars().all(in_word) && word == word.to_lowercase(), "{lang}: {word:?}");
            }
        }
    }
}
