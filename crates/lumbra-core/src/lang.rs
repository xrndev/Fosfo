//! Languages of a source from its name. Castilian and Latin American are different languages.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Lang {
    /// Spanish from Spain.
    Castellano,
    /// Spanish from Latin America.
    Latino,
    /// It says "Spanish" without stating the variant.
    EspanolSinConfirmar,
    English,
    Portuguese,
    Brazilian,
    French,
    Italian,
    German,
    Japanese,
    Korean,
    Chinese,
    Russian,
    Hindi,
    Arabic,
    Turkish,
    Polish,
    Dutch,
    Swedish,
    Danish,
    Norwegian,
    Finnish,
    Icelandic,
    Greek,
    Czech,
    Slovak,
    Hungarian,
    Romanian,
    Bulgarian,
    Croatian,
    Serbian,
    Slovenian,
    Bosnian,
    Macedonian,
    Albanian,
    Ukrainian,
    Lithuanian,
    Latvian,
    Estonian,
    Hebrew,
    Persian,
    Thai,
    Vietnamese,
    Indonesian,
    Malay,
    Filipino,
    Tamil,
    Telugu,
    Malayalam,
    Kannada,
    Bengali,
    Marathi,
    Punjabi,
    Urdu,
    Catalan,
    Basque,
    Galician,
    /// "Multi" or "Dual" without further detail.
    Multi,
}

/// What identifies each language. `words` and `upper` have no accents, as `fold` leaves them.
struct Info {
    lang: Lang,
    label: &'static str,
    /// Name in its own language.
    name: &'static str,
    /// Codes of the tracks.
    iso: &'static [&'static str],
    /// Words that name it in a source.
    words: &'static [&'static str],
    /// Abbreviations that are only valid in capitals: in lower case they would be something else.
    upper: &'static [&'static str],
    flags: &'static [&'static str],
}
const TABLE: &[Info] = &[
    Info { lang: Lang::Castellano, label: "ES", name: "Castellano", iso: &[], words: &[], upper: &[], flags: &[] },
    Info { lang: Lang::Latino, label: "LAT", name: "Latino", iso: &[], words: &[], upper: &[], flags: &[] },
    Info { lang: Lang::EspanolSinConfirmar, label: "ES?", name: "Español", iso: &[], words: &[], upper: &[], flags: &[] },
    Info { lang: Lang::English, label: "EN", name: "English", iso: &["en", "eng"], words: &[], upper: &[], flags: &["gb", "us", "au", "ie", "nz"] },
    Info { lang: Lang::Portuguese, label: "PT", name: "Português", iso: &["pt", "por"], words: &[], upper: &[], flags: &["pt"] },
    Info { lang: Lang::Brazilian, label: "PT-BR", name: "Português (Brasil)", iso: &["pob", "pb"], words: &[], upper: &[], flags: &["br"] },
    Info { lang: Lang::French, label: "FR", name: "Français", iso: &["fr", "fra", "fre"], words: &[], upper: &[], flags: &["fr"] },
    Info { lang: Lang::Italian, label: "IT", name: "Italiano", iso: &["it", "ita"], words: &[], upper: &[], flags: &["it"] },
    Info { lang: Lang::German, label: "DE", name: "Deutsch", iso: &["de", "deu", "ger"], words: &[], upper: &[], flags: &["de", "at"] },
    Info { lang: Lang::Japanese, label: "JA", name: "日本語", iso: &["ja", "jpn", "jp"], words: &["日本語"], upper: &[], flags: &["jp"] },
    Info { lang: Lang::Korean, label: "KO", name: "한국어", iso: &["ko", "kor"], words: &["한국어"], upper: &[], flags: &["kr"] },
    Info { lang: Lang::Chinese, label: "ZH", name: "中文", iso: &["zh", "zho", "chi", "zht", "zhe", "cht", "chs", "yue", "cmn"], words: &["中文", "国语", "粤语", "cantonese"], upper: &[], flags: &["cn", "tw", "hk"] },
    Info { lang: Lang::Russian, label: "RU", name: "Русский", iso: &["ru", "rus"], words: &["русскии", "русский"], upper: &[], flags: &["ru"] },
    Info { lang: Lang::Hindi, label: "HI", name: "हिन्दी", iso: &["hi", "hin"], words: &[], upper: &[], flags: &["in"] },
    Info { lang: Lang::Arabic, label: "AR", name: "العربية", iso: &["ar", "ara"], words: &["arabic", "العربية"], upper: &["ARA"], flags: &["sa", "ae", "eg", "ma", "iq"] },
    Info { lang: Lang::Turkish, label: "TR", name: "Türkçe", iso: &["tr", "tur"], words: &["turkish", "turkce", "dublaj"], upper: &["TR", "TUR"], flags: &["tr"] },
    Info { lang: Lang::Polish, label: "PL", name: "Polski", iso: &["pl", "pol"], words: &["polish", "polski", "lektor", "pldub"], upper: &["PL"], flags: &["pl"] },
    Info { lang: Lang::Dutch, label: "NL", name: "Nederlands", iso: &["nl", "nld", "dut"], words: &["dutch", "nederlands", "vlaams", "flemish"], upper: &["NL"], flags: &["nl"] },
    Info { lang: Lang::Swedish, label: "SV", name: "Svenska", iso: &["sv", "swe"], words: &["swedish", "svenska"], upper: &["SWE"], flags: &["se"] },
    Info { lang: Lang::Danish, label: "DA", name: "Dansk", iso: &["da", "dan"], words: &["danish", "dansk"], upper: &[], flags: &["dk"] },
    Info { lang: Lang::Norwegian, label: "NO", name: "Norsk", iso: &["no", "nor", "nb", "nob", "nn", "nno"], words: &["norwegian", "norsk"], upper: &[], flags: &["no"] },
    Info { lang: Lang::Finnish, label: "FI", name: "Suomi", iso: &["fi", "fin"], words: &["finnish", "suomi"], upper: &[], flags: &["fi"] },
    Info { lang: Lang::Icelandic, label: "IS", name: "Íslenska", iso: &["is", "isl", "ice"], words: &["icelandic", "islenska"], upper: &[], flags: &["is"] },
    Info { lang: Lang::Greek, label: "EL", name: "Ελληνικά", iso: &["el", "ell", "gre", "gr"], words: &["greek", "ελληνικα", "ελληνικά"], upper: &[], flags: &["gr", "cy"] },
    Info { lang: Lang::Czech, label: "CS", name: "Čeština", iso: &["cs", "ces", "cze", "cz"], words: &["czech", "cestina", "cesky"], upper: &["CZ", "CZE"], flags: &["cz"] },
    Info { lang: Lang::Slovak, label: "SK", name: "Slovenčina", iso: &["sk", "slk", "slo"], words: &["slovak", "slovencina", "slovensky"], upper: &["SK"], flags: &["sk"] },
    Info { lang: Lang::Hungarian, label: "HU", name: "Magyar", iso: &["hu", "hun"], words: &["hungarian", "magyar"], upper: &["HUN"], flags: &["hu"] },
    Info { lang: Lang::Romanian, label: "RO", name: "Română", iso: &["ro", "ron", "rum", "mo"], words: &["romanian", "romana"], upper: &[], flags: &["ro", "md"] },
    Info { lang: Lang::Bulgarian, label: "BG", name: "Български", iso: &["bg", "bul"], words: &["bulgarian", "български"], upper: &[], flags: &["bg"] },
    Info { lang: Lang::Croatian, label: "HR", name: "Hrvatski", iso: &["hr", "hrv"], words: &["croatian", "hrvatski"], upper: &[], flags: &["hr"] },
    Info { lang: Lang::Serbian, label: "SR", name: "Srpski", iso: &["sr", "srp", "scc"], words: &["serbian", "srpski", "српски"], upper: &[], flags: &["rs"] },
    Info { lang: Lang::Slovenian, label: "SL", name: "Slovenščina", iso: &["sl", "slv"], words: &["slovenian", "slovenscina"], upper: &[], flags: &["si"] },
    Info { lang: Lang::Bosnian, label: "BS", name: "Bosanski", iso: &["bs", "bos"], words: &["bosnian", "bosanski"], upper: &[], flags: &["ba"] },
    Info { lang: Lang::Macedonian, label: "MK", name: "Македонски", iso: &["mk", "mkd", "mac"], words: &["macedonian", "македонски"], upper: &[], flags: &["mk"] },
    Info { lang: Lang::Albanian, label: "SQ", name: "Shqip", iso: &["sq", "sqi", "alb"], words: &["albanian", "shqip"], upper: &[], flags: &["al"] },
    Info { lang: Lang::Ukrainian, label: "UK", name: "Українська", iso: &["uk", "ukr"], words: &["ukrainian", "українська", "украінська"], upper: &["UKR"], flags: &["ua"] },
    Info { lang: Lang::Lithuanian, label: "LT", name: "Lietuvių", iso: &["lt", "lit"], words: &["lithuanian", "lietuviu"], upper: &[], flags: &["lt"] },
    Info { lang: Lang::Latvian, label: "LV", name: "Latviešu", iso: &["lv", "lav"], words: &["latvian", "latviesu"], upper: &[], flags: &["lv"] },
    Info { lang: Lang::Estonian, label: "ET", name: "Eesti", iso: &["et", "est"], words: &["estonian", "eesti"], upper: &[], flags: &["ee"] },
    Info { lang: Lang::Hebrew, label: "HE", name: "עברית", iso: &["he", "heb", "iw"], words: &["hebrew", "עברית"], upper: &["HEB"], flags: &["il"] },
    Info { lang: Lang::Persian, label: "FA", name: "فارسی", iso: &["fa", "fas", "per"], words: &["persian", "farsi", "فارسی"], upper: &[], flags: &["ir"] },
    Info { lang: Lang::Thai, label: "TH", name: "ไทย", iso: &["th", "tha"], words: &["thai", "ไทย"], upper: &[], flags: &["th"] },
    Info { lang: Lang::Vietnamese, label: "VI", name: "Tiếng Việt", iso: &["vi", "vie"], words: &["vietnamese", "vietsub"], upper: &["VIE"], flags: &["vn"] },
    Info { lang: Lang::Indonesian, label: "ID", name: "Bahasa Indonesia", iso: &["id", "ind", "in"], words: &["indonesian"], upper: &[], flags: &["id"] },
    Info { lang: Lang::Malay, label: "MS", name: "Bahasa Melayu", iso: &["ms", "msa", "may"], words: &["malay", "melayu"], upper: &[], flags: &["my"] },
    Info { lang: Lang::Filipino, label: "TL", name: "Filipino", iso: &["tl", "tgl", "fil"], words: &["filipino", "tagalog"], upper: &[], flags: &["ph"] },
    Info { lang: Lang::Tamil, label: "TA", name: "தமிழ்", iso: &["ta", "tam"], words: &["tamil"], upper: &["TAM"], flags: &[] },
    Info { lang: Lang::Telugu, label: "TE", name: "తెలుగు", iso: &["te", "tel"], words: &["telugu"], upper: &["TEL"], flags: &[] },
    Info { lang: Lang::Malayalam, label: "ML", name: "മലയാളം", iso: &["ml", "mal"], words: &["malayalam"], upper: &[], flags: &[] },
    Info { lang: Lang::Kannada, label: "KN", name: "ಕನ್ನಡ", iso: &["kn", "kan"], words: &["kannada"], upper: &[], flags: &[] },
    Info { lang: Lang::Bengali, label: "BN", name: "বাংলা", iso: &["bn", "ben"], words: &["bengali", "bangla"], upper: &[], flags: &["bd"] },
    Info { lang: Lang::Marathi, label: "MR", name: "मराठी", iso: &["mr", "mar"], words: &["marathi"], upper: &[], flags: &[] },
    Info { lang: Lang::Punjabi, label: "PA", name: "ਪੰਜਾਬੀ", iso: &["pa", "pan"], words: &["punjabi"], upper: &[], flags: &[] },
    Info { lang: Lang::Urdu, label: "UR", name: "اردو", iso: &["ur", "urd"], words: &["urdu"], upper: &[], flags: &["pk"] },
    Info { lang: Lang::Catalan, label: "CA", name: "Català", iso: &["ca", "cat"], words: &["catalan", "catala"], upper: &[], flags: &[] },
    Info { lang: Lang::Basque, label: "EU", name: "Euskara", iso: &["eu", "eus", "baq"], words: &["basque", "euskara"], upper: &[], flags: &[] },
    Info { lang: Lang::Galician, label: "GL", name: "Galego", iso: &["gl", "glg"], words: &["galician", "galego"], upper: &[], flags: &[] },
    Info { lang: Lang::Multi, label: "MULTI", name: "Multi", iso: &[], words: &[], upper: &[], flags: &[] },
];

impl Lang {
    fn info(self) -> &'static Info { TABLE.iter().find(|i| i.lang == self).expect("language without an entry") }
    pub fn label(self) -> &'static str { self.info().label }
    /// Name of the language in that same language.
    pub fn name(self) -> &'static str { self.info().name }
    /// Those that can be chosen in the settings.
    pub fn all() -> impl Iterator<Item = Lang> { TABLE.iter().map(|i| i.lang).filter(|l| !matches!(l, Lang::EspanolSinConfirmar | Lang::Multi)) }
    /// Language of a two or three letter ISO code. Spanish is left out: its variant needs more data.
    pub fn from_iso(code: &str) -> Option<Lang> { TABLE.iter().find(|i| i.iso.contains(&code)).map(|i| i.lang) }
    /// It may be the requested language even if the source does not state the variant: "Spanish" for someone who wants
    /// Castilian, or "Portuguese" for someone who wants Brazil's.
    pub fn may_be(self, wanted: Lang) -> bool {
        match self {
            Lang::EspanolSinConfirmar => matches!(wanted, Lang::Castellano | Lang::Latino),
            Lang::Portuguese => wanted == Lang::Brazilian,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Languages {
    pub audio: Vec<Lang>,
    pub subtitles: Vec<Lang>,
}

/// Lower case and without accents.
pub fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'ă' | 'ą' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ě' | 'ę' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ů' | 'ű' | 'ų' => 'u',
        'ñ' | 'ń' | 'ň' => 'n',
        'ç' | 'ć' | 'č' => 'c',
        'ş' | 'ș' | 'ś' | 'š' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        'ğ' => 'g',
        'ı' => 'i',
        'ł' => 'l',
        'ř' => 'r',
        'ť' | 'ț' => 't',
        'ý' => 'y',
        c => c,
    }
}

struct Token {
    text: String,
    /// As it was written: "SPANiSH" is the scene's form for Castilian.
    raw: String,
    upper: bool,
    /// A new section starts: line break, bracket, comma or slash.
    breaks: bool,
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let (mut word, mut raw, mut upper, mut breaks) = (String::new(), String::new(), true, true);
    for ch in text.chars().chain([' ']) {
        if ch.is_alphanumeric() {
            upper &= !ch.is_lowercase();
            word.push(fold(ch));
            raw.push(ch);
            continue;
        }
        if !word.is_empty() {
            out.push(Token { text: std::mem::take(&mut word), raw: std::mem::take(&mut raw), upper, breaks });
            (upper, breaks) = (true, false);
        }
        breaks |= matches!(ch, '\n' | '[' | ']' | '(' | ')' | ',' | '|' | '/' | '+' | ';');
    }
    out
}

/// Countries of the emoji flags in the text, for example `ES` or `MX`.
fn flags(text: &str) -> Vec<[u8; 2]> {
    let letters: Vec<Option<u8>> = text
        .chars()
        .map(|c| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c).then(|| b'A' + (c as u32 - 0x1F1E6) as u8))
        .collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i + 1 < letters.len() {
        if let (Some(a), Some(b)) = (letters[i], letters[i + 1]) {
            out.push([a, b]);
            i += 1;
        }
        i += 1;
    }
    out
}

const LATAM: [&str; 18] = [
    "mx", "ar", "co", "cl", "pe", "ve", "uy", "ec", "bo", "py", "cr", "pa", "do", "gt", "hn", "ni", "sv", "cu",
];

fn from_flag(code: [u8; 2]) -> Option<Lang> {
    let lower = code.map(|b| b.to_ascii_lowercase());
    let code = std::str::from_utf8(&lower).ok()?;
    Some(match code {
        // Add-ons put this flag on any "Spanish", Latin American too.
        "es" => Lang::EspanolSinConfirmar,
        c if LATAM.contains(&c) => Lang::Latino,
        c => TABLE.iter().find(|i| i.flags.contains(&c))?.lang,
    })
}

/// Language of token `i` and how many tokens it takes.
fn from_tokens(t: &[Token], i: usize) -> Option<(Lang, usize)> {
    let word = t[i].text.as_str();
    let next = t.get(i + 1).map_or("", |n| n.text.as_str());
    let one = |l| Some((l, 1));
    match word {
        "es" | "spa" | "esp" | "spanish" | "espanol" => match next {
            "es" | "spain" | "espana" | "castellano" | "castilian" | "european" | "europeo" => Some((Lang::Castellano, 2)),
            "419" | "la" | "latam" | "latino" | "latin" | "lat" | "latinoamericano" | "latinoamerica" => Some((Lang::Latino, 2)),
            n if LATAM.contains(&n) && (word == "es" || word == "spa") => Some((Lang::Latino, 2)),
            // "es" on its own is too ambiguous in a lower-case name.
            _ if word == "es" && !t[i].upper => None,
            _ => one(Lang::EspanolSinConfirmar),
        },
        "castellano" | "castilian" | "espana" => one(Lang::Castellano),
        "european" | "castillan" if next == "spanish" => Some((Lang::Castellano, 2)),
        // "Cast" and "Lat" only count as a label in capitals.
        "cast" if t[i].upper => one(Lang::Castellano),
        "lat" if t[i].upper => one(Lang::Latino),
        "latino" | "latam" | "latinoamericano" | "latinoamerica" => one(Lang::Latino),
        "latin" if matches!(next, "spanish" | "american" | "america" | "espanol") => Some((Lang::Latino, 2)),
        "english" | "eng" | "ingles" => one(Lang::English),
        "en" if t[i].upper => one(Lang::English),
        "pt" | "por" | "portuguese" if next == "br" => Some((Lang::Brazilian, 2)),
        "pt" if next == "pt" => Some((Lang::Portuguese, 2)),
        "ptbr" | "dublado" | "brazilian" => one(Lang::Brazilian),
        "portuguese" | "portugues" => one(Lang::Portuguese),
        "fr" | "vf" if t[i].upper => one(Lang::French),
        "french" | "francais" | "vff" | "vfq" | "truefrench" | "vf2" | "vfi" => one(Lang::French),
        "italian" | "ita" | "italiano" => one(Lang::Italian),
        "german" | "deutsch" | "ger" | "deu" => one(Lang::German),
        "japanese" | "jpn" => one(Lang::Japanese),
        "korean" | "kor" => one(Lang::Korean),
        "chinese" | "mandarin" => one(Lang::Chinese),
        "russian" | "rus" => one(Lang::Russian),
        "hindi" => one(Lang::Hindi),
        "multi" | "dual" if !next.starts_with("sub") => one(Lang::Multi),
        // "CAT" on its own may be a cat: it only counts next to another language.
        "cat" if t[i].upper && ["spa", "esp", "cast", "eng", "lat"].contains(&next) => one(Lang::Catalan),
        _ => TABLE.iter().find(|f| f.words.contains(&word) || t[i].upper && f.upper.iter().any(|u| u.eq_ignore_ascii_case(word))).map(|f| (f.lang, 1)),
    }
}

/// Analyses the name of a source. `title` is the title of the film or series: it is discarded so that
/// "The Spanish Prisoner" or "Latino" do not count as a language.
pub fn detect(text: &str, title: &str) -> Languages {
    let mut t = tokens(text);
    let name: Vec<String> = tokens(title).into_iter().map(|t| t.text).collect();
    if !name.is_empty() {
        let mut i = 0;
        while i + name.len() <= t.len() {
            if t[i..].iter().zip(&name).all(|(a, b)| a.text == *b) {
                // Only the first occurrence on each line: "Latino.2009.Latino" is indeed Latin American.
                t.drain(i..i + name.len());
                while i < t.len() && !t[i].breaks {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
    }

    let (mut audio, mut subs) = (Vec::new(), Vec::new());
    let (mut i, mut in_subs) = (0, false);
    while i < t.len() {
        in_subs &= !t[i].breaks;
        match t[i].text.as_str() {
            "vose" | "subesp" => subs.push(Lang::EspanolSinConfirmar),
            "sublat" => subs.push(Lang::Latino),
            "vostfr" | "subfrench" => subs.push(Lang::French),
            "legendado" => subs.push(Lang::Brazilian),
            "plsub" | "napisy" => subs.push(Lang::Polish),
            "altyazili" | "altyazi" => subs.push(Lang::Turkish),
            "sub" | "subs" | "subtitles" | "subtitulado" | "subtitulos" | "subbed" => in_subs = true,
            "audio" | "dub" | "dubbed" | "audios" => in_subs = false,
            _ => {
                if let Some((lang, used)) = from_tokens(&t, i) {
                    // "Latino Subs": the label may come after the language.
                    let after = t.get(i + used).is_some_and(|n| !n.breaks && matches!(n.text.as_str(), "sub" | "subs" | "subtitles"))
                        // "ENG Subs Latino": "Subs" refers to what comes after it.
                        && !t.get(i + used + 1).is_some_and(|n| !n.breaks && from_tokens(&t, i + used + 1).is_some());
                    if in_subs || after { subs.push(lang) } else { audio.push(lang) }
                    i += used;
                    if after {
                        i += 1;
                    }
                    continue;
                }
            }
        }
        i += 1;
    }

    let flagged: Vec<Lang> = flags(text).into_iter().filter_map(from_flag).collect();
    // Clues in the name settle a bare "Spanish", whether it comes from the text or the flag.
    let clue = clue(&t);
    let clear = |l: Lang| if l == Lang::EspanolSinConfirmar { clue.unwrap_or(l) } else { l };
    let mut audio = tidy(audio.into_iter().map(clear).collect());
    // With both flags there is Latin American and another unspecified Spanish; with only one, whatever the name says takes priority.
    let named = audio.contains(&Lang::Castellano) || audio.contains(&Lang::Latino) && !flagged.contains(&Lang::Latino);
    // India's flag goes with any of its languages.
    let indian = |l: &Lang| matches!(l, Lang::Tamil | Lang::Telugu | Lang::Malayalam | Lang::Kannada | Lang::Bengali | Lang::Marathi | Lang::Punjabi);
    let named_indian = audio.iter().any(indian);
    for l in flagged {
        if named_indian && l == Lang::Hindi { continue }
        if !(named && l == Lang::EspanolSinConfirmar) { audio.push(clear(l)) }
    }
    audio.sort();
    audio.dedup();

    Languages { audio, subtitles: tidy(subs) }
}

/// Variant according to who publishes it and how they write it. It only settles a Spanish already detected without a variant.
fn clue(t: &[Token]) -> Option<Lang> {
    t.iter().enumerate().find_map(|(i, w)| {
        let next = |n: usize| t.get(i + n).map_or("", |n| n.text.as_str());
        match w.text.as_str() {
            // This group writes "Castellano" when there is some; its bare "Spanish" is the Latin American one.
            "ben" if next(1) == "the" && next(2) == "men" => Some(Lang::Latino),
            "btm" if w.upper => Some(Lang::Latino),
            // In the scene, "SPANiSH" is Castilian; Latin American appears as "LATiN".
            "spanish" if w.raw == "SPANiSH" => Some(Lang::Castellano),
            // "[Bluray 1080p][Esp]", the form used by Spanish websites.
            "esp" if w.breaks && w.raw == "Esp" && t.get(i + 1).is_none_or(|n| n.breaks) => Some(Lang::Castellano),
            // A Catalan dub goes with the Castilian one.
            "cat" | "catalan" if w.upper && ["spa", "esp", "cast"].contains(&next(1)) || w.text == "catalan" => Some(Lang::Castellano),
            _ => None,
        }
    })
}

/// Variant of a title's original Spanish according to its countries, as Cinemeta gives them: "Spain, France".
/// With an English-speaking country the Spanish may be a dub, so nothing is deduced.
pub fn native_spanish(countries: &str) -> Option<Lang> {
    const LATIN: [&str; 17] = ["Mexico", "Argentina", "Colombia", "Chile", "Peru", "Venezuela", "Uruguay", "Ecuador", "Bolivia", "Paraguay", "Costa Rica", "Panama", "Dominican Republic", "Guatemala", "Honduras", "Cuba", "Puerto Rico"];
    let list: Vec<&str> = countries.split(',').map(str::trim).collect();
    if list.iter().any(|c| matches!(*c, "United States" | "USA" | "United Kingdom" | "UK" | "Canada" | "Australia" | "Ireland" | "New Zealand")) { return None }
    let first = *list.first()?;
    let (spain, latin) = (list.contains(&"Spain"), list.iter().any(|c| LATIN.contains(c)));
    if first == "Spain" && !latin { Some(Lang::Castellano) } else if LATIN.contains(&first) && !spain { Some(Lang::Latino) } else { None }
}

/// Variant of the audio tracks that only say "Spanish", looking at the rest of the file.
/// `audio` are the codes and titles of all the audio tracks; `name`, the languages in the source's name.
pub fn deduce_spanish(audio: &[(&str, &str)], name: &[Lang], countries: &str) -> Option<Lang> {
    if let Some(l) = native_spanish(countries) { return Some(l) }
    let tracks: Vec<Option<Lang>> = audio.iter().map(|(c, t)| track(c, t)).collect();
    let titles = audio.iter().map(|a| a.1).collect::<Vec<_>>().join("\n");
    // If another track is already marked with a variant, the one that says nothing is the other.
    match (tracks.contains(&Some(Lang::Castellano)), tracks.contains(&Some(Lang::Latino))) {
        (true, false) => return Some(Lang::Latino),
        (false, true) => return Some(Lang::Castellano),
        _ => {}
    }
    match (name.contains(&Lang::Castellano), name.contains(&Lang::Latino)) {
        (true, false) => return Some(Lang::Castellano),
        (false, true) => return Some(Lang::Latino),
        _ => {}
    }
    if let Some(l) = clue(&tokens(&titles)) { return Some(l) }
    // Editions for the Americas carry Canadian French and Brazilian Portuguese; European ones, the local versions.
    let has = |codes: &[&str], words: &[&str]| audio.iter().any(|(c, t)| codes.contains(&c.to_lowercase().as_str()) || words.iter().any(|w| t.to_lowercase().contains(w)));
    let america = has(&["fr-ca", "pt-br", "pob"], &["vfq", "canad", "québ", "queb", "brazil", "brasil"]);
    let europe = has(&["fr-fr", "pt-pt", "ca", "cat"], &["vff", "european portuguese", "catal"]);
    match (america, europe) { (true, false) => Some(Lang::Latino), (false, true) => Some(Lang::Castellano), _ => None }
}

/// Language of a source whose Spanish is known from having opened it before.
pub fn set_spanish(audio: &mut Vec<Lang>, known: &[Lang]) {
    audio.retain(|l| !matches!(l, Lang::Castellano | Lang::Latino | Lang::EspanolSinConfirmar));
    audio.extend(known);
    audio.sort();
    audio.dedup();
}

/// Language of an audio or subtitle track according to its code and title.
pub fn track(code: &str, title: &str) -> Option<Lang> {
    let from_title = detect(title, "").audio;
    if let Some(l) = from_title.iter().find(|l| matches!(l, Lang::Castellano | Lang::Latino)) {
        return Some(*l);
    }
    let code = code.replace('_', "-").to_uppercase();
    match code.as_str() {
        // OpenSubtitles codes for the two variants.
        "SPL" | "EA" => Some(Lang::Latino),
        "SPN" => Some(Lang::Castellano),
        "POB" | "PB" => Some(Lang::Brazilian),
        "PT-BR" => Some(Lang::Brazilian),
        c => {
            let base = c.split('-').next().unwrap_or("").to_lowercase();
            Lang::from_iso(&base).or_else(|| detect(c, "").audio.first().copied())
        }
    }
    .or_else(|| from_title.first().copied())
}

fn tidy(mut v: Vec<Lang>) -> Vec<Lang> {
    v.sort();
    v.dedup();
    if v.contains(&Lang::Castellano) || v.contains(&Lang::Latino) {
        v.retain(|l| *l != Lang::EspanolSinConfirmar);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lang::*;

    #[track_caller]
    fn audio(text: &str, expected: &[Lang]) {
        assert_eq!(detect(text, "").audio, expected, "{text}");
    }

    #[test]
    fn castellano() {
        for t in ["Dune.2021.CASTELLANO.1080p", "Dune (2021) [Castellano]", "Dune es-ES 1080p", "Dune es_ES", "Dune 2021 CAST 1080p",
                  "Spanish (Spain)", "European Spanish", "Dune Español Castellano AC3", "Dune Castellano 🇪🇸"] {
            audio(t, &[Castellano]);
        }
    }

    #[test]
    fn latino() {
        for t in ["Dune.2021.Latino.1080p", "Dune.Spanish.Latino.1080p", "Dune es-419", "Dune es-MX", "Dune 1080p LAT", "Dune 🇲🇽",
                  "Dune Latin American Spanish", "Dune Español Latino", "Dune.Spanish.Latino 🇪🇸", "Audio Latinoamericano", "Dune LATAM", "Dune 🇦🇷"] {
            audio(t, &[Latino]);
        }
    }

    #[test]
    fn mixed_and_unconfirmed() {
        audio("Dune.Latino.Castellano.1080p", &[Castellano, Latino]);
        audio("Dune 🇪🇸 / 🇲🇽", &[Latino, EspanolSinConfirmar]);
        audio("Dune Latino 🇪🇸 🇲🇽", &[Latino, EspanolSinConfirmar]);
        audio("Dune Castellano 🇪🇸 🇲🇽", &[Castellano, Latino]);
        // Real case: the add-on marked 🇪🇸 and the audio was Latin American.
        audio("The.Odyssey.2026.2160p.Hybrid.UHD.BluRay.REMUX.DV.HDR10+.MULTi[Ben The Men].mkv\n👤 673 💾 91.2 GB ⚙️ Origen\nMulti Audio / 🇬🇧 / 🇪🇸", &[Latino, English, Multi]);
        audio("Dune.2021.Spanish.1080p", &[EspanolSinConfirmar]);
        audio("Dune.2021.ESP.1080p", &[EspanolSinConfirmar]);
        audio("Dune [CAST+LAT+ENG]", &[Castellano, Latino, English]);
        audio("Dune.DUAL.LAT.1080p", &[Latino, Multi]);
    }

    /// Real file names.
    #[test]
    fn clues_from_real_names() {
        audio("Dune.2021.SPANiSH.2160p.HMAX.WEB-DL.DDP5.1.Atmos.HDR.HEVC-dem3nt3\n👤 1 💾 20.74 GB ⚙️ Origen\n🇪🇸", &[Castellano]);
        audio("En nombre de otro (2026) [Bluray 1080p][Esp]\n👤 90 💾 8.56 GB ⚙️ Origen\n🇬🇧 / 🇪🇸", &[Castellano, English]);
        audio("Ray Gunn (2026) [Bluray 1080p][Esp].mkv", &[Castellano]);
        audio("Dune (2021) (1080p WEBRip x264) (CAT-SPA-ENG-FR) (Multi-Subs)\n🇬🇧 / 🇪🇸 / 🇫🇷", &[Castellano, English, French, Catalan]);
        audio("Dune.2021.2160p.x265.hdr.5.1-dual-lat.mkv\nDual Audio / 🇲🇽", &[Latino, Multi]);
        audio("Dune.2021.2160p.BluRay.REMUX.DV.HDR.ENG.LATINO.CASTELLANO.HINDI.MP4-BEN.THE.MEN\n🇬🇧 / 🇪🇸 / 🇲🇽 / 🇮🇳", &[Castellano, Latino, English, Hindi]);
        // Without clues nothing is made up.
        audio("Proxies.2026.MULTi.1080p.WEB.H265-YTO\n🇬🇧 / 🇪🇸", &[EspanolSinConfirmar, English, Multi]);
    }

    #[test]
    fn any_language() {
        for (t, l) in [("Dune.2021.POLISH.1080p", Polish), ("Diuna 2021 PL 1080p", Polish), ("Dune.2021.TR.Dublaj.1080p", Turkish), ("Дюна 2021 Русский", Russian), ("Dune 2021 Türkçe", Turkish),
                       ("Dune 🇬🇷", Greek), ("Dune.2021.HUN.1080p", Hungarian), ("Dune 2021 Čeština", Czech), ("Dune 2021 SWEDISH", Swedish), ("Dune 日本語", Japanese), ("Dune.2021.NL.1080p", Dutch),
                       ("Dune 2021 Tamil 🇮🇳", Tamil), ("Dune 🇮🇳", Hindi), ("Dune FR 1080p", French), ("Dune العربية", Arabic), ("Dune 2021 VFF", French)] { audio(t, &[l]) }
        assert_eq!(detect("Dune.VOSTFR.1080p", ""), Languages { audio: vec![], subtitles: vec![French] });
        // Abbreviations in lower case are words in any language.
        for t in ["the cat returns 2002", "tel aviv on fire", "no country 2007", "Dan in Real Life", "Finding Nemo 2003"] { audio(t, &[]) }
        for (c, l) in [("pol", Polish), ("tr", Turkish), ("nb", Norwegian), ("ara", Arabic), ("cze", Czech), ("uk", Ukrainian), ("fil", Filipino), ("cat", Catalan), ("zh-Hans", Chinese), ("pt-BR", Brazilian), ("fr-CA", French), ("id", Indonesian)] { assert_eq!(track(c, ""), Some(l), "{c}") }
        for l in Lang::all() { assert!(!l.name().is_empty() && l.info().lang == l) }
        assert!(Portuguese.may_be(Brazilian) && EspanolSinConfirmar.may_be(Latino) && !Latino.may_be(Castellano));
    }

    #[test]
    fn deduces_from_the_file() {
        let d = |a: &[(&str, &str)]| deduce_spanish(a, &[], "");
        // The file the user complained about.
        assert_eq!(d(&[("en", "BTM DTS-HD Master"), ("es", "BTM DTS 5.1"), ("es", "BTM DD 5.1"), ("fr", "BTM DTS 5.1")]), Some(Latino));
        assert_eq!(d(&[("spa", "Latino"), ("spa", "")]), Some(Castellano));
        assert_eq!(d(&[("spa", ""), ("pt-BR", "")]), Some(Latino));
        assert_eq!(d(&[("spa", ""), ("fre", "VFF")]), Some(Castellano));
        assert_eq!(d(&[("spa", ""), ("eng", "")]), None);
        assert_eq!(deduce_spanish(&[("spa", "")], &[Castellano, English], ""), Some(Castellano));
        assert_eq!(deduce_spanish(&[("spa", "")], &[], "Spain, France"), Some(Castellano));
        assert_eq!((native_spanish("Mexico"), native_spanish("Spain, United States"), native_spanish("Spain, Argentina"), native_spanish("")), (Some(Latino), None, None, None));
    }

    #[test]
    fn no_false_positives() {
        for t in ["Cast.Away.2000.1080p", "La casa es grande 2020", "Latin Lovers 1953", "Platinum 2020", "The.Estate.1080p", "Late Night 2019"] {
            audio(t, &[]);
        }
    }

    #[test]
    fn title_is_ignored() {
        assert_eq!(detect("The.Spanish.Prisoner.1997.ENG.1080p", "The Spanish Prisoner").audio, [English]);
        assert_eq!(detect("Latino.2009.1080p", "Latino").audio, []);
        assert_eq!(detect("Latino.2009.Latino.1080p", "Latino").audio, [Latino]);
        assert_eq!(detect("La Niña 2020 Castellano", "La niña").audio, [Castellano]);
    }

    #[test]
    fn subtitles_are_not_audio() {
        assert_eq!(detect("Dune.VOSE.1080p", ""), Languages { audio: vec![], subtitles: vec![EspanolSinConfirmar] });
        assert_eq!(detect("Dune ENG Subs Latino", ""), Languages { audio: vec![English], subtitles: vec![Latino] });
        assert_eq!(detect("Dune ENG [Castellano Subs]", ""), Languages { audio: vec![English], subtitles: vec![Castellano] });
        assert_eq!(detect("Dune [Subs Latino] [Castellano]", ""), Languages { audio: vec![Castellano], subtitles: vec![Latino] });
        audio("Dune.Multi-Subs.1080p", &[]);
    }

    #[test]
    fn tracks() {
        assert_eq!(track("spa", "Castellano"), Some(Castellano));
        assert_eq!(track("spa", "Latinoamericano"), Some(Latino));
        assert_eq!(track("es-419", ""), Some(Latino));
        assert_eq!(track("es-ES", ""), Some(Castellano));
        assert_eq!(track("spa", "Forced"), Some(EspanolSinConfirmar));
        assert_eq!(track("es", ""), Some(EspanolSinConfirmar));
        assert_eq!(track("en-US", ""), Some(English));
        assert_eq!((track("spl", ""), track("spn", ""), track("pob", "")), (Some(Latino), Some(Castellano), Some(Brazilian)));
        assert_eq!(track("und", ""), None);
    }
}
