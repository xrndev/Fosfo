//! Reminders of guide programmes: just before they start, inside the app if it is being looked at and through the system otherwise.
use crate::app::{App, app, model};
use crate::shelf::Card;
use crate::*;
use lumbra_core::store::Store;
use lumbra_core::time;
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Image, Timer, TimerMode};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

const KEY: &str = "bells";
/// Seconds before the start. The inside one goes first and, if shown, removes the system's.
const INSIDE: i64 = 150;
const OUTSIDE: i64 = 110;
/// System reminders at a time.
const MANY: usize = 40;

/// Programme to remind about, with its channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bell { pub id: String, pub kind: String, pub name: String, pub poster: Option<String>, pub title: String, pub start: i64, pub end: i64 }
impl Bell { fn card(&self) -> Card { Card { id: self.id.clone(), kind: self.kind.clone(), name: self.name.clone(), poster: self.poster.clone(), ..Default::default() } } }

/// Reminder given by the system. `line`: what opens when it is pressed.
#[derive(Debug, PartialEq)]
pub struct Due { pub at: i64, pub title: String, pub text: String, pub line: String }

#[derive(Default)]
pub struct Bells { clock: Timer, asked: RefCell<Option<Card>> }

pub fn of(store: &Store, profile: i64) -> Vec<Bell> { store.setting(profile, KEY).ok().flatten().unwrap_or_default() }
/// Those of all profiles without a PIN, which is what anyone can read.
fn due(seat: &str, store: &Store, now: i64) -> Vec<Due> {
    let mut all: Vec<Due> = store.profiles().unwrap_or_default().iter().filter(|p| !p.locked).flat_map(|p| of(store, p.id).into_iter().map(|b| Due {
        at: b.start - OUTSIDE, title: b.title.clone(), text: format!("{} · {}", crate::channels::hour(b.start, store.offset()), b.name), line: crate::going::line(seat, p.id, &b.card()),
    })).filter(|d| d.at > now).collect();
    all.sort_by_key(|d| d.at);
    all
}

impl App {
    /// Sets or removes the reminder of a programme. True if it ends up set.
    pub fn toggle_bell(self: &Rc<Self>, b: Bell) -> bool {
        let (profile, now) = (self.st.borrow().profile, time::now());
        let mut all = of(&self.store, profile);
        all.retain(|x| x.end > now);
        let had = all.iter().position(|x| x.id == b.id && x.start == b.start);
        match had { Some(i) => { all.remove(i); } None => all.push(b) }
        if let Err(e) = self.store.set_setting(profile, KEY, &all) { note!("reminders: {e}") }
        self.plan_bells();
        had.is_none()
    }
    /// Leaves the pending ones set in the system and watches the profile's while the app is open.
    pub fn plan_bells(&self) {
        let mut all: Vec<Due> = self.stores().iter().flat_map(|(seat, s)| due(seat, s, time::now())).collect();
        all.sort_by_key(|d| d.at);
        all.truncate(MANY);
        self.runtime().spawn_blocking(move || crate::notices::plan(&all));
        let some = !of(&self.store, self.st.borrow().profile).is_empty();
        if some { self.bells.clock.start(TimerMode::Repeated, Duration::from_secs(15), || if let Some(a) = app() { a.check_bells() }) } else { self.bells.clock.stop() }
    }
    fn check_bells(self: &Rc<Self>) {
        let (profile, now) = { let st = self.st.borrow(); if st.locked || st.kids { return } (st.profile, time::now()) };
        let mut all = of(&self.store, profile);
        let Some(i) = all.iter().position(|b| now >= b.start - INSIDE && now < b.end) else { return };
        // If the app is not being looked at, the system gives it.
        if !crate::device::watched() { return }
        let b = all.remove(i);
        if let Err(e) = self.store.set_setting(profile, KEY, &all) { note!("reminders: {e}"); return }
        self.plan_bells();
        self.forget_slots();
        let t = self.ui.global::<Str>();
        let text = format!("{} · {}", crate::channels::hour(b.start, self.store.offset()), b.title);
        let g = self.ui.global::<CardMenu>();
        // While watching something, typing or with another panel open, it does not interrupt.
        if self.page() == Page::Player || g.get_open() || self.ui.global::<Browse>().get_open() || self.ui.global::<Fix>().get_open() || self.ui.global::<Ui>().get_typing() { self.say(format!("{text} · {}", b.name).into()); return }
        g.set_title(text.into());
        g.set_image(Image::default());
        g.set_actions(model(vec![Action { id: "bell".into(), name: t.invoke_watch_on(b.name.as_str().into()), active: false }, Action { id: "close".into(), name: t.get_close(), active: true }]));
        self.bells.asked.replace(Some(b.card()));
        g.set_open(true);
    }
    /// "Watch" was chosen in the reminder.
    pub fn answer_bell(self: &Rc<Self>) { if let Some(c) = self.bells.asked.take() { self.open_item(c) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_is_left() {
        let s = Store::in_memory().unwrap();
        let b = |t: &str, start| Bell { id: "m3u:1:2".into(), kind: "tv".into(), name: "Canal".into(), poster: None, title: t.into(), start, end: start + 60 };
        s.set_setting(1, KEY, &vec![b("Luego", 90_000), b("Antes", 50_000), b("Ya", 1_100)]).unwrap();
        let d = due("", &s, 1_000);
        assert_eq!(d.iter().map(|d| (d.title.as_str(), d.at)).collect::<Vec<_>>(), [("Antes", 50_000 - OUTSIDE), ("Luego", 90_000 - OUTSIDE)]);
        assert!(d[0].line.starts_with("1\tm3u:1:2\ttv\t"));
    }
}
