//! Words in running text: where each is, and the keys it is known by.

use cefr::tags::ABBREVIATION_MAPPING;

/// A word's place in its text, in characters, end exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(self) -> bool {
        self.len() == 0
    }
}

/// No dataset word is longer; a longer run is never looked up.
pub const MAX_WORD_CHARS: usize = 32;

fn joiner(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}' | '-')
}

/// A letter a word may be spelled with: Latin, accents and all, so `café`
/// and `Küçük` stay whole; another script's letters end a word.
fn letter(c: char) -> bool {
    c.is_alphabetic() && (c.is_ascii() || ('\u{C0}'..='\u{24F}').contains(&c))
}

/// Runs of Latin letters, accents and all; an apostrophe or hyphen joins two.
pub fn tokenize(text: &str) -> Vec<Span> {
    tokenize_chars(&text.chars().collect::<Vec<char>>())
}

/// As [`tokenize`], over characters a caller already holds.
pub fn tokenize_chars(chars: &[char]) -> Vec<Span> {
    let letter = |i: usize| chars.get(i).copied().is_some_and(letter);
    let mut spans = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !letter(i) {
            i += 1;
            continue;
        }
        let start = i;
        let mut j = i + 1;
        while j < chars.len() {
            let joins = chars.get(j).copied().is_some_and(joiner) && letter(j + 1);
            if !letter(j) && !joins {
                break;
            }
            j += 1;
        }
        spans.push(Span { start, end: j });
        i = j;
    }
    spans
}

/// Everyday English words; another language's prose shares few of them.
/// One-letter words are left out: `a`, `i` are articles and pronouns in
/// other languages too, Hungarian's `a` among them.
const EVERYDAY: [&str; 58] = [
    "about", "after", "all", "and", "are", "as", "at", "be", "been", "but", "by", "can", "could",
    "did", "do", "for", "from", "had", "has", "have", "he", "her", "his", "how", "if", "in", "is",
    "it", "its", "my", "not", "of", "on", "or", "our", "she", "so", "than", "that", "the", "their",
    "them", "then", "there", "they", "this", "to", "was", "were", "what", "when", "which", "who",
    "will", "with", "would", "you", "your",
];

/// Whether `chars` read as English: enough of its words are everyday ones.
/// Too short to tell, a page counts as English, as one that says nothing does.
pub fn english(chars: &[char]) -> bool {
    const SHORT: usize = 8;
    let spans = tokenize_chars(chars);
    if spans.len() < SHORT {
        return true;
    }
    let word = |s: &Span| -> String {
        let mut word = chars
            .get(s.start..s.end)
            .unwrap_or_default()
            .iter()
            .copied();
        normalize_chars(&mut word)
    };
    let hits = (spans.iter())
        .filter(|s| EVERYDAY.contains(&word(s).as_str()))
        .count();
    hits * 8 >= spans.len()
}

/// The key a word is stored under: lower case, one apostrophe.
pub fn normalize(word: &str) -> String {
    normalize_chars(word.chars())
}

/// As [`normalize`], straight from characters.
pub fn normalize_chars(word: impl IntoIterator<Item = char>) -> String {
    (word.into_iter())
        .map(|c| if c == '\u{2019}' { '\'' } else { c })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Every key that may make `word` hard: itself, a contraction's base,
/// and a compound's parts.
pub fn candidates(word: &str) -> Vec<String> {
    keys(normalize(word))
}

/// The keys of a word already normalized as `key`.
pub(crate) fn keys(key: String) -> Vec<String> {
    let mut out = vec![key.clone()];
    let base = ABBREVIATION_MAPPING
        .iter()
        .find(|(suffix, _)| key.ends_with(suffix));
    if let Some((_, base)) = base {
        out.push((*base).to_owned());
    }
    if key.contains('-') {
        let parts = key.split('-').filter(|p| p.chars().any(letter));
        for part in parts {
            if !out.iter().any(|k| k == part) {
                out.push(part.to_owned());
            }
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let spans = tokenize(text);
        spans
            .iter()
            .map(|s| chars[s.start..s.end].iter().collect())
            .collect()
    }

    #[test]
    fn prose_splits_into_words_in_order() {
        let got = words("The palimpsest was scraped clean.");
        assert_eq!(got, ["The", "palimpsest", "was", "scraped", "clean"]);
    }

    #[test]
    fn apostrophes_and_hyphens_join_only_between_letters() {
        assert_eq!(words("don't stop"), ["don't", "stop"]);
        assert_eq!(words("it’s fine"), ["it’s", "fine"]);
        assert_eq!(words("the 'quoted' word"), ["the", "quoted", "word"]);
        assert_eq!(words("a well-known fact"), ["a", "well-known", "fact"]);
        assert_eq!(words("a -- b state- -start"), ["a", "b", "state", "start"]);
    }

    #[test]
    fn other_letters_digits_and_marks_end_a_word() {
        assert_eq!(
            words("café 16 horses x86_chip"),
            ["café", "horses", "x", "chip"]
        );
        // An accented word is one word, not fragments to match English with.
        assert_eq!(words("Küçük şeyler ışık"), ["Küçük", "şeyler", "ışık"]);
        // Another script's letters never make a word to look up.
        for other in [
            "中文",
            "Привет мир",
            "Καλημέρα",
            "नमस्ते",
            "สวัสดี",
            "안녕하세요",
            "مرحبا",
        ] {
            assert!(tokenize(other).is_empty(), "{other}");
        }
        // Spans count characters, not bytes.
        assert_eq!(tokenize("\u{1F600} sea"), [Span { start: 2, end: 5 }]);
    }

    #[test]
    fn everyday_words_tell_english_from_another_language() {
        let says = |t: &str| english(&t.chars().collect::<Vec<char>>());
        assert!(says(
            "The keeper climbed the stairs with a lamp in one hand and a book in the other."
        ));
        assert!(!says(
            "Küçük bir kasabanın deniz kenarında, yıllardır kimsenin uğramadığı eski bir fener vardı ve her akşam bekçi demir merdivenlerden yukarı çıkardı."
        ));
        // Too little to tell counts as English.
        assert!(says("Yes."));
    }

    #[test]
    fn no_latin_language_but_english_reads_as_english() {
        let says = |t: &str| english(&t.chars().collect::<Vec<char>>());
        let cases = [
            (
                "Turkish",
                "Küçük bir kasabanın deniz kenarında, yıllardır kimsenin uğramadığı eski bir fener vardı ve her akşam bekçi demir merdivenlerden yukarı çıkardı.",
            ),
            (
                "German",
                "Der alte Leuchtturm stand am Rand des Hafens und seine weiße Farbe blätterte in langen Locken ab, die der salzige Wind über vierzig Winter gelockert hatte.",
            ),
            (
                "French",
                "Le vieux phare se dressait au bord du port, sa peinture blanche s'écaillant en longues boucles que le vent salé avait détachées en quarante hivers.",
            ),
            (
                "Spanish",
                "El viejo faro se alzaba en el borde del puerto, su pintura blanca desconchándose en largos rizos que el viento salado había soltado durante cuarenta inviernos.",
            ),
            (
                "Italian",
                "Il vecchio faro si trovava sul bordo del porto, la sua vernice bianca che si staccava in lunghi riccioli che il vento salato aveva sciolto in quaranta inverni.",
            ),
            (
                "Portuguese",
                "O velho farol ficava na beira do porto, sua tinta branca descascando em longos cachos que o vento salgado tinha soltado durante quarenta invernos.",
            ),
            (
                "Dutch",
                "De oude vuurtoren stond aan de rand van de haven, zijn witte verf bladderde af in lange krullen die de zoute wind in veertig winters had losgewerkt.",
            ),
            (
                "Polish",
                "Stara latarnia stała na skraju portu, a jej biała farba łuszczyła się w długich lokach, które słony wiatr poluzował przez czterdzieści zim.",
            ),
            (
                "Czech",
                "Stará maják stál na okraji přístavu a jeho bílá barva se loupla v dlouhých kadeřích, které slaný vítr uvolnil během čtyřiceti zim.",
            ),
            (
                "Danish",
                "Det gamle fyrtårn stod i kanten af havnen, og den hvide maling skallede af i lange krøller, som den salte vind havde løsnet gennem fyrre vintre.",
            ),
            (
                "Swedish",
                "Den gamla fyren stod vid kanten av hamnen och den vita färgen flagnade i långa lockar som den salta vinden hade lossat under fyrtio vintrar.",
            ),
            (
                "Norwegian",
                "Det gamle fyrtårnet sto i kanten av havnen, og den hvite malingen flasset av i lange krøller som den salte vinden hadde løsnet gjennom førti vintre.",
            ),
            (
                "Romanian",
                "Vechiul far stătea la marginea portului, iar vopseaua lui albă se desprindea în bucle lungi pe care vântul sărat le slăbise de-a lungul a patruzeci de ierni.",
            ),
            (
                "Hungarian",
                "A régi világítótorony a kikötő szélén állt, és fehér festéke hosszú fürtökben mállott le, amelyeket a sós szél negyven tél alatt lazított meg.",
            ),
            (
                "Finnish",
                "Vanha majakka seisoi sataman reunalla ja sen valkoinen maali hilseili pitkinä kiharoina, jotka suolainen tuuli oli löysännyt neljänkymmenen talven aikana.",
            ),
            (
                "Indonesian",
                "Mercusuar tua itu berdiri di tepi pelabuhan, cat putihnya mengelupas dalam ikal panjang yang telah dilonggarkan angin asin selama empat puluh musim dingin.",
            ),
            (
                "Malay",
                "Rumah api lama itu berdiri di tepi pelabuhan, cat putihnya menggeletek dalam ikal panjang yang telah dilonggarkan angin masin selama empat puluh musim sejuk.",
            ),
            (
                "Vietnamese",
                "Ngọn hải đăng cũ đứng ở rìa bến cảng, lớp sơn trắng của nó bong ra thành những lọn dài mà gió mặn đã làm lỏng trong bốn mươi mùa đông.",
            ),
            (
                "Filipino",
                "Ang lumang parola ay nakatayo sa gilid ng daungan, ang puting pintura nito ay natutuklap sa mahahabang kulot na niluwagan ng maalat na hangin sa loob ng apatnapung taglamig.",
            ),
            (
                "Afrikaans",
                "Die ou vuurtoring het aan die rand van die hawe gestaan, en sy wit verf het in lang krulle afgeblaar wat die sout wind oor veertig winters losgewerk het.",
            ),
            (
                "Swahili",
                "Mnara wa taa wa zamani ulisimama kando ya bandari, rangi yake nyeupe ikibanduka katika mikunjo mirefu ambayo upepo wenye chumvi ulilegeza kwa muda wa majira ya baridi arobaini.",
            ),
            (
                "Catalan",
                "El vell far s'alçava a la vora del port, la seva pintura blanca s'esmicolava en llargs rínxols que el vent salat havia afluixat durant quaranta hiverns.",
            ),
            (
                "Croatian",
                "Stari svjetionik stajao je na rubu luke, a njegova bijela boja ljuštila se u dugim uvojcima koje je slani vjetar olabavio tijekom četrdeset zima.",
            ),
            (
                "Estonian",
                "Vana tuletorn seisis sadama serval ja selle valge värv koorus pikkadesse lokkidesse, mille soolane tuul oli neljakümne talve jooksul lahti lasknud.",
            ),
            (
                "Welsh",
                "Roedd yr hen oleudy yn sefyll ar ymyl y porthladd, a'i baent gwyn yn plisgo'n hir grwyn yr oedd y gwynt hallt wedi'u llacio dros ddeugain gaeaf.",
            ),
        ];
        for (language, text) in cases {
            assert!(!says(text), "{language} read as English");
        }
    }

    #[test]
    fn english_still_reads_as_english() {
        let says = |t: &str| english(&t.chars().collect::<Vec<char>>());
        for text in [
            "The keeper climbed the iron stairs with a lamp in one hand and a book in the other.",
            "\"Yes,\" he said. \"No, not tonight.\" She put the lamp down and went out.",
            "Delete the row, then run the migration again and check that the table is empty.",
            "Jojen, Meera, Bran, Hodor and Summer went north along the wall.",
            "It was, in the end, a quiet book about the sea and the people who live beside it.",
        ] {
            assert!(says(text), "{text} not read as English");
        }
    }

    #[test]
    fn a_word_is_known_by_its_base_and_parts_too() {
        assert_eq!(candidates("Palimpsest"), ["palimpsest"]);
        assert_eq!(candidates("Don’t"), ["don't", "not"]);
        assert_eq!(candidates("well-known"), ["well-known", "well", "known"]);
        assert_eq!(candidates("so-so"), ["so-so", "so"]);
    }
}
