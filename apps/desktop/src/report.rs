//! Error report: what has failed recently, without keys, addresses or anything that tells who uses it.
use crate::app::{App, data_dir};
use crate::settings;
use crate::*;
use slint::ComponentHandle;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

static LINES: Mutex<VecDeque<(Instant, String)>> = Mutex::new(VecDeque::new());
const KEPT: usize = 60;
const CRASH: &str = "ultimo-fallo.txt";

/// Writes a failure to the error output and remembers it for the report.
#[macro_export]
macro_rules! note { ($($a:tt)*) => { $crate::report::add(format!($($a)*)) } }

pub fn add(text: String) {
    eprintln!("{text}");
    let mut l = LINES.lock().unwrap_or_else(|e| e.into_inner());
    if l.len() >= KEPT { l.pop_front(); }
    l.push_back((Instant::now(), text));
}

/// Removes addresses, paths, emails and everything that looks like a key. When in doubt, it removes it.
pub fn redact(text: &str) -> String {
    let word = |w: &str| -> String {
        let core = w.trim_matches(|c: char| !c.is_alphanumeric());
        if w.contains("://") { return "[address]".into() }
        if w.contains('@') { return "[email]".into() }
        // Place in the code where it failed: it is needed and says nothing about anyone.
        if let Some(at) = w.find(".rs:") { let name = w[..at].rsplit(['/', '\\']).next().unwrap_or(""); return format!("{name}{}", &w[at..]) }
        if w.contains('\\') || w.matches('/').count() > 1 { return "[path]".into() }
        if core.split(':').next().is_some_and(|h| h.parse::<std::net::Ipv4Addr>().is_ok()) || core.parse::<std::net::Ipv6Addr>().is_ok() { return "[ip]".into() }
        if core.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_')).any(|r| r.len() >= 16 && r.bytes().any(|b| b.is_ascii_digit())) || core.len() >= 40 { return "[hidden]".into() }
        let host = core.split([':', '/', '?']).next().unwrap_or("");
        let end = host.rsplit('.').next().unwrap_or("");
        if host.contains('.') && end.len() >= 2 && end.bytes().all(|b| b.is_ascii_alphabetic()) { return "[server]".into() }
        w.into()
    };
    // The name of the home folder may contain spaces.
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).ok().filter(|h| h.len() > 3);
    let text = home.map_or(text.to_string(), |h| text.replace(&h, "/~/"));
    // An address is removed whole: the key may come after a "=" or a comma.
    text.lines().map(|l| l.split([' ', '\t', '"', '\'', '`', '<', '>']).filter(|w| !w.is_empty()).map(word).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

/// An unexpected shutdown is written down, already cleaned, for the next report.
pub fn catch_crashes() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let _ = std::fs::write(data_dir().join(CRASH), format!("{} · {}\n{}", env!("CARGO_PKG_VERSION"), lumbra_core::time::iso(lumbra_core::time::now()), redact(&format!("{place} {what}"))));
        before(info);
    }));
}

/// Who provides the data; remove one from here if it is no longer used.
const CREDITS: &str = "Cinemeta · https://www.stremio.com\n\nWikipedia · https://www.wikipedia.org · CC BY-SA 4.0\n\nTVmaze · https://www.tvmaze.com · CC BY-SA 4.0\n\nWikidata · https://www.wikidata.org · CC0\n\nWikimedia Commons · https://commons.wikimedia.org";

/// Where to complain about copyright.
fn claims() -> &'static str { if crate::BRAND_ID == "fosfo" { "legal@fosfo.tv" } else { "https://github.com/xrndev/LumbraDesktop/issues" } }

impl App {
    fn report(&self) -> String {
        let st = self.st.borrow();
        let s = &st.settings;
        let list = |v: Vec<String>| if v.is_empty() { "-".into() } else { v.join(", ") };
        let yes = |b: bool| if b { "yes" } else { "no" };
        let mut out = format!("{} {} · {} {}{}\n", crate::BRAND, env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH, if self.touch() { " · mobile" } else { "" });
        out += &format!("Language: {} · audio: {} · subtitles: {}\n", s.language, s.audio.map_or("-", |l| l.label()), s.subtitles.map_or("-", |l| l.label()));
        out += &format!("Automatic source: {} · cached only: {} · maximum: {} · external player: {}\n", yes(s.auto_source), yes(s.sources.only_cached), Self::resolution_name(s.sources.max_resolution), yes(!s.external_player.is_empty()));
        // The name is given by whoever made the add-on, or whoever uses it.
        out += &format!("Add-ons: {}\n", list(st.addons.iter().map(|a| redact(&a.manifest.name) + if a.enabled { "" } else { " (off)" }).collect()));
        out += &format!("Plugins: {}\n", list(st.plugins.iter().map(|p| redact(&p.manifest.name)).collect()));
        out += &format!("Services with a key: {}\n", list(crate::sources::configured().into_iter().map(|(s, _)| s.name().to_string()).collect()));
        for k in ["hwdec-current", "video-codec", "current-vo"] { if let Some(v) = self.player.get(k).filter(|v| !v.is_empty()) { out += &format!("{k}: {}\n", redact(&v)) } }
        if let Ok(c) = std::fs::read_to_string(data_dir().join(CRASH)) { out += &format!("\nLast unexpected shutdown:\n{}\n", c.trim()) }
        out += "\nLatest failures:\n";
        let lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
        if lines.is_empty() { out += "none\n" }
        for (at, l) in lines.iter().rev() { out += &format!("{} min ago  {}\n", at.elapsed().as_secs() / 60, redact(l)) }
        out
    }
    pub fn show_report(&self) {
        let mut text = self.report();
        // In case a stored key had a shape that does not look like a key.
        for (seat, _) in self.stores() { for n in crate::account::shared_keys() { if let Some(k) = settings::secret_of(&seat, n).filter(|k| k.len() > 3) { text = text.replace(&k, "[hidden]") } } }
        let g = self.ui.global::<Report>();
        g.set_text(text.into());
        g.set_legal(false);
        g.set_open(true);
    }
    pub fn show_legal(&self) {
        let (g, t) = (self.ui.global::<Report>(), self.ui.global::<Str>());
        g.set_text(format!("{}\n\n{}\n\n{}\n\n{} {}\n\n{}\n\n{CREDITS}", t.get_legal_player(), t.get_legal_user(), t.get_legal_marks(), t.get_legal_claims(), claims(), t.get_legal_credits()).into());
        g.set_legal(true);
        g.set_open(true);
    }
}

#[cfg(test)]
mod tests {
    use super::redact;
    #[test]
    fn nothing_private_gets_out() {
        let out = redact("fuentes: https://fuentero.example/torbox=abcd1234/manifest.json falla\nC:\\Users\\Ana Pérez\\AppData\\x y /data/data/app.lumbra/files\n192.168.1.20:47610 ana@correo.es clave=9f8e7d6c5b4a39281706 (https://a.b/language=spanish,latino|torbox=efgh5678|x) mi.servidor.org:8080 \"tls: api.torbox.app\" fe80::1");
        for bad in ["fuentero", "abcd1234", "efgh5678", "Ana", "Pérez", "lumbra", "192.168", "correo.es", "9f8e", "servidor.org", "torbox", "fe80"] { assert!(!out.contains(bad), "{bad} en {out}"); }
        // What helps to fix it stays.
        assert_eq!(redact("fuentes: el servidor respondió 503"), "fuentes: el servidor respondió 503");
        assert_eq!(redact("C:\\x\\apps\\desktop\\src\\sources.rs:286 already borrowed"), "sources.rs:286 already borrowed");
    }
}
