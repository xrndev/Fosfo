//! Bringing what was saved and watched from Stremio, IMDb or Letterboxd to the active profile.
use crate::app::App;
use crate::*;
use futures_util::{StreamExt, stream};
use lumbra_core::addon::{self, Manifest};
use lumbra_core::import::{self, Entry};
use lumbra_core::store::{LibraryItem, Progress, Store, Vote};
use lumbra_core::{Error, lang, sagas};
use slint::ComponentHandle;
use std::rc::Rc;

/// Catalogue used to look up what arrives without an IMDb number.
const CINEMETA: &str = "https://v3-cinemeta.strem.io/manifest.json";
const LIMIT: u64 = 64 << 20;

#[derive(Debug, Default, PartialEq)]
struct Tally { saved: usize, seen: usize, lost: usize }

fn plain(s: &str) -> String { s.chars().map(lang::fold).filter(|c| c.is_alphanumeric()).collect() }
/// Looks up each title in English, which is how Letterboxd writes it. Requires the same name and year.
async fn resolve(client: &addon::Client, mut all: Vec<Entry>) -> Vec<Entry> {
    let asks: Vec<_> = all.iter().map(|e| (client.clone(), e.name.clone(), e.year.clone(), !e.id.is_empty())).collect();
    let ids: Vec<Option<String>> = stream::iter(asks).map(|(client, name, year, known)| async move {
        if known { return None }
        let v = client.catalog(CINEMETA, "movie", "top", &[("search", &name)]).await.ok()?;
        let y: i32 = year.parse().ok()?;
        v.into_iter().find(|m| plain(&m.name) == plain(&name) && m.release_info.as_deref().and_then(|r| r.get(..4)?.parse::<i32>().ok()).is_some_and(|r| (r - y).abs() <= 1)).map(|m| m.id)
    }).buffered(6).collect().await;
    for (e, id) in all.iter_mut().zip(ids) { if let Some(id) = id { e.id = id } }
    all
}
/// What the profile already has takes priority: things are only added.
fn keep(store: &Store, profile: i64, all: &[Entry]) -> Result<Tally, Error> {
    let mut n = Tally::default();
    let mut watched = Vec::new();
    for e in all {
        if e.id.is_empty() { n.lost += 1; continue }
        let (kind, poster) = (if e.series { "series" } else { "movie" }.to_string(), Some(sagas::poster(&e.id)));
        let entry = |video: &str, position, duration, watched| Progress { video: video.into(), meta: e.id.clone(), kind: kind.clone(), name: e.name.clone(), poster: poster.clone(), position, duration, watched };
        if e.saved && !store.in_library(profile, &e.id)? { store.toggle_library(profile, &LibraryItem { id: e.id.clone(), kind: kind.clone(), name: e.name.clone(), poster: poster.clone() })?; n.saved += 1 }
        if e.seen && store.progress(profile, &e.id)?.is_none_or(|p| !p.watched) { watched.push((entry(&e.id, 0.0, 0.0, true), 1000 * if e.at > 0 { e.at } else { lumbra_core::time::now() })); n.seen += 1 }
        if let Some((video, at, total)) = &e.partial && store.progress(profile, video)?.is_none() { store.save_progress(profile, &entry(video, *at, *total, false))?; n.saved += 1 }
        if let Some(like) = e.liked() && store.vote(profile, &e.id).is_none() { store.set_vote(profile, &e.id, Some(Vote { kind: kind.clone(), name: e.name.clone(), like }))? }
    }
    store.import_watched(profile, &watched)?;
    Ok(n)
}

impl App {
    pub fn open_import(&self) {
        let g = self.ui.global::<Import>();
        g.set_busy(false);
        g.set_error("".into());
        g.set_step(0);
        g.set_open(true);
    }
    pub fn import_stremio(self: &Rc<Self>, email: &str, password: &str) {
        let g = self.ui.global::<Import>();
        if g.get_busy() || email.trim().is_empty() || password.is_empty() { return }
        g.set_busy(true);
        g.set_error("".into());
        let (http, email, password) = (self.http.clone(), email.to_string(), password.to_string());
        self.task(async move { import::stremio(&http, &email, &password).await }, |a, r| match r {
            Ok((v, addons)) => a.take_import(v, addons),
            Err(e) => {
                let (g, t) = (a.ui.global::<Import>(), a.ui.global::<Str>());
                g.set_busy(false);
                g.set_error(if matches!(e, Error::Unauthorized) { t.get_import_login() } else { note!("import: {e}"); t.get_offline() });
            }
        });
    }
    /// Asks for the file; on Android the answer reaches `import_file`.
    pub fn pick_import(self: &Rc<Self>) {
        #[cfg(target_os = "android")]
        crate::device::pick();
        #[cfg(not(target_os = "android"))]
        self.task(async { tokio::task::spawn_blocking(crate::files::table).await.ok().flatten() }, |a, p| if let Some(p) = p { a.import_file(p, false) });
    }
    /// `temporary`: it is a copy made for this.
    pub fn import_file(self: &Rc<Self>, path: std::path::PathBuf, temporary: bool) {
        let g = self.ui.global::<Import>();
        g.set_open(true);
        g.set_busy(true);
        let lists = self.addon.lists.clone();
        self.task(async move {
            let ok = tokio::fs::metadata(&path).await.is_ok_and(|m| m.len() < LIMIT);
            let b = if ok { tokio::fs::read(&path).await.unwrap_or_default() } else { vec![] };
            if temporary { let _ = tokio::fs::remove_file(&path).await; }
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let start = String::from_utf8_lossy(&b[..b.len().min(16)]).to_uppercase();
            if start.contains("#EXTM3U") { return Err(lists.add_file(&name, b).await) }
            Ok(import::file(&name, &b))
        }, |a, r| {
            let v = match r { Ok(v) => v, Err(list) => { let g = a.ui.global::<Import>(); g.set_busy(false); g.set_open(false); a.keep_list(list); a.load_home(); return } };
            if v.is_empty() { let g = a.ui.global::<Import>(); g.set_busy(false); g.set_error(a.ui.global::<Str>().get_import_bad()); return }
            a.take_import(v, vec![]);
        });
    }
    fn take_import(self: &Rc<Self>, v: Vec<Entry>, addons: Vec<(String, Manifest)>) {
        let known: Vec<String> = self.st.borrow().addons.iter().map(|a| a.url.clone()).collect();
        for (url, m) in addons.iter().filter(|a| !known.contains(&a.0)) { let _ = self.store.save_addon(url, m); }
        let (client, store, profile) = (self.addon.clone(), self.store.clone(), self.st.borrow().profile);
        self.task(async move {
            let v = resolve(&client, v).await;
            tokio::task::spawn_blocking(move || keep(&store, profile, &v)).await.map_err(|e| Error::Storage(e.to_string()))?
        }, |a, r| {
            a.ui.global::<Import>().set_open(false);
            match r {
                Ok(n) => { let t = a.ui.global::<Str>().get_import_done(); a.say(t.replacen("{}", &n.saved.to_string(), 1).replacen("{}", &n.seen.to_string(), 1).replacen("{}", &n.lost.to_string(), 1).into()) }
                Err(e) => a.say(e.to_string().into()),
            }
            a.reload_addons();
            a.load_home();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adds_without_replacing() {
        let s = Store::in_memory().unwrap();
        let e = |id: &str| Entry { id: id.into(), name: "Obra".into(), ..Default::default() };
        let all = [Entry { saved: true, seen: true, score: Some(9.0), at: 5, ..e("tt1") }, Entry { partial: Some(("tt2:1:1".into(), 600.0, 2400.0)), series: true, ..e("tt2") }, Entry { seen: true, ..e("") }];
        assert_eq!(keep(&s, 1, &all).unwrap(), Tally { saved: 2, seen: 1, lost: 1 });
        assert!(s.in_library(1, "tt1").unwrap() && s.progress(1, "tt1").unwrap().unwrap().watched && s.vote(1, "tt1") == Some(true));
        assert_eq!(s.progress(1, "tt2:1:1").unwrap().unwrap().position, 600.0);
        // Repeating it changes and removes nothing.
        assert_eq!(keep(&s, 1, &all).unwrap(), Tally { saved: 0, seen: 0, lost: 1 });
        assert!(s.in_library(1, "tt1").unwrap());
    }
}
