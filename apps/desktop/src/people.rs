//! Several people on the same device, each with their own account: the members of the family.
//!
//! Each one has a seat with its own database (`people/<seat>`) and keys. The first is the owner of the device, and that seat has
//! no name. Choosing someone else changes everything at once, and whatever the previous person left running no longer reaches the screen.
use crate::account::Ask;
use crate::app::{App, model};
use crate::cloud::{TOKEN, server};
use crate::settings;
use crate::*;
use lumbra_core::store::{Profile, Store};
use lumbra_core::sync::Plan;
use lumbra_core::{Error, sync};
use slint::{ComponentHandle, SharedString};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// Last plan the server reported. It is also valid offline.
const PLAN: &str = "plan";
/// Settings of the device, which stay when its account changes.
const DEVICE: [&str; 5] = ["download-dir", "avisos", "solo-wifi", "borrar-vistas", "guia-hecha"];
/// Different accounts that can be opened without restarting.
const MANY: usize = 32;

type Seat = (String, Arc<Store>);
/// Open databases and the one in use. It reads as if there were only one.
pub struct Held { all: [OnceCell<Seat>; MANY], now: Cell<usize>, main: Arc<Store> }
impl Held {
    pub fn new(main: Arc<Store>) -> Self {
        let all: [OnceCell<Seat>; MANY] = Default::default();
        let _ = all[0].set((String::new(), main.clone()));
        Self { all, now: Cell::new(0), main }
    }
    /// The one of the account that owns the device, with the settings that belong to the device.
    pub fn main(&self) -> &Arc<Store> { &self.main }
    pub fn seat(&self) -> &str { self.all[self.now.get()].get().map_or("", |s| &s.0) }
    fn find(&self, seat: &str) -> Option<usize> { self.all.iter().position(|s| s.get().is_some_and(|s| s.0 == seat)) }
    fn get(&self, seat: &str) -> Option<&Arc<Store>> { self.all[self.find(seat)?].get().map(|s| &s.1) }
}
impl std::ops::Deref for Held {
    type Target = Arc<Store>;
    fn deref(&self) -> &Arc<Store> { self.all[self.now.get()].get().map_or(&self.main, |s| &s.1) }
}

#[derive(Default)]
pub struct People {
    /// Whose PIN or password is being asked for.
    asked: RefCell<String>,
    /// Profile whose picture is being chosen, in the seat above.
    avatar: Cell<i64>,
    /// Just signed in for the first time: their data is still to be fetched, and a PIN offered.
    pub fresh: Cell<bool>,
}

/// What can be chosen when the app opens.
enum Tile { Own { seat: String, email: String, profile: Profile, /** Plus is needed. */ shut: bool }, /** In the family, but not signed in here yet. */ Away(String) }

pub fn seat_of(email: &str) -> String {
    use sha2::Digest;
    sync::hex(&sha2::Sha256::digest(email.trim().to_lowercase().as_bytes()))[..16].into()
}
fn folder(dir: &Path, seat: &str) -> PathBuf { dir.join("people").join(seat) }
fn file(dir: &Path, seat: &str) -> PathBuf { if seat.is_empty() { dir.join("lumbra.db") } else { folder(dir, seat).join("lumbra.db") } }
/// Guests with something stored here, signed in or not.
fn seats(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir.join("people")).into_iter().flatten().flatten().filter(|d| d.path().join("lumbra.db").is_file()).filter_map(|d| d.file_name().into_string().ok()).collect()
}
/// Databases of everyone, for the services that work without the app. The first one is the device's.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let rest = std::fs::read_dir(dir.join("people")).into_iter().flatten().flatten().map(|d| d.path().join("lumbra.db")).filter(|p| p.is_file());
    std::iter::once(file(dir, "")).chain(rest).collect()
}
/// What comes before the at sign, capitalised: all that is known of someone who has not signed in here yet.
fn nick(email: &str) -> String {
    let name = email.split(['@', '+']).next().unwrap_or("");
    let mut c = name.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}
fn initial(name: &str) -> SharedString { name.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default().into() }
pub fn plan_in(store: &Store) -> Plan { store.setting(1, PLAN).ok().flatten().unwrap_or_default() }
pub fn keep_plan(store: &Store, p: &Plan) { if plan_in(store) != *p { let _ = store.set_setting(1, PLAN, p); } }
fn inside(seat: &str) -> bool { settings::secret_of(seat, TOKEN).is_some() }
/// How many profiles fit. Without an account, one. A server without plans sets no limits.
fn room(seat: &str, store: &Store) -> Option<usize> { server()?; if inside(seat) { plan_in(store).profiles() } else { seat.is_empty().then_some(1) } }

impl App {
    pub fn seat(&self) -> String { self.store.seat().into() }
    pub fn is_guest(&self) -> bool { !self.store.seat().is_empty() }
    /// Whether that profile of the person using the device is beyond what their plan allows. The oldest ones stay.
    pub fn is_shut_out(&self, profile: i64) -> bool { room(self.store.seat(), &self.store).is_some_and(|n| self.store.profiles().is_ok_and(|all| all.iter().skip(n).any(|p| p.id == profile))) }
    /// No more profiles fit, and why is said.
    pub fn is_full(&self) -> bool {
        let Some(n) = room(self.store.seat(), &self.store).filter(|n| self.store.profiles().is_ok_and(|p| p.len() >= *n)) else { return false };
        self.say_full(n);
        true
    }
    /// Someone's database; opens it if needed.
    fn store_of(&self, seat: &str) -> Result<Arc<Store>, Error> {
        if let Some(s) = self.store.get(seat) { return Ok(s.clone()) }
        let io = |e: std::io::Error| Error::Storage(e.to_string());
        let path = file(&self.dir, seat);
        std::fs::create_dir_all(folder(&self.dir, seat)).map_err(io)?;
        let free = self.store.all.iter().find(|s| s.get().is_none()).ok_or_else(|| Error::Storage("too many accounts open".into()))?;
        let store = Arc::new(Store::open(&path)?);
        let _ = free.set((seat.into(), store.clone()));
        Ok(store)
    }
    /// Email addresses of the rest of the device owner's family.
    fn family(&self) -> Vec<String> {
        let main = self.store.main();
        if server().is_none() || !inside("") { return vec![] }
        let mine = main.account().email;
        plan_in(main).with.into_iter().filter(|e| *e != mine).collect()
    }
    /// Everyone signed in on this device, starting with its owner.
    pub fn stores(&self) -> Vec<(String, Arc<Store>)> {
        let mut all = vec![(String::new(), self.store.main().clone())];
        for e in self.family() { let seat = seat_of(&e); if inside(&seat) { match self.store_of(&seat) { Ok(s) => all.push((seat, s)), Err(e) => note!("family: {e}") } } }
        all
    }
    fn tiles(&self) -> Vec<Tile> {
        let family = self.family();
        let own = |seat: &str, email: String, store: &Store| {
            let room = room(seat, store).unwrap_or(usize::MAX);
            store.profiles().unwrap_or_default().into_iter().enumerate().map(|(i, p)| Tile::Own { seat: seat.into(), email: email.clone(), shut: i >= room, profile: p }).collect::<Vec<_>>()
        };
        let main = self.store.main();
        // The first person is only told apart by their email if there are more people.
        let mut all = own("", if family.is_empty() { String::new() } else { main.account().email }, main);
        for e in family {
            let seat = seat_of(&e);
            match if inside(&seat) { self.store_of(&seat).ok() } else { None } { Some(s) => all.extend(own(&seat, e, &s)), None => all.push(Tile::Away(e)) }
        }
        all
    }
    fn title(&self, p: &Profile, email: &str) -> SharedString { if !p.name.is_empty() { p.name.as_str().into() } else if email.is_empty() { self.ui.global::<Str>().get_main_profile() } else { nick(email).into() } }
    /// It has to ask who is watching.
    pub fn must_choose(&self) -> bool {
        let all = self.tiles();
        all.iter().filter(|t| !matches!(t, Tile::Own { shut: true, .. })).count() > 1 || all.iter().any(|t| matches!(t, Tile::Own { profile, shut: false, .. } if profile.locked))
    }
    pub fn show_profiles(&self) {
        let (active, here) = (self.st.borrow().profile, self.seat());
        let mut people = 0;
        let mut last = None;
        let rows = self.tiles().iter().map(|t| {
            let who = match t { Tile::Own { seat, .. } => seat.clone(), Tile::Away(e) => seat_of(e) };
            if last.as_ref().is_some_and(|l| *l != who) { people += 1 }
            last = Some(who);
            match t {
                Tile::Own { seat, email, profile: p, shut } => {
                    let mine = *seat == here;
                    ProfileRow { initial: initial(&self.title(p, email)), avatar: p.avatar.clamp(0, self.avatars()) as i32, away: false, name: self.title(p, email), color: p.color as i32 + people, active: mine && p.id == active, kids: p.kids, limit: if mine { self.limit(p.id) as i32 } else { 0 }, locked: p.locked || *shut, main: p.id == 1, mine: mine && !shut, shut: *shut }
                }
                Tile::Away(e) => ProfileRow { initial: initial(&nick(e)), away: true, name: nick(e).into(), color: people, locked: true, main: true, ..Default::default() },
            }
        }).collect::<Vec<_>>();
        let config = self.ui.global::<Config>();
        config.set_me(rows.iter().position(|r| r.active).unwrap_or(0) as i32);
        config.set_profiles(model(rows));
        let account = self.ui.global::<Account>();
        account.set_here(self.has_account() && { let st = self.st.borrow(); !st.kids && !st.locked });
        account.set_plan(self.plan_status().unwrap_or_default());
        account.set_free(self.is_free());
        account.set_sure(false);
        self.show_user();
    }
    /// The profile in that position, if it belongs to the person using the device.
    pub fn profile_at(&self, i: usize) -> Option<Profile> {
        match self.tiles().into_iter().nth(i)? { Tile::Own { seat, profile, shut: false, .. } if seat == self.store.seat() => Some(profile), _ => None }
    }
    pub fn pick_profile(self: &Rc<Self>, i: usize) {
        match self.tiles().into_iter().nth(i) {
            None => {}
            Some(Tile::Own { shut: true, seat, .. }) => if let Some(n) = self.store_of(&seat).ok().and_then(|s| room(&seat, &s)) { self.say_full(n) },
            Some(Tile::Own { seat, email, profile: p, .. }) => {
                let here = { let st = self.st.borrow(); seat == self.store.seat() && st.profile == p.id && !st.locked };
                if p.locked && !here { self.people.asked.replace(seat); self.ask(Ask::Enter(p.id), &self.title(&p, &email)) } else { self.enter_as(&seat, p.id) }
            }
            Some(Tile::Away(email)) => self.ask_member(&email),
        }
    }
    fn is_free(&self) -> bool { matches!(plan_in(&self.store).level.as_str(), "" | "free") }
    fn say_full(&self, room: usize) {
        let t = self.ui.global::<Str>();
        self.say(if self.is_free() { t.get_profiles_plan().replace("{}", crate::cloud::SITE) } else { t.get_profiles_full().replace("{}", &room.to_string()) }.into());
    }
    // ---- Pictures ----
    pub fn avatars(&self) -> i64 { slint::Model::row_count(&self.ui.global::<Avatars>().get_all()) as i64 }
    /// It works from the first screen too, for any profile that can be opened from here. One with a PIN asks for it first.
    pub fn change_avatar(self: &Rc<Self>, i: usize) {
        let Some(Tile::Own { seat, email, profile: p, shut: false }) = self.tiles().into_iter().nth(i) else { return };
        let here = { let st = self.st.borrow(); seat == self.store.seat() && !st.locked };
        self.people.asked.replace(seat);
        if p.locked && !here { self.ask(Ask::Avatar(p.id), &self.title(&p, &email)) } else { self.offer_avatars(p.id) }
    }
    pub fn offer_avatars(&self, profile: i64) {
        let Ok(store) = self.store_of(&self.people.asked.borrow()) else { return };
        let Some(p) = store.profiles().unwrap_or_default().into_iter().find(|p| p.id == profile) else { return };
        self.people.avatar.set(profile);
        let title = self.title(&p, &store.account().email);
        let g = self.ui.global::<Avatars>();
        g.set_at(p.avatar.clamp(0, self.avatars()) as i32);
        g.set_initial(initial(&title));
        g.set_color(p.color as i32);
        g.set_title(title);
        g.set_open(true);
    }
    pub fn set_avatar(&self, n: i32) {
        self.ui.global::<Avatars>().set_open(false);
        if let Ok(s) = self.store_of(&self.people.asked.borrow()) { let _ = s.set_avatar(self.people.avatar.get(), i64::from(n)); }
        self.show_profiles();
    }

    /// The PIN asked for on the way in may belong to another account.
    pub fn opens(&self, profile: i64, pin: &str) -> bool { self.store_of(&self.people.asked.borrow()).is_ok_and(|s| s.check_pin(profile, pin).unwrap_or(false)) }
    pub fn enter_asked(self: &Rc<Self>, profile: i64) { let seat = self.people.asked.take(); self.enter_as(&seat, profile) }
    pub fn enter_as(self: &Rc<Self>, seat: &str, profile: i64) {
        if let Err(e) = self.sit(seat) { self.say(e.to_string().into()); return }
        self.enter(profile);
    }
    /// It can be opened from outside, as when tapping the widget: not with a PIN nor without a plan.
    pub fn is_open(&self, seat: &str, profile: i64) -> bool { self.tiles().iter().any(|t| matches!(t, Tile::Own { seat: s, profile: p, shut: false, .. } if s == seat && p.id == profile && !p.locked)) }

    /// Another account signs in as the owner of the device: everything of the previous one is erased, except what belongs to the device.
    pub fn vacate(self: &Rc<Self>) -> Result<(), Error> {
        if self.st.borrow().playing.is_some() { self.close_player() }
        self.leave_room();
        let profiles = self.store.profiles()?;
        crate::offline::erase_all(&self.store, None);
        // Those of the previous family used this device because of that account.
        for seat in seats(&self.dir) {
            if let (Some(c), Some(token)) = (self.client(), settings::secret_of(&seat, TOKEN)) { self.anyway(async move { c.logout(&token).await }, |_, r| if let Err(e) = r { note!("sign out: {e}") }); }
            if let Err(e) = self.empty_seat(&seat) { note!("family: {e}") }
        }
        self.forget_running();
        self.store.clear_person(&DEVICE)?;
        for n in crate::account::shared_keys() { let _ = settings::set_secret(n, ""); }
        for p in &profiles { let _ = settings::set_secret(&crate::account::token_name(p.id), ""); }
        // Their lists carry their passwords in the addresses.
        let lists = self.dir.join("lists");
        self.runtime().spawn_blocking(move || { let _ = std::fs::remove_dir_all(lists); });
        // The language stays until the settings of the account arrive.
        let mine = { let st = self.st.borrow(); let s = &st.settings; settings::Settings { language: s.language.clone(), audio: s.audio, audio2: s.audio2, subtitles: s.subtitles, subtitles2: s.subtitles2, volume: s.volume, fit: s.fit, external_player: s.external_player.clone(), ..Default::default() } };
        self.store.set_setting(1, "settings", &mine)?;
        self.read_shared();
        self.plan_bells();
        self.people.fresh.set(true);
        self.st.borrow_mut().locked = true;
        self.load_profile();
        self.go(Page::Profiles);
        Ok(())
    }
    /// What the previous person left running no longer reaches the screen.
    fn forget_running(&self) {
        self.turn.set(self.turn.get() + 1);
        self.clock.reset();
        self.cloud.reset();
        self.channels.reset();
        self.offline.reset();
        self.syncing.set(false);
        let mut st = self.st.borrow_mut();
        st.trakt_busy = false; st.trakt_code = None; st.giving = None; st.open = None; st.profile = 1;
    }
    /// Changes person: database, keys and everything held in memory.
    pub fn sit(self: &Rc<Self>, seat: &str) -> Result<(), Error> {
        if seat == self.store.seat() { return Ok(()) }
        self.store_of(seat)?;
        let Some(at) = self.store.find(seat) else { return Ok(()) };
        if self.st.borrow().playing.is_some() { self.close_player() }
        self.leave_room();
        self.save_time();
        settings::set_seat(seat);
        self.store.now.set(at);
        self.forget_running();
        self.read_shared();
        self.show_user();
        self.next_download();
        self.sync_account();
        self.fetch_plan();
        Ok(())
    }
    /// Someone in the family signs in here for the first time: their password is needed.
    fn ask_member(&self, email: &str) {
        self.people.asked.replace(seat_of(email));
        self.open_account(crate::cloud::step::MEMBER);
        self.ui.global::<Account>().set_email(email.into());
    }
    /// Their password is right.
    pub fn welcome_member(self: &Rc<Self>, email: &str, token: &str, keys: &sync::Keys) -> Result<(), Error> {
        let seat = seat_of(email);
        let store = self.store_of(&seat)?;
        let first = store.account().email != email;
        store.set_account(&sync::State { email: email.into(), joining: true, first, ..Default::default() })?;
        let bad = |e: String| Error::Storage(e);
        settings::set_secret_of(&seat, crate::cloud::CIPHER, &sync::hex(&keys.cipher)).map_err(|e| bad(e.to_string()))?;
        settings::set_secret_of(&seat, TOKEN, token).map_err(|e| bad(e.to_string()))?;
        self.sit(&seat)?;
        self.people.fresh.set(true);
        self.enter(1);
        Ok(())
    }
    /// Their data is here. If it brings no add-ons the default ones are installed, and a PIN is offered: other people use this device.
    pub fn settle_member(self: &Rc<Self>) {
        if !self.people.fresh.replace(false) { return }
        if self.st.borrow().addons.is_empty() { self.put_defaults() } else { let _ = self.store.set_setting(1, "defaults-installed", &true); }
        if !self.is_guest() { return }
        let all = self.store.profiles().unwrap_or_default();
        if all.iter().any(|p| p.id == 1 && !p.locked) && self.page() == Page::Home { self.ask(Ask::New(1), &nick(&self.store.account().email)) }
    }
    /// Erases the downloads, keys and database of a guest who is not using the device now.
    fn empty_seat(&self, seat: &str) -> Result<(), Error> {
        let open = self.store.get(seat).cloned();
        let store = match &open { Some(s) => s.clone(), None => Arc::new(Store::open(&file(&self.dir, seat))?) };
        crate::offline::erase_all(&store, None);
        for n in crate::account::shared_keys().chain([TOKEN, crate::cloud::CIPHER]) { let _ = settings::set_secret_of(seat, n, ""); }
        for p in store.profiles().unwrap_or_default() { let _ = settings::set_secret_of(seat, &crate::account::token_name(p.id), ""); }
        store.close()?;
        let io = |e: std::io::Error| Error::Storage(e.to_string());
        std::fs::remove_dir_all(folder(&self.dir, seat)).map_err(io)?;
        // An open seat stays reserved in case they come back: it is opened again with an empty file.
        if open.is_some() { std::fs::create_dir_all(folder(&self.dir, seat)).map_err(io)?; store.reopen(&file(&self.dir, seat))?; }
        Ok(())
    }
    /// They are no longer signed in here. With `erase` nothing of theirs is left; otherwise, entering the password again is enough.
    pub fn leave_seat(self: &Rc<Self>, erase: bool) {
        let seat = self.seat();
        if seat.is_empty() { return }
        self.people.fresh.set(false);
        if let Err(e) = self.sit("") { note!("family: {e}"); return }
        if erase && let Err(e) = self.empty_seat(&seat) { note!("family: {e}") }
        self.plan_bells();
        self.st.borrow_mut().locked = true;
        self.load_profile();
        self.go(Page::Profiles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everyone_has_their_own_place() {
        assert_eq!(nick("ana.perez+tv@correo.es"), "Ana.perez");
        assert_eq!(seat_of(" Ana@Correo.es "), seat_of("ana@correo.es"));
        assert_ne!(seat_of("ana@correo.es"), seat_of("leo@correo.es"));
        let (a, b) = (Arc::new(Store::in_memory().unwrap()), Arc::new(Store::in_memory().unwrap()));
        let held = Held::new(a);
        let _ = held.all[1].set(("leo".into(), b));
        held.set_setting(1, "x", &1).unwrap();
        held.now.set(held.find("leo").unwrap());
        assert_eq!((held.seat(), held.setting::<i32>(1, "x").unwrap(), held.main().setting::<i32>(1, "x").unwrap()), ("leo", None, Some(1)));
        held.set_setting(1, "x", &2).unwrap();
        held.now.set(0);
        assert_eq!(held.setting::<i32>(1, "x").unwrap(), Some(1));
    }
    #[test]
    fn services_see_every_person() {
        let dir = std::env::temp_dir().join(format!("lumbra-people-{}", std::process::id()));
        std::fs::create_dir_all(folder(&dir, "leo")).unwrap();
        drop(Store::open(&file(&dir, "leo")).unwrap());
        assert_eq!(seats(&dir), ["leo"]);
        assert_eq!(files(&dir), [dir.join("lumbra.db"), dir.join("people").join("leo").join("lumbra.db")]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
