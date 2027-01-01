//! Lumbra account in the app: signing in, creating it and keeping the devices up to date.
use crate::account::shared_keys;
use crate::app::App;
use crate::settings::{self, Key};
use crate::*;
use crate::people;
use lumbra_core::sync::{self, Client, State};
use lumbra_core::{Error, time};
use slint::{ComponentHandle, SharedString, TimerMode};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Account server, set at build time. Without it, the app shows none of this.
const SERVER: Option<&str> = option_env!("LUMBRA_ACCOUNTS");
pub fn server() -> Option<String> {
    #[cfg(feature = "script")]
    if let Ok(s) = std::env::var("LUMBRA_ACCOUNTS") { return Some(s) }
    SERVER.filter(|s| !s.is_empty()).map(Into::into)
}
/// Where the plan is seen and changed.
pub const SITE: &str = "fosfo.tv/account";
pub const TOKEN: &str = "cuenta-pase";
pub const CIPHER: &str = "cuenta-cifrado";
/// How often it checks for something to send, and how often it asks for what the others have.
const LOOK: Duration = Duration::from_secs(20);
const PULL: i64 = 300;
/// The most that signing out waits for the last changes to be sent.
const LAST: Duration = Duration::from_secs(8);
const MIN_PASSWORD: usize = 10;

/// Screens of the account panel; the numbers are those of `AccountPanel`.
pub mod step { pub const LOGIN: i32 = 0; pub const FORGOT: i32 = 3; pub const RESET: i32 = 4; pub const PASSWORD: i32 = 5; pub const DELETE: i32 = 6; /** Someone in the family, on another person's device. */ pub const MEMBER: i32 = 7; }

#[derive(Default)]
pub struct Cloud {
    clock: slint::Timer, busy: Cell<bool>, again: Cell<bool>,
    /// Last sync failure, to show it in Settings.
    trouble: RefCell<SharedString>,
    /// Email while waiting for the code.
    email: RefCell<String>,
    /// Email told that signing in erases what the previous person has here.
    warned: RefCell<String>,
}
impl Cloud { pub fn reset(&self) { self.busy.take(); self.again.take(); self.trouble.take(); } }
fn session() -> Option<(String, [u8; 32])> { Some((settings::secret(TOKEN)?, sync::from_hex(&settings::secret(CIPHER)?)?)) }
use crate::device::name as device;
fn names() -> Vec<&'static str> { shared_keys().collect() }

impl App {
    pub fn has_account(&self) -> bool { settings::secret(TOKEN).is_some() }
    /// Account token, or empty.
    pub fn token(&self) -> String { settings::secret(TOKEN).unwrap_or_default() }
    pub fn client(&self) -> Option<Client> { Some(Client::new(self.http.clone(), &server()?)) }

    pub fn start_cloud(self: &Rc<Self>) {
        if server().is_none() { return }
        self.ui.global::<Account>().set_available(true);
        self.show_user();
        self.cloud.clock.start(TimerMode::Repeated, LOOK, || crate::app::with(|a| {
            a.gate();
            if a.store.is_pending() || time::now() - a.store.account().last > PULL { a.sync_account(); a.fetch_plan() }
        }));
        self.gate();
        self.sync_account();
        self.fetch_plan();
    }
    // ---- Signing in is required ----
    /// The owner of the device has not signed in. A copy built without a server asks for nothing.
    pub fn needs_account(&self) -> bool { server().is_some() && settings::secret_of("", TOKEN).is_none() }
    /// The app is waiting for someone to sign in, and nothing else works.
    pub fn is_shut(&self) -> bool { self.ui.global::<Account>().get_must() }
    /// Asks for the account if there is none. The guide asks for the language first, and what is playing is not interrupted: the clock tries again.
    pub fn gate(&self) {
        if self.is_shut() || !self.needs_account() || self.page() == Page::Player || self.ui.global::<Welcome>().get_open() { return }
        self.shut();
    }
    pub fn shut(&self) {
        self.ui.global::<Account>().set_must(true);
        self.open_account(step::LOGIN);
    }
    /// Back, without having signed in.
    pub fn leave_gate(&self) {
        let g = self.ui.global::<Account>();
        if g.get_step() != step::LOGIN { g.set_error("".into()); g.set_step(step::LOGIN) }
        else if self.ui.global::<Welcome>().get_open() { g.set_must(false); g.set_open(false) }
        else if cfg!(target_os = "android") { crate::device::screen(crate::device::Screen::Leave) }
    }
    /// Accounts are created on the website. A TV may have no browser, so the address is shown too.
    pub fn sign_up(&self) {
        let g = self.ui.global::<Account>();
        g.set_note(self.ui.global::<Str>().get_account_site().replace("{}", SITE).into());
        crate::extra::open_page(&format!("https://{SITE}#new"));
    }
    /// The second tap signs out.
    pub fn sign_out(self: &Rc<Self>) {
        let g = self.ui.global::<Account>();
        if !g.get_sure() { g.set_sure(true); return }
        g.set_sure(false);
        self.account_action(Key::Logout);
    }
    /// Sends and fetches what is missing. If one is already running, it repeats when it finishes.
    pub fn sync_account(self: &Rc<Self>) {
        let (Some(client), Some((token, key))) = (self.client(), session()) else { return };
        if self.cloud.busy.replace(true) { self.cloud.again.set(true); return }
        let (store, seat) = (self.store.clone(), self.seat());
        self.task(async move {
            let done = client.sync(&store, &token, &key, &names(), &|n| settings::secret_of(&seat, n)).await?;
            // Here and not on the screen: someone else may have taken over, and these keys would not arrive again.
            if settings::secret_of(&seat, TOKEN).as_ref() == Some(&token) { for s in &done.secrets { let _ = settings::set_secret_of(&seat, &s.name, &s.value); } }
            Ok::<_, Error>(done)
        }, |a, r| {
            a.cloud.busy.set(false);
            // They signed out in the meantime.
            if !a.has_account() { return }
            let t = a.ui.global::<Str>();
            let trouble = match r {
                Ok(done) => {
                    if done.changed || !done.secrets.is_empty() { a.refresh_all() }
                    a.settle_member();
                    SharedString::default()
                }
                Err(Error::Unauthorized) => { a.forget_session(); a.leave_seat(false); a.say(t.get_account_lost()); a.gate(); if a.is_guest() { SharedString::default() } else { t.get_account_lost() } }
                Err(e) => { note!("account: {e}"); a.account_error(&e) }
            };
            *a.cloud.trouble.borrow_mut() = trouble;
            if a.page() == Page::Settings { a.show_settings() }
            if a.cloud.again.replace(false) { a.sync_account() }
        });
    }
    /// The plan, which may have changed on the website, and who is in the family of the device's account.
    pub fn fetch_plan(self: &Rc<Self>) {
        let mut all = vec![(String::new(), self.store.main().clone())];
        if self.is_guest() { all.push((self.seat(), self.store.clone())) }
        for (seat, store) in all {
            let (Some(client), Some(token)) = (self.client(), settings::secret_of(&seat, TOKEN)) else { continue };
            let with = token.clone();
            self.anyway(async move { client.plan(&token).await }, move |a, r| match r {
                Ok(p) => {
                    if settings::secret_of(&seat, TOKEN).as_ref() != Some(&with) || people::plan_in(&store) == p { return }
                    people::keep_plan(&store, &p);
                    match a.page() { Page::Settings => a.show_settings(), Page::Profiles => a.show_profiles(), _ => {} }
                }
                Err(e) => note!("plan: {e}"),
            });
        }
    }
    /// Name of the plan and what it gives. Nothing while there are no plans.
    pub fn plan_status(&self) -> Option<SharedString> {
        let (t, p) = (self.ui.global::<Str>(), people::plan_in(&self.store));
        if !p.on { return None }
        Some(match p.level.as_str() {
            "plus" => "Plus".into(),
            "member" if p.of.as_deref() == Some("plus") => "Plus".into(),
            "family" | "member" => t.get_plan_family(),
            "trial" => t.get_plan_trial().replace("{}", &p.days(time::now() * 1000).to_string()).into(),
            _ => t.get_plan_free().replace("{}", &p.limit.to_string()).into(),
        })
    }
    /// Something has arrived from another device: it is read again without moving the user from where they are.
    fn refresh_all(self: &Rc<Self>) {
        let profiles = self.store.profiles().unwrap_or_default();
        let gone = !profiles.iter().any(|p| p.id == self.st.borrow().profile);
        self.read_shared();
        if gone { let mut st = self.st.borrow_mut(); st.profile = 1; st.locked = true }
        if gone { self.load_profile(); if self.page() != Page::Player { self.go(Page::Profiles) } return }
        self.reload_settings();
        match self.page() {
            Page::Home => self.load_home(),
            Page::Library => self.load_library(),
            Page::Tv => self.load_live(None),
            Page::Profiles => self.show_profiles(),
            Page::Addons => self.show_addons(),
            Page::Details => self.show_detail(),
            _ => {}
        }
    }

    // ---- Settings ----
    /// Account email, for "More".
    pub fn show_user(&self) { self.ui.global::<Account>().set_user(if self.has_account() { self.store.account().email.into() } else { "".into() }) }
    /// From "More": sign in, or the account settings.
    pub fn show_account(self: &Rc<Self>) { if self.has_account() { self.enter_section(Page::Settings) } else { self.open_account(step::LOGIN) } }
    /// Text of the account row: when it synced or what is failing.
    pub fn account_status(&self) -> SharedString {
        let t = self.ui.global::<Str>();
        if self.cloud.busy.get() { return t.get_syncing() }
        let trouble = self.cloud.trouble.borrow().clone();
        if !trouble.is_empty() { return trouble }
        match self.store.account().last { 0 => t.get_syncing(), n => match (time::now() - n) / 60 { 0 => t.get_synced_now(), m if m < 60 => format!("{m} min").into(), m => format!("{} h", m / 60).into() } }
    }
    pub fn account_action(self: &Rc<Self>, key: Key) {
        match key {
            Key::Account if self.has_account() => self.sync_account(),
            Key::Account => self.open_account(step::LOGIN),
            // A TV may have no browser: the address is shown in the row.
            Key::Plan => { crate::extra::open_page(&format!("https://{SITE}")); }
            Key::Password => self.open_account(step::PASSWORD),
            Key::Delete => self.open_account(step::DELETE),
            // What was not sent yet is sent first: it is erased if someone else signs in.
            Key::Logout if self.store.is_pending() && !self.cloud.busy.get() => {
                let (Some(client), Some((token, key))) = (self.client(), session()) else { return self.leave_account() };
                self.cloud.busy.set(true);
                let (store, seat) = (self.store.clone(), self.seat());
                self.task(async move {
                    let names = names();
                    let read = |n: &str| settings::secret_of(&seat, n);
                    tokio::time::timeout(LAST, client.sync(&store, &token, &key, &names, &read)).await.unwrap_or(Err(Error::Timeout))
                }, |a, r| {
                    if let Err(e) = r { note!("sign out: {e}") }
                    a.cloud.busy.set(false);
                    a.leave_account();
                });
                if self.page() == Page::Settings { self.show_settings() }
            }
            Key::Logout => self.leave_account(),
            _ => {}
        }
    }
    fn leave_account(self: &Rc<Self>) {
        if let (Some(c), Some((token, _))) = (self.client(), session()) { self.task(async move { c.logout(&token).await }, |_, r| if let Err(e) = r { note!("sign out: {e}") }) }
        self.forget_session();
        self.leave_seat(true);
        self.show_user();
        self.gate();
    }
    /// The data stays on the device in case they come back; it just stops syncing. If someone else signs in, `vacate` erases it.
    fn forget_session(&self) {
        let _ = settings::set_secret(TOKEN, "");
        let _ = settings::set_secret(CIPHER, "");
        self.cloud.again.set(false);
        self.cloud.trouble.take();
        people::keep_plan(&self.store, &Default::default());
    }
    /// What is here belongs to a different account. Without one, it is joined with the first that signs in.
    fn is_someone_else(&self, email: &str) -> bool { let had = self.store.account().email; !had.is_empty() && had != email }
    /// Stores a key and records it for the other devices.
    pub fn save_secret(&self, name: &str, value: &str) -> bool {
        let ok = settings::set_secret(name, value).is_ok();
        if ok { let _ = self.store.touch_secret(name); }
        ok
    }

    // ---- Panel ----
    pub fn open_account(&self, to: i32) {
        let g = self.ui.global::<Account>();
        g.set_email(self.store.account().email.into());
        self.cloud.warned.take();
        g.set_error("".into());
        g.set_note("".into());
        g.set_busy(false);
        g.set_step(to);
        g.set_open(true);
    }
    fn account_error(&self, e: &Error) -> SharedString {
        let t = self.ui.global::<Str>();
        match e {
            Error::Service(c) => match c.as_str() {
                "credenciales" => t.get_account_bad(), "codigo" => t.get_account_code(), "correo" => t.get_account_mail(), "espera" => t.get_account_wait(), "lleno" => t.get_account_full(), "aparatos" => t.get_account_devices().replace("{}", SITE).into(), _ => t.get_account_server(),
            },
            Error::Network(_) | Error::Timeout => t.get_account_offline(),
            _ => t.get_account_server(),
        }
    }
    /// Performs the step and leaves the panel on the next one, or shows what failed.
    pub fn submit_account(self: &Rc<Self>, now: i32, first: &str, second: &str) {
        let (g, t) = (self.ui.global::<Account>(), self.ui.global::<Str>());
        let Some(client) = self.client() else { return };
        if g.get_busy() { return }
        // A password may start or end with a space.
        let (first, second) = (if now >= step::PASSWORD { first } else { first.trim() }.to_string(), second.to_string());
        let writes_new = matches!(now, step::RESET | step::PASSWORD);
        if writes_new && second.chars().count() < MIN_PASSWORD { g.set_error(t.get_account_short()); return }
        if matches!(now, step::LOGIN | step::FORGOT) { *self.cloud.email.borrow_mut() = first.to_lowercase(); }
        if matches!(now, step::PASSWORD | step::DELETE) { *self.cloud.email.borrow_mut() = self.store.account().email; }
        if now == step::MEMBER { *self.cloud.email.borrow_mut() = g.get_email().to_lowercase(); }
        let email = self.cloud.email.borrow().clone();
        // Another account was in use here: signing in erases it, so it is said first and the second time goes ahead.
        if matches!(now, step::LOGIN | step::RESET) && self.is_someone_else(&email) && *self.cloud.warned.borrow() != email {
            self.cloud.warned.replace(email);
            g.set_error(t.get_account_other());
            return;
        }
        let lang = self.st.borrow().settings.language.clone();
        let token = session().map(|s| s.0).unwrap_or_default();
        g.set_error("".into());
        g.set_busy(true);
        self.task(async move {
            // Computing the keys takes about a second.
            let derive = |pass: String| { let e = email.clone(); async move { tokio::task::spawn_blocking(move || sync::keys(&e, &pass)).await.map_err(|e| Error::Storage(e.to_string())) } };
            let device = device();
            Ok::<_, Error>(match now {
                step::LOGIN => { let k = derive(second).await?; (Some(client.login(&email, &k, &device).await?), Some(k)) }
                step::MEMBER => { let k = derive(first).await?; (Some(client.login(&email, &k, &device).await?), Some(k)) }
                step::FORGOT => { client.forgot(&email, &lang).await?; (None, None) }
                step::RESET => { let k = derive(second).await?; (Some(client.reset(&email, &k, &first, &device).await?), Some(k)) }
                step::PASSWORD => { let (old, new) = (derive(first).await?, derive(second).await?); client.password(&token, &old, &new).await?; (None, Some(new)) }
                _ => { client.remove(&token, &derive(first).await?).await?; (None, None) }
            })
        }, move |a, r| {
            let (g, t) = (a.ui.global::<Account>(), a.ui.global::<Str>());
            g.set_busy(false);
            let (token, keys) = match r {
                Ok(v) => v,
                Err(Error::Unauthorized) => { a.forget_session(); g.set_open(false); a.leave_seat(false); a.say(t.get_account_lost()); a.show_settings(); a.gate(); return }
                Err(e) => { g.set_error(a.account_error(&e)); return }
            };
            match now {
                step::FORGOT => { g.set_step(step::RESET); return }
                step::DELETE => { a.forget_session(); let _ = a.store.set_account(&State { email: a.store.account().email, ..State::default() }); a.leave_seat(true); a.say(t.get_account_deleted()) }
                step::MEMBER => {
                    let (Some(token), Some(k)) = (token, keys) else { g.set_error(t.get_account_server()); return };
                    let email = a.cloud.email.borrow().clone();
                    if let Err(e) = a.welcome_member(&email, &token, &k) { note!("family: {e}"); g.set_error(t.get_key_unsaved()); return }
                    g.set_open(false);
                    return;
                }
                step::PASSWORD => {
                    if let Some(k) = keys { let _ = settings::set_secret(CIPHER, &sync::hex(&k.cipher)); }
                    // What is encrypted is sent again with the new password.
                    let have: Vec<&str> = names().into_iter().filter(|n| settings::secret(n).is_some()).collect();
                    let _ = a.store.touch_sealed(&have);
                    a.say(t.get_account_changed());
                    a.sync_account();
                }
                _ => {
                    let (Some(token), Some(k)) = (token, keys) else { g.set_error(t.get_account_server()); return };
                    let email = a.cloud.email.borrow().clone();
                    let first = a.store.account().email != email;
                    if a.is_someone_else(&email) && let Err(e) = a.vacate() { note!("account: {e}"); g.set_error(t.get_key_unsaved()); return }
                    let saved = a.store.set_account(&State { email, joining: true, first, ..State::default() }).is_ok()
                        && settings::set_secret(CIPHER, &sync::hex(&k.cipher)).is_ok() && settings::set_secret(TOKEN, &token).is_ok();
                    if !saved { a.forget_session(); g.set_error(t.get_key_unsaved()); return }
                    if g.get_must() { g.set_must(false); a.ui.global::<Welcome>().set_step(1) }
                    a.say(t.get_account_in());
                    // It was not loaded while the account was missing.
                    if a.page() == Page::Home { a.load_home() }
                    a.sync_account();
                    a.fetch_plan();
                }
            }
            g.set_open(false);
            a.show_settings();
            if a.page() == Page::Profiles { a.show_profiles() }
            a.gate();
        });
    }
}
