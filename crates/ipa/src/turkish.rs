//! Turkish: spelling to sounds, the vowel after the consonant, and stress.

use crate::letters::{letters, number};
use crate::text::{Piece, Token};
use crate::{Part, Sound, Spoken, Stress};

/// Vowels as written, `â î ô û` included.
const VOWELS: &[char] = &['a', 'e', 'ı', 'i', 'o', 'ö', 'u', 'ü', 'â', 'î', 'ô', 'û'];

/// Vowels said at the back of the mouth.
const BACK: &[char] = &['a', 'ı', 'o', 'u'];

/// Vowels a `g` softens in front of.
const FRONT: &[char] = &['e', 'i', 'ö', 'ü', 'î'];

/// Words said without stress of their own.
const PLAIN: &[&str] = &[
    "ve", "yoksa", "veya", "ama", "ki", "mı", "mi", "mu", "mü", "bu", "şu", "ben", "sen", "o",
    "siz", "biz", "bir", "da", "de", "ta", "te", "ile",
];

/// Suffixes said without stress of their own, longest first.
const LIGHT: &[&str] = &[
    "dırlar",
    "dirler",
    "durlar",
    "dürler",
    "tırlar",
    "tirler",
    "dır",
    "dir",
    "dur",
    "dür",
    "tır",
    "tir",
    "tur",
    "tür",
    "sınız",
    "siniz",
    "sunuz",
    "sünüz",
    "sanız",
    "seniz",
    "mayı",
    "meyi",
    "mayıp",
    "meyip",
    "madan",
    "meden",
    "maksızın",
    "meksizin",
    "sam",
    "sem",
    "sak",
    "sek",
    "san",
    "sen",
    "sa",
    "se",
    "madı",
    "medi",
    "mudu",
    "müdü",
    "ma",
    "me",
    "la",
    "le",
    "ken",
    "yor",
    "ce",
    "çe",
];

/// Words stressed before their last syllable.
const EARLY: &[&str] = &[
    "bizim", "değil", "merhaba", "ankara", "istanbul", "trabzon", "bursa", "konya", "izmir",
];

/// The names of the letters, for a word written without vowels.
const NAMES: &[(char, &str)] = &[
    ('a', "a"),
    ('b', "be"),
    ('c', "ce"),
    ('ç', "çe"),
    ('d', "de"),
    ('e', "e"),
    ('f', "fe"),
    ('g', "ge"),
    ('ğ', "yumuşak ge"),
    ('h', "he"),
    ('ı', "ı"),
    ('i', "i"),
    ('j', "je"),
    ('k', "ke"),
    ('l', "le"),
    ('m', "me"),
    ('n', "ne"),
    ('o', "o"),
    ('ö', "ö"),
    ('p', "pe"),
    ('q', "kü"),
    ('r', "re"),
    ('s', "se"),
    ('ş', "şe"),
    ('t', "te"),
    ('u', "u"),
    ('ü', "ü"),
    ('v', "ve"),
    ('w', "dabılyu"),
    ('x', "iks"),
    ('y', "ye"),
    ('z', "ze"),
];

/// Every word, number and mark in `tokens`, as said.
pub(crate) fn read(tokens: &[Token<'_>]) -> Vec<Spoken> {
    let mut spoken = Vec::new();
    for token in tokens {
        let space = token.space;
        let said: Vec<String> = match token.piece {
            Piece::Mark(mark) => {
                spoken.push(Spoken {
                    part: Part::Mark(mark),
                    space,
                });
                continue;
            }
            Piece::Break => {
                spoken.push(Spoken {
                    part: Part::Break,
                    space,
                });
                continue;
            }
            Piece::Number(text) => number_words(text),
            Piece::Word(text) => spelled(text),
        };
        let paused = tokens
            .iter()
            .skip_while(|t| !std::ptr::eq(*t, token))
            .nth(1)
            .is_some_and(|next| matches!(next.piece, Piece::Mark(mark) if mark != '?'));
        for (i, word) in said.iter().enumerate() {
            spoken.push(Spoken {
                part: Part::Word(word_sounds(word, paused)),
                space: space || i > 0,
            });
        }
    }
    spoken
}

/// A written word as the words said for it.
fn spelled(text: &str) -> Vec<String> {
    let word: String = letters(text).into_iter().filter(|&c| c != '\'').collect();
    if word.chars().any(is_vowel) {
        return vec![word];
    }
    let name = |c: char| NAMES.iter().find(|(l, _)| *l == c).map(|(_, n)| *n);
    let names = word.chars().filter_map(name);
    names
        .flat_map(str::split_whitespace)
        .map(str::to_owned)
        .collect()
}

/// Whether `c` is a vowel, a mark over one included.
fn is_vowel(c: char) -> bool {
    VOWELS.contains(&c)
}

/// The plain letter under a mark over it.
fn base(c: char) -> char {
    match c {
        'â' => 'a',
        'î' => 'i',
        'ô' => 'o',
        'û' => 'u',
        _ => c,
    }
}

/// Whether the letter is a back vowel, its mark read as its letter.
fn back(c: char) -> bool {
    BACK.contains(&base(c))
}

/// How a syllable holds its vowel: whether it ends in a consonant, and the
/// first of them, which decides an `e`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    closed: bool,
    coda: Option<char>,
}

/// The shape of each position, where the position holds a vowel.
fn shape(chars: &[char]) -> Vec<Option<Shape>> {
    let at: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter(|(_, c)| is_vowel(**c))
        .map(|(i, _)| i)
        .collect();
    let mut out = vec![None; chars.len()];
    for (k, &v) in at.iter().enumerate() {
        let end = at.get(k + 1).copied().unwrap_or(chars.len());
        let between: Vec<char> = chars
            .get(v + 1..end)
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|c| !is_vowel(*c))
            .collect();
        // The last consonant between two vowels opens the next syllable.
        let last_vowel = k + 1 == at.len();
        let coda: &[char] = if last_vowel {
            &between
        } else {
            between
                .get(..between.len().saturating_sub(1))
                .unwrap_or_default()
        };
        let closed = !coda.is_empty() || v + 1 == chars.len();
        if let Some(slot) = out.get_mut(v) {
            *slot = Some(Shape {
                closed,
                coda: coda.first().copied(),
            });
        }
    }
    out
}

/// The sound of a vowel, by its syllable and the consonant that closes it.
fn vowel(letter: char, shape: Shape) -> &'static str {
    match (base(letter), shape.closed, shape.coda) {
        ('a', ..) => "a",
        ('e', false, _) => "e",
        ('e', true, Some('l' | 'm' | 'n')) => "æ",
        ('e', true, _) => "ɛ",
        ('ı', ..) => "ɯ",
        ('i', false, _) => "i",
        ('i', true, _) => "ɪ",
        ('o', false, _) => "o",
        ('o', true, _) => "ɔ",
        ('ö', ..) => "œ",
        ('u', false, _) => "u",
        ('u', true, _) => "ʊ",
        ('ü', false, _) => "y",
        ('ü', true, _) => "ø",
        _ => "",
    }
}

/// The same vowel held longer, as a `ğ` between two of them does.
fn lengthened(ipa: &str) -> Option<&'static str> {
    Some(match ipa {
        "a" => "aː",
        "e" => "eː",
        "ɛ" => "ɛː",
        "æ" => "æː",
        "ɯ" => "ɯː",
        "i" => "iː",
        "ɪ" => "ɪː",
        "o" => "oː",
        "ɔ" => "oː",
        "œ" => "œː",
        "u" => "uː",
        "ʊ" => "ʊː",
        "y" => "yː",
        "ø" => "øː",
        _ => return None,
    })
}

/// The consonant's sound, where the letter is one.
fn consonant(c: char) -> Option<&'static str> {
    Some(match c {
        'b' => "b",
        'c' => "d^ʒ",
        'ç' => "t^ʃ",
        'd' => "d",
        'f' => "f",
        'h' => "h",
        'j' => "ʒ",
        'k' => "k",
        'm' => "m",
        'n' => "n",
        'p' => "p",
        'q' => "k",
        's' => "s",
        'ş' => "ʃ",
        't' => "t",
        'v' => "v",
        'w' => "w",
        'y' => "j",
        'z' => "z",
        _ => return None,
    })
}

/// A sound and where in the word it came from.
struct Said {
    sound: Sound,
    at: usize,
}

/// The sounds of one word, before a stress is put on one of them.
fn sounds(chars: &[char]) -> Vec<Said> {
    let shape = shape(chars);
    let mut out: Vec<Said> = Vec::new();
    let mut vowel_before: Option<char> = None;
    let mut skip = false;
    for (at, &letter) in chars.iter().enumerate() {
        if std::mem::take(&mut skip) {
            continue;
        }
        let next = chars.get(at + 1).copied();
        let prev = at
            .checked_sub(1)
            .and_then(|before| chars.get(before))
            .copied();
        let sound = if is_vowel(letter) {
            vowel_before = Some(letter);
            Sound::vowel(vowel(
                letter,
                shape.get(at).copied().flatten().unwrap_or(Shape {
                    closed: true,
                    coda: None,
                }),
            ))
        } else if letter == 'ğ' {
            match vowel_before.map(base) {
                Some('e' | 'i') => Sound::consonant("j"),
                _ => {
                    let held = out.last().and_then(|s| lengthened(s.sound.ipa));
                    if let (Some(held), Some(last)) = (held, out.last_mut()) {
                        last.sound.ipa = held;
                        skip =
                            next.is_some_and(|n| vowel_before.is_some_and(|v| base(n) == base(v)));
                    }
                    continue;
                }
            }
        } else if letter == 'l' {
            let opens = next.is_some_and(|n| is_vowel(n) && back(n));
            let closes = next.is_none_or(|n| !is_vowel(n)) && vowel_before.is_some_and(back);
            Sound::consonant(if opens || closes { "ɫ" } else { "l" })
        } else if letter == 'r' {
            let beside = prev.is_some_and(|p| is_vowel(p) || p == 'ğ');
            let between = beside && next.is_some_and(is_vowel);
            Sound::consonant(if between { "ɾ" } else { "r" })
        } else if letter == 'g' {
            let soft = at == 0 && next.is_some_and(|n| FRONT.contains(&n));
            Sound::consonant(if soft { "ɟ" } else { "ɡ" })
        } else if letter == 'x' {
            Sound::consonant("ks")
        } else {
            match consonant(letter) {
                Some(ipa) => Sound::consonant(ipa),
                None => continue,
            }
        };
        out.push(Said { sound, at });
    }
    out
}

/// Where a suffix said without stress begins, if the word ends with one.
fn suffix_cut(word: &str) -> Option<usize> {
    let letters = word.chars().count();
    LIGHT.iter().find_map(|suffix| {
        let len = suffix.chars().count();
        if word.ends_with(suffix) && letters > len + 1 {
            Some(letters - len)
        } else {
            None
        }
    })
}

/// Where the `y` of a `-yor` begins, which is said without stress.
fn yor_cut(chars: &[char]) -> Option<usize> {
    (1..chars.len()).find(|&at| {
        let rest: String = chars.get(at..).unwrap_or_default().iter().collect();
        rest.starts_with("yor")
    })
}

/// The last vowel before `cut`.
fn before(spots: &[usize], said: &[Said], cut: usize) -> Option<usize> {
    spots
        .iter()
        .copied()
        .take_while(|&spot| said.get(spot).is_some_and(|s| s.at < cut))
        .last()
}

/// One primary stress: the last vowel, unless a suffix holds it back.
fn stress(chars: &[char], said: &mut [Said], paused: bool) {
    let word: String = chars.iter().collect();
    let spots: Vec<usize> = said
        .iter()
        .enumerate()
        .filter(|(_, s)| s.sound.vowel)
        .map(|(i, _)| i)
        .collect();
    let Some(&last) = spots.last() else {
        return;
    };
    if PLAIN.contains(&word.as_str()) {
        if paused {
            if let Some(sound) = said.get_mut(spots.first().copied().unwrap_or(last)) {
                sound.sound.stress = Stress::Primary;
            }
            return;
        }
        let first = spots.first().copied();
        if spots.len() > 1
            && let Some(sound) = first.and_then(|at| said.get_mut(at))
        {
            sound.sound.stress = Stress::Secondary;
        }
        return;
    }
    let pick = if EARLY.contains(&word.as_str()) {
        spots.first().copied().unwrap_or(last)
    } else if let Some(cut) = yor_cut(chars) {
        before(&spots, said, cut).unwrap_or(last)
    } else {
        suffix_cut(&word)
            .and_then(|cut| before(&spots, said, cut))
            .unwrap_or(last)
    };
    if let Some(sound) = said.get_mut(pick) {
        sound.sound.stress = Stress::Primary;
    }
}

/// A word's sounds, with one stress on them; `paused` lifts a plain word's.
fn word_sounds(word: &str, paused: bool) -> Vec<Sound> {
    let chars = letters(word);
    let mut out = Vec::new();
    for part in chars.split(|&c| c == '\'') {
        if part.is_empty() {
            continue;
        }
        let mut said = sounds(part);
        stress(part, &mut said, paused);
        out.extend(said.into_iter().map(|s| s.sound));
    }
    out
}

/// `text` read as a number in words; a comma reads as `virgül`.
fn number_words(text: &str) -> Vec<String> {
    let written = number(text);
    let mut words = match written.whole {
        Some(n) => cardinal(n),
        None => digits(text.split([',', '.']).next().unwrap_or_default()),
    };
    if let Some(fraction) = written.fraction {
        words.push("virgül".into());
        words.extend(digits(fraction));
    }
    words
}

/// Each digit of `text` as its own word.
fn digits(text: &str) -> Vec<String> {
    let digit = |b: u8| pick(&ONES, u64::from(b.saturating_sub(b'0'))).to_owned();
    text.bytes().filter(u8::is_ascii_digit).map(digit).collect()
}

fn pick(words: &'static [&'static str], n: u64) -> &'static str {
    let at = usize::try_from(n).unwrap_or_default();
    words.get(at).copied().unwrap_or_default()
}

const ONES: [&str; 10] = [
    "sıfır", "bir", "iki", "üç", "dört", "beş", "altı", "yedi", "sekiz", "dokuz",
];

const TENS: [&str; 10] = [
    "", "on", "yirmi", "otuz", "kırk", "elli", "altmış", "yetmiş", "seksen", "doksan",
];

/// `n` in words, below a million million.
fn cardinal(n: u64) -> Vec<String> {
    if n == 0 {
        return vec![ONES.first().copied().unwrap_or_default().to_owned()];
    }
    let mut words = Vec::new();
    let scales = [
        (1_000_000_000u64, "milyar"),
        (1_000_000, "milyon"),
        (1_000, "bin"),
    ];
    let mut rest = n;
    for (scale, name) in scales {
        let part = rest / scale;
        rest %= scale;
        if part == 0 {
            continue;
        }
        // A thousand is `bin`, never `bir bin`.
        if !(scale == 1_000 && part == 1) {
            words.extend(under_thousand(part));
        }
        words.push(name.to_owned());
    }
    words.extend(under_thousand(rest));
    words
}

/// `n` below a thousand.
fn under_thousand(n: u64) -> Vec<String> {
    let mut words = Vec::new();
    match n / 100 {
        0 => {}
        1 => words.push("yüz".to_owned()),
        h => {
            words.push(pick(&ONES, h).to_owned());
            words.push("yüz".to_owned());
        }
    }
    match (n % 100) / 10 {
        0 => {}
        t => words.push(pick(&TENS, t).to_owned()),
    }
    match n % 10 {
        0 => {}
        o => words.push(pick(&ONES, o).to_owned()),
    }
    words
}
