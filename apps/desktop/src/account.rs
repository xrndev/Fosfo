//! Profiles with a PIN, backup, Trakt, updates and voice engine.
use crate::app::{App, data_dir};
use crate::settings::{self, Key};
use crate::*;
use lumbra_core::store::Progress;
use lumbra_core::trakt::{self, Seen, Token};
use lumbra_core::{Error, download, time, update, voice};
use slint::ComponentHandle;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// What to do once the PIN has been typed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask { Enter(i64), New(i64), Clear(i64), Remove(i64), Kids(i64), Avatar(i64), /** More time for a kids profile. */ More }

/// GitHub repository with the published versions, "owner/name". Set at build time.
const REPO: Option<&str> = option_env!("LUMBRA_REPO");
/// End of the name of the file published for this device.
const PACKAGE: &str = if cfg!(target_os = "macos") { "-macos-arm64.zip" } else if cfg!(target_os = "linux") { "-amd64.deb" } else if cfg!(not(target_os = "android")) { "-x64.exe" } else if cfg!(target_arch = "aarch64") { "-arm64-v8a.apk" } else if cfg!(target_arch = "x86_64") { "-x86_64.apk" } else { "-armeabi-v7a.apk" };
/// Copy installed by the installer: it can update itself on closing.
fn installed() -> bool { cfg!(windows) && std::env::current_exe().is_ok_and(|p| p.with_file_name("desinstalar.exe").is_file()) }

pub fn voice_dir() -> PathBuf { data_dir().join("voice") }

fn episode(video: &str, meta: &str) -> Option<(u32, u32)> {
    let mut n = video.strip_prefix(meta)?.strip_prefix(':')?.split(':').map(|n| n.parse().ok());
    Some((n.next()??, n.next()??))
}

impl App {
    // ---- Profiles ----
    pub fn ask(&self, what: Ask, name: &str) {
        self.st.borrow_mut().ask = Some(what);
        let (t, g) = (self.ui.global::<Str>(), self.ui.global::<Pin>());
        let name = if name.is_empty() { t.get_main_profile() } else { name.into() };
        g.set_title(name);
        g.set_hint(if matches!(what, Ask::New(_)) { t.get_pin_new() } else { t.get_pin_enter() });
        g.set_error("".into());
        g.set_open(true);
    }
    pub fn enter(self: &Rc<Self>, id: i64) {
        { let mut st = self.st.borrow_mut(); st.profile = id; st.locked = false; }
        let _ = self.store.set_setting(1, "active-profile", &id);
        self.load_profile();
        self.plan_bells();
        self.go(Page::Home);
        self.sync_trakt(true);
    }
    /// A kids profile, or nobody yet, cannot change the profiles.
    fn may_edit(&self) -> bool {
        let ok = { let st = self.st.borrow(); !st.locked && !st.kids };
        if !ok { self.say(self.ui.global::<Str>().get_not_allowed()) }
        ok
    }
    pub fn edit_profile(self: &Rc<Self>, i: usize, action: i32) {
        if action == 4 { self.change_avatar(i); return }
        if !self.may_edit() { return }
        let Some(p) = self.profile_at(i) else { return };
        if action == 3 { if p.kids { self.turn_limit(p.id); self.show_profiles() } return }
        let what = match action { 0 if p.locked => Ask::Clear(p.id), 0 => Ask::New(p.id), 1 => Ask::Kids(p.id), _ => Ask::Remove(p.id) };
        if p.id == 1 && matches!(what, Ask::Kids(_) | Ask::Remove(_)) { return }
        if p.locked || matches!(what, Ask::New(_)) { self.ask(what, &p.name) } else { self.apply_ask(what) }
    }
    pub fn answer_pin(self: &Rc<Self>, pin: &str) {
        let Some(what) = self.st.borrow().ask else { return };
        let (t, g) = (self.ui.global::<Str>(), self.ui.global::<Pin>());
        if let Ask::New(id) = what {
            if !(4..=8).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) { g.set_error(t.get_pin_rule()); return }
            if let Err(e) = self.store.set_pin(id, pin) { self.say(e.to_string().into()) }
        } else {
            let good = match what {
                Ask::Enter(id) | Ask::Avatar(id) => self.opens(id, pin),
                Ask::Clear(id) | Ask::Remove(id) | Ask::Kids(id) => self.store.check_pin(id, pin).unwrap_or(false),
                _ => self.grown_up(pin),
            };
            if !good { g.set_error(t.get_pin_bad()); return }
        }
        self.st.borrow_mut().ask = None;
        g.set_open(false);
        self.apply_ask(what);
    }
    fn apply_ask(self: &Rc<Self>, what: Ask) {
        match what {
            Ask::Enter(id) => { self.enter_asked(id); return }
            Ask::New(_) => {}
            Ask::Avatar(id) => { self.offer_avatars(id); return }
            Ask::More => { self.give_time(); return }
            Ask::Clear(id) => { let _ = self.store.set_pin(id, ""); }
            Ask::Kids(id) => {
                let list = self.store.profiles().unwrap_or_default();
                let on = !list.iter().any(|p| p.id == id && p.kids);
                let _ = self.store.set_kids(id, on);
                if on && list.iter().any(|p| p.id != id && !p.kids && !p.locked) { self.say(self.ui.global::<Str>().get_kids_hint()) }
                if self.st.borrow().profile == id { self.load_profile() }
            }
            Ask::Remove(id) => {
                self.erase_downloads(id);
                let _ = self.store.remove_profile(id);
                self.next_download();
                let _ = settings::set_secret(&token_name(id), "");
                if self.st.borrow().profile == id { self.st.borrow_mut().profile = 1; let _ = self.store.set_setting(1, "active-profile", &1); self.load_profile() }
            }
        }
        self.show_profiles();
    }
    pub fn add_profile(self: &Rc<Self>, name: &str) {
        if name.is_empty() || !self.may_edit() { return }
        if self.is_full() { return }
        let n = self.store.profiles().map_or(1, |p| p.len());
        // Each new one gets a different picture, which can be changed.
        if let Ok(id) = self.store.add_profile(name, n as i64) { let _ = self.store.set_avatar(id, (n as i64 - 1) % self.avatars() + 1); }
        self.show_profiles();
    }

    // ---- Settings actions ----
    /// The first press asks for confirmation; the second does it.
    fn sure(&self, key: Key) -> bool {
        let mut st = self.st.borrow_mut();
        if st.confirm == Some(key) { st.confirm = None; return true }
        st.confirm = Some(key);
        false
    }
    pub fn action(self: &Rc<Self>, key: Key) {
        match key {
            Key::Rows => { self.show_rows(); self.ui.global::<Services>().set_open(true) }
            Key::Backup => self.save_backup(),
            Key::Give => self.give_copy(),
            Key::Room => self.open_room(),
            Key::Import => self.open_import(),
            Key::Obey => self.offer_remote(),
            Key::Command => self.open_remote(),
            Key::Disown => if self.sure(key) { self.forget_remotes() },
            Key::Take => self.open_take(),
            Key::Guide => self.open_guide(),
            Key::Report => self.show_report(),
            Key::Legal => self.show_legal(),
            Key::Restore => if self.sure(key) { self.restore_backup() },
            Key::Trakt => if settings::secret(&token_name(self.st.borrow().profile)).is_none() { self.connect_trakt() } else if self.sure(key) {
                let _ = settings::set_secret(&token_name(self.st.borrow().profile), "");
            },
            Key::Update => self.check_update(true),
            Key::Folder => self.pick_folder(),
            Key::Donate => self.donate(),
            Key::Voice => self.toggle_voice(),
            Key::Notices => {
                let on = !crate::notices::enabled(self.store.main());
                #[cfg(target_os = "android")]
                crate::device::notices(on, true);
                if cfg!(windows) && !crate::notices::schedule(on) && on { self.say(self.ui.global::<Str>().get_notices_failed()) } else { let _ = self.store.main().set_setting(1, crate::notices::FLAG, &on); }
            }
            Key::Wifi => { self.turn_flag(crate::offline::WIFI); self.next_download() }
            Key::Clean => { self.turn_flag(crate::offline::CLEAN); self.clean_downloads() }
            Key::Account | Key::Plan | Key::Password | Key::Delete => self.account_action(key),
            Key::Logout if self.sure(key) => self.account_action(key),
            _ => {}
        }
        self.show_settings();
    }

    // ---- Backup ----
    fn save_backup(self: &Rc<Self>) {
        let store = self.store.clone();
        let (y, m, d) = time::date(time::now());
        self.task(async move {
            tokio::task::spawn_blocking(move || {
                let Some(path) = crate::files::save(&format!("{}-{y}-{m:02}-{d:02}.json", crate::BRAND)) else { return Ok(false) };
                std::fs::write(path, store.export()?.to_string()).map_err(|e| Error::Storage(e.to_string()))?;
                Ok::<_, Error>(true)
            }).await.unwrap_or_else(|e| Err(Error::Storage(e.to_string())))
        }, |a, r| match r { Ok(true) => a.say(a.ui.global::<Str>().get_backup_done()), Ok(false) => {} Err(e) => a.say(e.to_string().into()) });
    }
    fn restore_backup(self: &Rc<Self>) {
        let store = self.store.clone();
        self.task(async move {
            tokio::task::spawn_blocking(move || {
                let Some(path) = crate::files::open() else { return Ok(false) };
                restore(&store, &path)?;
                Ok::<_, Error>(true)
            }).await.unwrap_or_else(|e| Err(Error::Storage(e.to_string())))
        }, |a, r| match r { Ok(true) => a.reload_everything(), Ok(false) => {} Err(e) => a.say(e.to_string().into()) });
    }
    #[cfg(feature = "script")]
    pub fn restore_file(self: &Rc<Self>, path: &str) {
        match restore(&self.store, path.as_ref()) { Ok(()) => self.reload_everything(), Err(e) => self.say(e.to_string().into()) }
    }
    /// What the profiles of an account share.
    pub fn read_shared(&self) {
        let mut st = self.st.borrow_mut();
        let get = |k: &str| self.store.setting::<serde_json::Value>(1, k).ok().flatten().unwrap_or_default();
        st.addons = self.store.addons().unwrap_or_default();
        st.plugins = serde_json::from_value(get("plugins")).unwrap_or_default();
        st.learned = serde_json::from_value(get("learned-spanish")).unwrap_or_default();
        st.marked = serde_json::from_value(get("marked-spanish")).unwrap_or_default();
    }
    pub fn reload_everything(self: &Rc<Self>) {
        // The profiles are no longer the same: a Trakt account must not end up joined to someone else.
        for p in self.store.profiles().unwrap_or_default() { let _ = settings::set_secret(&token_name(p.id), ""); }
        self.read_shared();
        { let mut st = self.st.borrow_mut(); st.profile = 1; st.locked = true; }
        self.load_profile();
        self.go(Page::Profiles);
        self.say(self.ui.global::<Str>().get_restore_done());
    }

    // ---- Trakt ----
    fn trakt(&self) -> Option<trakt::Client> { Some(trakt::Client::new(self.http.clone(), &settings::secret("trakt-id")?, &settings::secret("trakt-secret")?)) }
    fn connect_trakt(self: &Rc<Self>) {
        let Some(client) = self.trakt() else { self.say(self.ui.global::<Str>().get_trakt_need()); return };
        let profile = self.st.borrow().profile;
        self.task(async move { let r = client.start().await; (client, r) }, move |a, (client, r)| {
            let code = match r { Ok(c) => c, Err(Error::Unauthorized) => { a.say(a.ui.global::<Str>().get_key_bad()); return } Err(e) => { a.say(e.to_string().into()); return } };
            a.st.borrow_mut().trakt_code = Some(format!("{}  →  {}", code.url.trim_start_matches("https://"), code.user));
            a.show_settings();
            a.task(async move {
                while time::now() < code.expires {
                    tokio::time::sleep(Duration::from_secs(code.interval)).await;
                    match client.poll(&code).await { Ok(Some(t)) => return Ok(t), Ok(None) | Err(Error::Network(_)) => {} Err(e) => return Err(e) }
                }
                Err(Error::Timeout)
            }, move |a, r| {
                a.st.borrow_mut().trakt_code = None;
                match r.and_then(|t| save_token(a.store.seat(), profile, &t)) {
                    Ok(()) => { a.say(a.ui.global::<Str>().get_connected()); a.sync_trakt(true) }
                    Err(e) => a.say(e.to_string().into()),
                }
                if a.page() == Page::Settings { a.show_settings() }
            });
        });
    }
    /// Sends what was watched here and, with `pull`, brings what was watched elsewhere.
    pub fn sync_trakt(self: &Rc<Self>, pull: bool) {
        let profile = self.st.borrow().profile;
        let Some(token) = settings::secret(&token_name(profile)).and_then(|t| serde_json::from_str::<Token>(&t).ok()) else { return };
        let Some(client) = self.trakt() else { return };
        // Each renewal invalidates the previous permission: only one sync at a time.
        if self.st.borrow().trakt_busy { return }
        self.st.borrow_mut().trakt_busy = true;
        let (store, seat) = (self.store.clone(), self.seat());
        self.task(async move {
            let mut token = token;
            if token.expires < time::now() + 300 { token = client.refresh(&token).await?; save_token(&seat, profile, &token)?; }
            let since: i64 = store.setting(profile, "trakt-sent")?.unwrap_or(0);
            let there = if pull { client.pull(&token).await? } else { vec![] };
            let known: HashSet<(&str, Option<(u32, u32)>)> = there.iter().map(|s| (s.imdb.as_str(), s.episode)).collect();
            let here = store.watched_since(profile, since)?;
            let last = here.iter().map(|w| w.1).max();
            let new: Vec<Seen> = here.iter().filter(|(p, _)| p.kind == "movie" || episode(&p.video, &p.meta).is_some())
                .map(|(p, at)| Seen { imdb: p.meta.clone(), title: p.name.clone(), episode: episode(&p.video, &p.meta), at: at / 1000 })
                .filter(|s| !known.contains(&(s.imdb.as_str(), s.episode))).collect();
            for some in new.chunks(500) { client.push(&token, some).await?; }
            store.import_watched(profile, &there.iter().map(|s| (Progress {
                video: s.episode.map_or(s.imdb.clone(), |(a, b)| format!("{}:{a}:{b}", s.imdb)), meta: s.imdb.clone(), kind: if s.episode.is_some() { "series" } else { "movie" }.into(),
                name: s.title.clone(), poster: Some(format!("https://images.metahub.space/poster/small/{}/img", s.imdb)), position: 1.0, duration: 1.0, watched: true,
            }, s.at * 1000)).collect::<Vec<_>>())?;
            // What has just been fetched must not be sent back.
            let mark = there.iter().map(|s| s.at * 1000).chain(last).max().unwrap_or(since).max(since);
            store.set_setting(profile, "trakt-sent", &mark)?;
            Ok::<_, Error>(())
        }, move |a, r| {
            a.st.borrow_mut().trakt_busy = false;
            match r {
                Err(Error::Unauthorized) => { let _ = settings::set_secret(&token_name(profile), ""); a.say(a.ui.global::<Str>().get_trakt_lost()) }
                Err(e) => note!("trakt: {e}"),
                Ok(()) => {}
            }
        });
    }

    // ---- Updates ----
    /// `asked`: the user requested it and expects an answer.
    pub fn check_update(self: &Rc<Self>, asked: bool) {
        let t = self.ui.global::<Str>();
        let Some(repo) = REPO else { if asked { self.say(t.get_update_none()) } return };
        if asked && let Some(r) = self.st.borrow().update.clone() { self.fetch_update(r, true); return }
        let http = self.http.clone();
        self.anyway(async move { update::check(&http, repo, env!("CARGO_PKG_VERSION"), PACKAGE).await }, move |a, r| {
            let t = a.ui.global::<Str>();
            match r {
                // Already said, and perhaps downloaded.
                Ok(Some(r)) if !asked && a.st.borrow().update.as_ref() == Some(&r) => return,
                Ok(Some(r)) => { a.say(format!("{} {}", t.get_update_ready(), r.version).into()); a.st.borrow_mut().update = Some(r.clone()); if installed() && !asked { a.fetch_update(r, false) } }
                Ok(None) => if asked { a.say(t.get_update_latest()) },
                Err(e) => if asked { a.say(e.to_string().into()) } else { note!("update: {e}") },
            }
            if a.page() == Page::Settings { a.show_settings() }
        });
    }
    /// `now`: the user requested it and it is installed at once; otherwise, on closing Lumbra.
    fn fetch_update(self: &Rc<Self>, r: update::Release, now: bool) {
        // On Linux and macOS it is installed by hand, from the version's page.
        if !cfg!(any(windows, target_os = "android")) { if let Some(repo) = REPO { crate::extra::open_page(&format!("https://github.com/{repo}/releases/latest")); } return }
        if now { self.say(self.ui.global::<Str>().get_downloading()) }
        let http = self.http.clone();
        let dir = data_dir().join("update");
        self.anyway(async move {
            tokio::fs::create_dir_all(&dir).await.map_err(|e| Error::Storage(e.to_string()))?;
            let path = dir.join(if cfg!(target_os = "android") { "lumbra.apk".into() } else { format!("{}-installer.exe", crate::BRAND) });
            download::file(&http, &r.url, &r.sha256, &path, |_| {}).await?;
            Ok::<_, Error>(path)
        }, move |a, r| match r {
            #[cfg(target_os = "android")]
            Ok(path) => crate::device::install(&path.to_string_lossy()),
            #[cfg(not(target_os = "android"))]
            Ok(path) if !now => a.st.borrow_mut().update_file = Some(path),
            #[cfg(not(target_os = "android"))]
            // The installer needs Lumbra to be closed.
            Ok(path) => if std::process::Command::new(path).spawn().is_ok() { let _ = slint::quit_event_loop(); } else { a.say(a.ui.global::<Str>().get_play_error()) },
            Err(e) => if now { a.say(e.to_string().into()) } else { note!("update: {e}") },
        });
    }
    /// On closing: silently installs whatever has been downloaded.
    pub fn finish_update(&self) {
        if let Some(p) = self.st.borrow_mut().update_file.take() && let Err(e) = std::process::Command::new(p).arg("/S").spawn() { note!("update: {e}") }
    }

    // ---- Voice engine ----
    fn toggle_voice(self: &Rc<Self>) {
        let dir = voice_dir();
        if self.st.borrow().voice_progress.is_some() { return }
        if voice::installed(&dir) {
            if self.sure(Key::Voice) { let _ = std::fs::remove_dir_all(dir); }
            return;
        }
        self.st.borrow_mut().voice_progress = Some(0);
        let http = self.http.clone();
        let weak = self.ui.as_weak();
        self.anyway(async move {
            let last = std::sync::atomic::AtomicU64::new(0);
            voice::install(&http, &dir, |n| {
                let percent = (n * 100 / voice::SIZE).min(100);
                if last.swap(percent, std::sync::atomic::Ordering::Relaxed) != percent {
                    let _ = weak.upgrade_in_event_loop(move |_| crate::app::with(|a| { a.st.borrow_mut().voice_progress = Some(percent as u8); if a.page() == Page::Settings { a.show_settings() } }));
                }
            }).await
        }, |a, r| {
            a.st.borrow_mut().voice_progress = None;
            if let Err(e) = r { a.say(e.to_string().into()) }
            if a.page() == Page::Settings { a.show_settings() }
        });
    }
}

fn restore(store: &lumbra_core::store::Store, path: &std::path::Path) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::Storage(e.to_string());
    if std::fs::metadata(path).map_err(io)?.len() > 64 << 20 { return Err(Error::TooLarge) }
    let copy = serde_json::from_slice(&std::fs::read(path).map_err(io)?)?;
    // In case the user has second thoughts.
    store.snapshot(&data_dir().join("before-restore.db"))?;
    store.import(&copy)
}
/// Keys that are copied to another device. Trakt accounts are connected on each one.
pub fn shared_keys() -> impl Iterator<Item = &'static str> { lumbra_core::debrid::Service::ALL.into_iter().map(settings::secret_name).chain(["deepl", "trakt-id", "trakt-secret"]) }
pub fn token_name(profile: i64) -> String { format!("trakt-{profile}") }
fn save_token(seat: &str, profile: i64, t: &Token) -> Result<(), Error> {
    settings::set_secret_of(seat, &token_name(profile), &serde_json::to_string(t)?).map_err(|e| Error::Storage(e.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn episode_from_id() {
        assert_eq!([super::episode("tt1:2:3", "tt1"), super::episode("tt1", "tt1"), super::episode("tt1:x:3", "tt1")], [Some((2, 3)), None, None]);
    }
}
