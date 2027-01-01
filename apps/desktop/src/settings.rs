//! Settings of each profile and keys kept in the system's secure store.
use lumbra_core::debrid::Service;
use lumbra_core::filter::Preferences;
use lumbra_core::lang::Lang;
use lumbra_core::release::Resolution;
use serde::{Deserialize, Serialize};

/// What to do with intros and recaps.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Skip { Off, Ask, Auto }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: String,
    pub oled: bool,
    /// Play without going through the source list.
    pub auto_source: bool,
    pub skip: Skip,
    pub subtitle_color: String,
    pub audio: Option<Lang>,
    pub audio2: Option<Lang>,
    pub subtitles: Option<Lang>,
    /// Another language shown at the same time, at the top.
    pub subtitles2: Option<Lang>,
    /// Sets the screen to the video's frame rate.
    pub match_rate: bool,
    pub subtitle_scale: u32,
    pub subtitle_box: bool,
    /// Font: one of `FONTS`.
    pub subtitle_font: String,
    /// Border thickness: one of `BORDERS`.
    pub subtitle_border: String,
    /// Height, as a percentage: 100 is the very bottom.
    pub subtitle_place: u32,
    /// Louder voices and softer bangs.
    pub night: bool,
    pub auto_next: bool,
    pub fit: crate::fit::Fit,
    pub external_player: String,
    pub volume: f32,
    pub sources: Preferences,
    /// Home rows in the user's order, and the ones they have removed.
    pub home_order: Vec<String>, pub home_hidden: Vec<String>,
    /// Interface size, as a percentage.
    pub zoom: u32,
    pub contrast: bool,
}
impl Default for Settings {
    fn default() -> Self {
        // The interface starts in English and is changed in the startup guide; audio and subtitles follow the system.
        let audio = spoken(system_language(&sys_locale::get_locale().unwrap_or_default()));
        Self {
            language: LANGUAGES[0].0.into(), oled: false,
            auto_source: true, skip: Skip::Ask, subtitle_color: COLORS[0].into(), audio, audio2: None, subtitles: audio, subtitles2: None, match_rate: false,
            subtitle_scale: 100, subtitle_box: false, subtitle_font: String::new(), subtitle_border: String::new(), subtitle_place: 100, night: false, auto_next: true, fit: Default::default(), external_player: String::new(), volume: 100.0,
            sources: Preferences::default(), home_order: vec![], home_hidden: vec![], zoom: 100, contrast: false,
        }
    }
}
/// Look of the subtitles. Each series remembers its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look { pub scale: u32, pub color: String, pub font: String, pub border: String, pub place: u32 }
impl Settings {
    pub fn look(&self) -> Look { Look { scale: self.subtitle_scale, color: self.subtitle_color.clone(), font: self.subtitle_font.clone(), border: self.subtitle_border.clone(), place: self.subtitle_place } }
    pub fn set_look(&mut self, l: &Look) { (self.subtitle_scale, self.subtitle_color, self.subtitle_font, self.subtitle_border, self.subtitle_place) = (l.scale, l.color.clone(), l.font.clone(), l.border.clone(), l.place) }
    pub fn preferences(&self) -> Preferences {
        Preferences { languages: [self.audio, self.audio2].into_iter().flatten().collect(), ..self.sources.clone() }
    }
}

/// Code, name and code with country, for dictation.
pub const LANGUAGES: [(&str, &str, &str); 14] = [
    ("en", "English", "en-US"), ("es", "Español (España)", "es-ES"), ("es_419", "Español (Latinoamérica)", "es-MX"),
    ("pt", "Português", "pt-BR"), ("fr", "Français", "fr-FR"), ("it", "Italiano", "it-IT"), ("de", "Deutsch", "de-DE"),
    ("pl", "Polski", "pl-PL"), ("nl", "Nederlands", "nl-NL"), ("tr", "Türkçe", "tr-TR"), ("ru", "Русский", "ru-RU"), ("ar", "العربية", "ar-SA"), ("hi", "हिन्दी", "hi-IN"), ("ja", "日本語", "ja-JP"),
];
/// Audio and subtitle languages to choose from: the user's and English first.
pub fn audio(language: &str) -> Vec<Option<Lang>> {
    let mut v = vec![None, native(language), Some(Lang::English)];
    v.extend(Lang::all().map(Some));
    let mut seen = std::collections::HashSet::new();
    v.retain(|l| seen.insert(*l));
    v
}
pub const COLORS: [&str; 4] = ["#FFFFFF", "#FFE45C", "#7FE3FF", "#BDBDBD"];
/// Fonts for the subtitles: code and family on this system. Empty, the usual one.
pub const FONTS: [(&str, &str); 4] = if cfg!(windows) { [("", "sans-serif"), ("serif", "Georgia"), ("mono", "Consolas"), ("hand", "Segoe Print")] }
    else if cfg!(target_os = "android") { [("", "sans-serif"), ("serif", "Noto Serif"), ("mono", "Droid Sans Mono"), ("hand", "Coming Soon")] }
    else { [("", "sans-serif"), ("serif", "serif"), ("mono", "monospace"), ("hand", "cursive")] };
/// Code and thickness.
pub const BORDERS: [(&str, &str); 4] = [("", "1.65"), ("thin", "0.8"), ("thick", "3.2"), ("none", "0")];
pub const PLACES: [u32; 5] = [100, 95, 90, 80, 70];
pub const RESOLUTIONS: [Resolution; 3] = [Resolution::P720, Resolution::P1080, Resolution::P2160];
/// Any larger does not fit on a phone.
pub fn zooms() -> &'static [u32] { if crate::device::touch() { &[100, 115, 130] } else { &[100, 115, 130, 150] } }
pub const SIZES: [Option<u64>; 6] = [None, Some(2 << 30), Some(5 << 30), Some(10 << 30), Some(20 << 30), Some(50 << 30)];

fn system_language(locale: &str) -> &'static str {
    let l = locale.to_lowercase().replace('_', "-");
    match l.split('-').next().unwrap_or("") {
        "es" => if l == "es" || l.starts_with("es-es") { "es" } else { "es_419" },
        "pt" => "pt", "fr" => "fr", "it" => "it", "de" => "de", "pl" => "pl", "nl" => "nl", "tr" => "tr", "ru" => "ru", "ar" => "ar", "hi" => "hi", "ja" => "ja",
        "ca" | "gl" | "eu" => "es",
        _ => "en",
    }
}
pub fn native(language: &str) -> Option<Lang> {
    Some(match language { "es" => Lang::Castellano, "es_419" => Lang::Latino, "pt" => Lang::Brazilian, "fr" => Lang::French, "it" => Lang::Italian, "de" => Lang::German,
        "pl" => Lang::Polish, "nl" => Lang::Dutch, "tr" => Lang::Turkish, "ru" => Lang::Russian, "ar" => Lang::Arabic, "hi" => Lang::Hindi, "ja" => Lang::Japanese, _ => Lang::English })
}

/// Language in which whoever uses the app in `language` will watch things. If the app is not yet
/// translated into the system's language, audio and subtitles can still be in it.
pub fn spoken(language: &str) -> Option<Lang> { spoken_in(language, &sys_locale::get_locale().unwrap_or_default()) }
fn spoken_in(language: &str, locale: &str) -> Option<Lang> {
    let base = locale.split(['-', '_']).next().unwrap_or("").to_lowercase();
    let own = Lang::from_iso(&base).filter(|_| system_language(locale) == language && !matches!(base.as_str(), "pt" | "ca" | "gl" | "eu"));
    own.or_else(|| native(language))
}

/// System country and language of the details.
pub fn region(language: &str) -> (String, &'static str) {
    let locale = sys_locale::get_locale().unwrap_or_default();
    let country = locale.split(['-', '_']).skip(1).find(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_alphabetic())).unwrap_or(if language.starts_with("es") { "ES" } else { "US" }).to_uppercase();
    (country, match language { "pt" => "pt", "fr" => "fr", "it" => "it", "de" => "de", "pl" => "pl", "nl" => "nl", "tr" => "tr", "ru" => "ru", "ar" => "ar", "hi" => "hi", "ja" => "ja", l if l.starts_with("es") => "es", _ => "en" })
}

/// For `cycle`: the first option, whatever the current one is.
pub const FIRST: i32 = i32::MIN;
/// Next option in a circular list.
pub fn cycle<T: PartialEq + Clone>(options: &[T], current: &T, by: i32) -> T {
    if by == FIRST { return options[0].clone() }
    let i = options.iter().position(|o| o == current).unwrap_or(0) as i32;
    options[(i + by).rem_euclid(options.len() as i32) as usize].clone()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    Group, Language, Oled, Update, AutoSource, Voice, Skip, SubtitleColor, Backup, Restore, Give, Take, Trakt, TraktId, TraktSecret, Audio, Audio2, Only, MaxResolution, MaxSize, Cam, Cached,
    Subtitles, SubtitleSize, SubtitleBox, AutoNext, External, Folder, Donate, Debrid(Service), Account, Plan, Password, Logout, Delete, Wifi, Clean, Notices, Guide, Legal, Report, Rows, Zoom, Contrast, SubtitleFont, SubtitleBorder, SubtitlePlace, Night, Room, Obey, Command, Disown, Subtitles2, Rate, Deepl, Import,
}

/// Donations page, set at build time.
pub const DONATE: Option<&str> = option_env!("LUMBRA_DONATE");

pub fn secret_name(s: Service) -> &'static str {
    match s { Service::RealDebrid => "real-debrid", Service::TorBox => "torbox", Service::Premiumize => "premiumize", Service::AllDebrid => "alldebrid" }
}
#[cfg(target_os = "android")]
mod vault {
    //! On Android the app's private folder is inaccessible to others.
    use std::path::PathBuf;
    fn path(name: &str) -> PathBuf { crate::app::data_dir().join("keys").join(name) }
    pub fn get(name: &str) -> Option<String> { std::fs::read_to_string(path(name)).ok() }
    pub fn set(name: &str, value: &str) -> std::io::Result<()> {
        let p = path(name);
        if value.is_empty() { return match std::fs::remove_file(p) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e), _ => Ok(()) } }
        std::fs::create_dir_all(p.with_file_name(""))?;
        std::fs::write(p, value)
    }
}
#[cfg(target_os = "android")]
pub fn secret_of(seat: &str, name: &str) -> Option<String> { vault::get(&slot(seat, name)).filter(|s| !s.is_empty()) }
#[cfg(target_os = "android")]
pub fn set_secret_of(seat: &str, name: &str, value: &str) -> std::io::Result<()> { vault::set(&slot(seat, name), value) }
#[cfg(target_os = "android")]
pub fn set_secret(name: &str, value: &str) -> std::io::Result<()> { set_secret_of(&seat(), name, value) }

/// Who is using the device: each person has their own keys. Empty: the owner. Whatever works in the background has to keep
/// its own when it starts, because it may change in the meantime.
static SEAT: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());
pub fn seat() -> String { SEAT.read().unwrap_or_else(|e| e.into_inner()).clone() }
pub fn set_seat(s: &str) { *SEAT.write().unwrap_or_else(|e| e.into_inner()) = s.into() }
fn slot(seat: &str, name: &str) -> String { if seat.is_empty() { name.into() } else { format!("{seat}-{name}") } }
pub fn secret(name: &str) -> Option<String> { secret_of(&seat(), name) }

/// Scripted tests never read or touch the user's keys.
/// With `LUMBRA_DEVICE` each test acts as a different device, with its own keys.
#[cfg(not(target_os = "android"))]
fn vault() -> String { if cfg!(feature = "script") { format!("{}-pruebas{}", crate::BRAND, std::env::var("LUMBRA_DEVICE").unwrap_or_default()) } else { crate::BRAND.into() } }
#[cfg(not(target_os = "android"))]
pub fn secret_of(seat: &str, name: &str) -> Option<String> {
    keyring::Entry::new(&vault(), &slot(seat, name)).ok()?.get_password().ok().filter(|s| !s.is_empty())
}
#[cfg(not(target_os = "android"))]
pub fn set_secret(name: &str, value: &str) -> Result<(), keyring::Error> { set_secret_of(&seat(), name, value) }
#[cfg(not(target_os = "android"))]
pub fn set_secret_of(seat: &str, name: &str, value: &str) -> Result<(), keyring::Error> {
    let e = keyring::Entry::new(&vault(), &slot(seat, name))?;
    if value.is_empty() {
        return match e.delete_credential() { Err(keyring::Error::NoEntry) => Ok(()), r => r };
    }
    e.set_password(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn languages_and_cycle() {
        assert_eq!([system_language("es-ES"), system_language("es_MX"), system_language("es"), system_language("ja-JP"), system_language("ko-KR")], ["es", "es_419", "es", "ja", "en"]);
        assert_eq!([spoken_in("en", "ko-KR"), spoken_in("en", "sv_SE"), spoken_in("es", "es-ES"), spoken_in("es", "ca-ES"), spoken_in("pt", "pt-BR"), spoken_in("fr", "ja-JP")],
            [Lang::Korean, Lang::Swedish, Lang::Castellano, Lang::Castellano, Lang::Brazilian, Lang::French].map(Some));
        assert_eq!(audio("de")[..4], [None, Some(Lang::German), Some(Lang::English), Some(Lang::Castellano)]);
        assert_eq!((cycle(&[1, 2, 3], &1, -1), cycle(&[1, 2, 3], &3, 1)), (3, 1));
        // An old or incomplete setting keeps whatever can be understood.
        let s: Settings = serde_json::from_str(r#"{"oled":true}"#).unwrap();
        assert!(s.oled && s.auto_next && s.language == "en");
    }
}
