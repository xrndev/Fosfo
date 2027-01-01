//! "TV" screen: channels of the M3U lists, their guide and the profile's favourites.
use crate::app::{App, Open, app, model};
use crate::bells::{self, Bell};
use crate::*;
use lumbra_core::addon::Meta;
use lumbra_core::guide::{Guide, Show};
use lumbra_core::m3u::{self, List};
use lumbra_core::store::LibraryItem;
use lumbra_core::time;
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// Extra rows that keep their logo above and below.
const NEAR: usize = 12;
/// Channels remembered as watched, and seconds needed on one.
const LATELY: usize = 20;
const STAY: u64 = 15;
/// Programmes shown at most when searching.
const HITS: usize = 100;

/// What each profile remembers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Last { url: String, group: Option<String>, #[serde(default)] only: bool,
    /// The hourly guide is shown.
    #[serde(default)] grid: bool }

#[derive(Default, Clone, Copy, PartialEq)]
enum Program { #[default] Waiting, Without, Ready, Failed }

#[derive(Default)]
struct Now {
    last: Last, list: Option<Arc<List>>, guide: Option<Arc<Guide>>, program: Program,
    query: String, shown: Vec<usize>,
    /// Programmes found when searching: they take the last rows, and `shown` holds the channel of each one.
    hits: Vec<Show>, kept: HashSet<String>, rows: Rc<VecModel<Channel>>,
    /// Visible rows and those that already have a logo or have requested it.
    view: (usize, usize), logos: HashSet<usize>,
    /// They change when another list opens and when the rows are rebuilt.
    epoch: u64, filled: u64,
    /// Options of the list are being chosen, not of the group.
    lists: bool,
    /// Channel being watched, and position in the list of the one that will start once pressing stops.
    on: String, aim: Option<usize>,
    grid: Grid,
}
/// Hourly guide, in seconds: midnight from which the screen's minutes are counted, first visible hour and chosen point.
#[derive(Default)]
struct Grid { base: i64, from: i64, cursor: i64, done: HashSet<usize>, bells: Vec<Bell> }
#[derive(Default)]
pub struct Channels { st: RefCell<Now>, clock: Timer, still: Timer, seek: Timer, typing: Timer, soon: Timer, stay: Timer }
impl Channels { /** Someone else: their lists and channels are different. */ pub fn reset(&self) { let mut n = self.st.borrow_mut(); let rows = n.rows.clone(); rows.set_vec(vec![]); *n = Now { rows, epoch: n.epoch + 1, filled: n.filled + 1, ..Default::default() }; } }

pub fn hour(at: i64, offset: i64) -> String { let t = (at + offset).rem_euclid(86_400); format!("{}:{:02}", t / 3600, t % 3600 / 60) }

fn bell_of(c: &m3u::Channel, s: &Show) -> Bell {
    let m = c.meta();
    Bell { id: m.id, kind: m.kind, name: m.name, poster: m.poster, title: s.title.clone(), start: s.start, end: s.end }
}
fn letter(name: &str) -> SharedString { name.chars().find(|c| c.is_alphanumeric()).unwrap_or(' ').to_uppercase().to_string().into() }

/// Puts what that channel is showing in the row.
fn program(guide: Option<&Arc<Guide>>, c: &m3u::Channel, now: i64, offset: i64, row: &mut Channel) {
    let (on, next) = guide.map(|g| g.at(&c.tvg, &c.name, now)).unwrap_or_default();
    row.now = on.map_or("", |s| &s.title).into();
    row.time = on.map(|s| format!("{}–{}", hour(s.start, offset), hour(s.end, offset))).unwrap_or_default().into();
    row.progress = on.map_or(0.0, |s| (now - s.start) as f32 / (s.end - s.start).max(1) as f32);
    // Only the next few hours: tomorrow is not "later".
    row.next = next.filter(|s| s.start < now + 12 * 3600).map(|s| format!("{}  {}", hour(s.start, offset), s.title)).unwrap_or_default().into();
}

/// Puts a programme found by searching in the row.
fn hit(s: &Show, day: &str, bells: &[Bell], id: &str, now: i64, offset: i64, row: &mut Channel) {
    row.found = true;
    row.later = s.start > now;
    row.now = s.title.as_str().into();
    row.time = format!("{}–{}", hour(s.start, offset), hour(s.end, offset)).into();
    row.next = format!("{day}  {}", row.time).into();
    row.progress = if row.later { 0.0 } else { (now - s.start) as f32 / (s.end - s.start).max(1) as f32 };
    row.bell = bells.iter().any(|b| b.id == id && b.start == s.start);
}

/// The half hour that moment falls in, in local time.
fn half(at: i64, offset: i64) -> i64 { (at + offset).div_euclid(1800) * 1800 - offset }
/// Programmes of a channel in the visible hours.
fn slots(guide: Option<&Arc<Guide>>, c: &m3u::Channel, g: &Grid, span: i64) -> ModelRc<Slot> {
    let minute = |at: i64| ((at - g.base).div_euclid(60)) as i32;
    model(guide.map_or(&[][..], |x| x.between(&c.tvg, &c.name, g.from, g.from + span)).iter()
        .map(|s| Slot { title: s.title.as_str().into(), start: minute(s.start), end: minute(s.end), bell: g.bells.iter().any(|b| b.id == c.id && b.start == s.start) }).collect())
}

impl App {
    fn lists(&self) -> Vec<(String, String)> { self.st.borrow().addons.iter().filter(|a| a.enabled && m3u::is_list(&a.url)).map(|a| (a.url.clone(), a.manifest.name.clone())).collect() }
    /// Opens a list: the requested one, the last one the profile watched or the first.
    pub fn load_live(self: &Rc<Self>, want: Option<&str>) {
        let profile = self.st.borrow().profile;
        let lists = self.lists();
        let g = self.ui.global::<Live>();
        g.set_has(!lists.is_empty());
        let mut last: Last = self.store.setting(profile, "live").ok().flatten().unwrap_or_default();
        if let Some(w) = want { last = Last { url: w.into(), ..Default::default() } }
        if !lists.iter().any(|l| l.0 == last.url) { last = Last { url: lists.first().map(|l| l.0.clone()).unwrap_or_default(), ..Default::default() } }
        let (epoch, same) = {
            let n = &mut *self.channels.st.borrow_mut();
            n.epoch += 1;
            n.kept = self.store.library(profile).unwrap_or_default().into_iter().filter(|i| i.kind == "tv").map(|i| i.id).collect();
            let same = n.list.is_some() && n.last == last;
            if !same { (n.list, n.guide, n.program, n.query) = (None, None, Program::Waiting, String::new()) }
            n.last = last.clone();
            (n.epoch, same)
        };
        if lists.is_empty() { self.fill_live(true); return }
        self.save_live();
        self.fill_live(!same);
        g.set_loading(!same);
        let (http, client, url) = (self.http.clone(), self.addon.clone(), last.url);
        self.task(async move { client.lists.get(&http, &url).await }, move |a, r| {
            if a.channels.st.borrow().epoch != epoch { return }
            a.ui.global::<Live>().set_loading(false);
            match r {
                Ok(l) => {
                    let new = { let n = &mut *a.channels.st.borrow_mut(); let new = n.list.as_ref().is_none_or(|o| !Arc::ptr_eq(o, &l)); n.list = Some(l); if n.last.group.as_ref().is_some_and(|g| !n.list.as_ref().is_some_and(|l| l.groups.contains(g))) { n.last.group = None } new };
                    a.renew_list();
                    if new { a.fill_live(!same) }
                    a.load_program(epoch);
                }
                Err(e) => { note!("channels: {e}"); a.ui.global::<Live>().set_empty(a.ui.global::<Str>().get_offline()); }
            }
        });
        self.tick_live();
    }
    /// If the list now brings films, or no longer does, the add-ons must be told.
    fn renew_list(&self) {
        let changed = {
            let (n, st) = (self.channels.st.borrow(), self.st.borrow());
            let Some((l, old)) = n.list.as_ref().zip(st.addons.iter().find(|a| a.url == n.last.url)) else { return };
            let has = |m: &lumbra_core::addon::Manifest| m.catalogs.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
            l.manifest(&old.url, old.manifest.name.clone()).ok().filter(|m| m.types != old.manifest.types || has(m) != has(&old.manifest)).map(|m| (old.url.clone(), m))
        };
        if let Some((url, m)) = changed { let _ = self.store.save_addon(&url, &m); self.reload_addons() }
    }
    /// What is on changes even if nobody touches anything.
    fn tick_live(&self) {
        self.channels.clock.start(TimerMode::Repeated, Duration::from_secs(30), || if let Some(a) = app() { if a.page() == Page::Tv || a.ui.global::<Live>().get_tuned() { a.show_live() } else { a.channels.clock.stop() } });
    }
    fn load_program(self: &Rc<Self>, epoch: u64) {
        let url = self.channels.st.borrow().last.url.clone();
        let own = self.guides().remove(&url);
        let (http, client) = (self.http.clone(), self.addon.clone());
        self.task(async move { client.lists.guide(&http, &url, own.as_deref()).await }, move |a, r| {
            {
                let n = &mut *a.channels.st.borrow_mut();
                if n.epoch != epoch { return }
                (n.guide, n.program) = match r { Ok(Some(g)) => (Some(g), Program::Ready), Ok(None) => (None, Program::Without), Err(e) => { note!("guide: {e}"); (None, Program::Failed) } };
            }
            a.forget_slots();
            a.note_live();
            a.show_live();
            a.find_programs();
        });
    }
    /// Guides added by the user, per list. Like the lists, they belong to all profiles.
    fn guides(&self) -> HashMap<String, String> { self.store.setting(1, "guides").ok().flatten().unwrap_or_default() }
    fn save_live(&self) { let _ = self.store.set_setting(self.st.borrow().profile, "live", &self.channels.st.borrow().last); }

    /// Rebuilds the rows with what was chosen. `top`: goes back to the top.
    fn fill_live(self: &Rc<Self>, top: bool) {
        let g = self.ui.global::<Live>();
        {
            let n = &mut *self.channels.st.borrow_mut();
            n.hits.clear();
            n.shown = n.list.as_ref().map(|l| l.find(n.last.group.as_deref(), &n.query, n.last.only.then_some(&n.kept))).unwrap_or_default();
            let rows: Vec<Channel> = n.list.iter().flat_map(|l| n.shown.iter().map(|i| &l.channels[*i])).map(|c| Channel {
                name: c.name.as_str().into(), group: c.group.as_str().into(), letter: letter(&c.name), kept: n.kept.contains(&c.id), ..Default::default()
            }).collect();
            n.rows = Rc::new(VecModel::from(rows));
            n.logos.clear();
            n.grid.done.clear();
            n.filled += 1;
            g.set_rows(n.rows.clone().into());
            let last = n.shown.len().saturating_sub(1) as i32;
            g.set_pick(if top { 0 } else { g.get_pick().min(last) });
            g.set_query(n.query.as_str().into());
            let t = self.ui.global::<Str>();
            g.set_empty(if n.last.only && n.kept.is_empty() { t.get_no_favourites() } else { t.get_nothing_found() });
        }
        if top { g.set_pos(0.0); g.set_reset(!g.get_reset()) }
        self.note_live();
        self.show_live();
        self.find_programs();
    }
    /// Searches the guide for the typed text, once typing stops, and puts what it finds below the channels.
    fn find_programs(&self) {
        { let n = self.channels.st.borrow(); if n.query.trim().chars().count() < 3 || n.program != Program::Ready { self.channels.seek.stop(); return } }
        self.channels.seek.start(TimerMode::SingleShot, Duration::from_millis(250), || {
            let Some(a) = app() else { return };
            let (list, guide, among, query, filled) = {
                let n = a.channels.st.borrow();
                let (Some(l), Some(g)) = (n.list.clone(), n.guide.clone()) else { return };
                let among = l.find(n.last.group.as_deref(), "", n.last.only.then_some(&n.kept));
                (l, g, among, n.query.clone(), n.filled)
            };
            // A large guide has hundreds of thousands of programmes.
            a.task(async move { tokio::task::spawn_blocking(move || list.programs(&guide, &among, &query, time::now(), HITS)).await.unwrap_or_default() }, move |a, found| {
                {
                    let n = &mut *a.channels.st.borrow_mut();
                    if n.filled != filled || found.is_empty() || !n.hits.is_empty() { return }
                    let Some(l) = &n.list else { return };
                    for (i, s) in found {
                        let c = &l.channels[i];
                        n.rows.push(Channel { name: c.name.as_str().into(), group: c.group.as_str().into(), letter: letter(&c.name), found: true, ..Default::default() });
                        n.shown.push(i);
                        n.hits.push(s);
                    }
                }
                a.note_live();
                a.show_live();
            });
        });
    }
    fn note_live(&self) {
        let (g, t) = (self.ui.global::<Live>(), self.ui.global::<Str>());
        let lists = self.lists();
        let n = self.channels.st.borrow();
        let program = match n.program { Program::Waiting => t.get_guide_waiting(), Program::Without => t.get_guide_without(), Program::Failed => t.get_guide_failed(), Program::Ready => "".into() };
        let searching = !n.query.trim().is_empty();
        g.set_guided(n.program == Program::Ready);
        g.set_note([t.invoke_channels((n.shown.len() - n.hits.len()) as i32), program].iter().filter(|s| !s.is_empty() && n.list.is_some()).map(|s| s.as_str()).collect::<Vec<_>>().join(" · ").into());
        let chip = |id: &str, name: SharedString, active| Action { id: id.into(), name, active };
        let mut chips = Vec::new();
        if lists.len() > 1 { chips.push(chip("list", lists.iter().find(|l| l.0 == n.last.url).map_or("", |l| &l.1).into(), false)) }
        if n.list.as_ref().is_some_and(|l| l.groups.len() > 1) { chips.push(chip("group", format!("{}: {}", t.get_group(), n.last.group.as_deref().map_or(t.get_any(), Into::into)).into(), n.last.group.is_some())) }
        if n.program == Program::Ready && !searching { chips.push(chip("grid", t.get_grid(), n.last.grid)) }
        if n.list.as_ref().is_some_and(|l| l.has_films()) { chips.push(chip("films", t.get_films(), false)) }
        // Searching shows a list: the programmes found are from any time.
        g.set_grid(n.last.grid && n.program == Program::Ready && !searching);
        chips.extend([chip("only", t.get_favourites(), n.last.only), chip("add", t.get_list_add(), false), chip("guide", t.get_guide(), false), chip("remove", t.get_list_remove(), false)]);
        g.set_chips(model(chips));
    }
    /// Updates the visible rows: current programme, next one and logos.
    fn show_live(self: &Rc<Self>) {
        let (offset, now) = (self.store.offset(), time::now());
        let language = self.st.borrow().settings.language.clone();
        let (grid, span) = { let g = self.ui.global::<Live>(); (g.get_grid(), i64::from(g.get_span().max(30)) * 60) };
        {
            let n = &mut *self.channels.st.borrow_mut();
            // What is already over is not shown.
            let first = half(now, offset);
            n.grid.cursor = n.grid.cursor.max(now);
            if grid && n.grid.from < first { n.grid.from = first; n.grid.done.clear() }
            let Some(list) = &n.list else { return };
            let (from, to) = (n.view.0, (n.view.0 + n.view.1).min(n.shown.len()));
            for i in from..to {
                let (c, Some(mut row)) = (&list.channels[n.shown[i]], n.rows.row_data(i)) else { continue };
                let old = row.clone();
                match (i + n.hits.len()).checked_sub(n.shown.len()).and_then(|h| n.hits.get(h)) {
                    Some(s) => hit(s, &crate::dates::short(&language, crate::dates::day(s.start, offset), crate::dates::day(now, offset)), &n.grid.bells, &c.id, now, offset, &mut row),
                    None => program(n.guide.as_ref(), c, now, offset, &mut row),
                }
                let fill = grid && n.grid.done.insert(i);
                if fill { row.slots = slots(n.guide.as_ref(), c, &n.grid, span) }
                if fill || row != old { n.rows.set_row_data(i, row) }
            }
            let keep = from.saturating_sub(NEAR)..to + NEAR;
            let far: Vec<usize> = n.logos.iter().copied().filter(|i| !keep.contains(i)).collect();
            for i in far { n.logos.remove(&i); if let Some(mut r) = n.rows.row_data(i) { r.logo = Image::default(); n.rows.set_row_data(i, r) } }
        }
        if grid { self.show_hours() }
        self.show_on();
        // The logos, when the list stops: none are requested when passing quickly.
        self.channels.still.start(TimerMode::SingleShot, Duration::from_millis(140), || if let Some(a) = app() { a.load_logos() });
    }
    fn load_logos(self: &Rc<Self>) {
        let (filled, wanted) = {
            let n = &mut *self.channels.st.borrow_mut();
            let Some(list) = &n.list else { return };
            let range = n.view.0..(n.view.0 + n.view.1).min(n.shown.len());
            let wanted: Vec<(usize, String)> = range.filter(|i| !n.logos.contains(i)).filter_map(|i| Some((i, list.channels[n.shown[i]].meta().poster?))).collect();
            n.logos.extend(wanted.iter().map(|w| w.0));
            (n.filled, wanted)
        };
        let k = self.ui.window().scale_factor().clamp(1.0, 2.0);
        for (i, url) in wanted {
            let images = self.images();
            self.task(async move { tokio::time::timeout(crate::images::TIMEOUT, images.load(&url, (72.0 * k) as u32, (48.0 * k) as u32)).await }, move |a, r| {
                let n = a.channels.st.borrow();
                if n.filled != filled || !n.logos.contains(&i) { return }
                if let (Ok(Ok(b)), Some(mut row)) = (r, n.rows.row_data(i)) { row.logo = Image::from_rgb8(b); n.rows.set_row_data(i, row) }
            });
        }
    }

    pub fn see_live(self: &Rc<Self>, first: i32, count: i32) {
        self.channels.st.borrow_mut().view = (first.max(0) as usize, count.clamp(1, 60) as usize);
        self.show_live();
    }
    pub fn find_live(self: &Rc<Self>, q: &str) {
        let many = { let n = &mut *self.channels.st.borrow_mut(); n.query = q.into(); n.list.as_ref().is_some_and(|l| l.channels.len() > 1500) };
        // Rebuilding thousands of rows on every letter stutters: wait for typing to stop.
        if !many { self.fill_live(true); return }
        self.channels.typing.start(TimerMode::SingleShot, Duration::from_millis(220), || if let Some(a) = app() { a.fill_live(true) });
    }
    pub fn play_live(self: &Rc<Self>, i: i32) {
        if self.press_hit(i) { return }
        let (meta, same) = { let n = self.channels.st.borrow(); let Some(c) = n.list.as_ref().and_then(|l| l.channels.get(*n.shown.get(i as usize)?)) else { return }; (c.meta(), c.id == n.on) };
        // From the quick list, the one already being watched is not opened again.
        if same && self.page() == Page::Player { return }
        self.open_channel(meta);
    }
    /// If that row is a programme that has not started yet, sets or removes its reminder.
    fn press_hit(self: &Rc<Self>, i: i32) -> bool {
        let bell = {
            let n = self.channels.st.borrow();
            let i = i.max(0) as usize;
            let Some(s) = (i + n.hits.len()).checked_sub(n.shown.len()).and_then(|h| n.hits.get(h)).filter(|s| s.start > time::now()) else { return false };
            let Some(c) = n.list.as_ref().and_then(|l| l.channels.get(*n.shown.get(i)?)) else { return false };
            bell_of(c, s)
        };
        self.set_bell(bell);
        true
    }
    fn set_bell(self: &Rc<Self>, b: Bell) {
        let t = self.ui.global::<Str>();
        let (when, title) = (hour(b.start, self.store.offset()), b.title.clone());
        let on = self.toggle_bell(b);
        self.say(if on { t.invoke_bell_on(format!("{when} · {title}").into()) } else { t.get_bell_off() });
        self.forget_slots();
        self.show_live();
    }
    /// Starts a channel. If another was already being watched, without leaving the player.
    pub fn open_channel(self: &Rc<Self>, meta: Meta) {
        if self.st.borrow().kids { return }
        {
            let mut st = self.st.borrow_mut();
            st.detail_epoch += 1;
            st.resume_at = None;
            st.trail.clear();
            st.open = Some(Open { meta, ..Default::default() });
        }
        if self.page() == Page::Player { self.ui.global::<Live>().set_zapping(true); self.switch_channel() } else { self.watch(None, true) }
    }
    /// A video has opened: if it is a live channel, prepares its information and its list.
    pub fn tuned(self: &Rc<Self>, meta: &Meta, live: bool) {
        let live = live && m3u::is_list(&meta.id);
        let known = {
            let n = &mut *self.channels.st.borrow_mut();
            n.on = if live { meta.id.clone() } else { String::new() };
            n.aim = None;
            n.list.as_ref().is_some_and(|l| l.spot(&meta.id).is_some())
        };
        let g = self.ui.global::<Live>();
        g.set_tuned(live);
        g.set_on(Channel { name: meta.name.as_str().into(), ..Default::default() });
        if !live { self.channels.stay.stop(); return }
        if known { self.show_on(); self.tick_live() } else {
            // It was opened from the home screen: its list has not been read yet.
            let url = self.st.borrow().addons.iter().find(|a| a.enabled && m3u::is_list(&a.url) && a.manifest.provides("meta", &meta.kind, &meta.id)).map(|a| a.url.clone());
            if let Some(u) = url { self.load_live(Some(&u)) }
        }
        // Passing through a channel is not watching it.
        self.channels.stay.start(TimerMode::SingleShot, Duration::from_secs(STAY), || if let Some(a) = app() { a.remember_channel() });
    }
    /// The player has closed.
    pub fn untuned(&self) {
        { let n = &mut *self.channels.st.borrow_mut(); (n.on, n.aim) = (String::new(), None); }
        self.channels.soon.stop();
        self.channels.stay.stop();
        let g = self.ui.global::<Live>();
        g.set_tuned(false);
        g.set_zapping(false);
    }
    /// What the channel being watched, or the one about to start, is showing.
    fn show_on(&self) {
        let g = self.ui.global::<Live>();
        if !g.get_tuned() { return }
        let n = self.channels.st.borrow();
        let Some((l, i)) = n.list.as_ref().and_then(|l| Some((l, n.aim.or_else(|| l.spot(&n.on))?))) else { return };
        let c = &l.channels[i];
        let mut row = Channel { name: c.name.as_str().into(), group: c.group.as_str().into(), kept: n.kept.contains(&c.id), ..Default::default() };
        program(n.guide.as_ref(), c, time::now(), self.store.offset(), &mut row);
        g.set_on(row);
        g.set_at(n.shown.iter().position(|s| *s == i).map_or(-1, |p| p as i32));
    }
    /// Goes to the next or previous channel of those being looked at. With several presses only the last one opens.
    pub fn zap(self: &Rc<Self>, step: i32) {
        let name = {
            let n = &mut *self.channels.st.borrow_mut();
            let Some(l) = &n.list else { return };
            let Some(from) = n.aim.or_else(|| l.spot(&n.on)) else { return };
            // The list's stand-alone videos are skipped.
            let own = &n.shown[..n.shown.len() - n.hits.len()];
            let all: Vec<usize> = if own.contains(&from) { own.to_vec() } else { (0..l.channels.len()).collect() };
            let all: Vec<usize> = all.into_iter().filter(|i| *i == from || l.channels[*i].live()).collect();
            let Some(p) = all.iter().position(|i| *i == from) else { return };
            let to = all[(p as i32 + step).rem_euclid(all.len() as i32) as usize];
            n.aim = Some(to);
            l.channels[to].name.clone()
        };
        self.ui.global::<Playback>().set_title(name.into());
        self.show_on();
        self.show_controls();
        self.channels.soon.start(TimerMode::SingleShot, Duration::from_millis(450), || if let Some(a) = app() {
            let meta = { let n = &mut *a.channels.st.borrow_mut(); let Some(i) = n.aim.take() else { return }; n.list.as_ref().filter(|l| l.channels[i].id != n.on).map(|l| l.channels[i].meta()) };
            if let Some(m) = meta { a.open_channel(m) }
        });
    }
    fn remember_channel(&self) {
        let Some(m) = self.st.borrow().playing.as_ref().map(|p| p.wanted.meta.clone()) else { return };
        if m.id != self.channels.st.borrow().on { return }
        let mut all = self.last_channels();
        all.retain(|c| c.id != m.id);
        all.insert(0, LibraryItem { id: m.id, kind: m.kind, name: m.name, poster: m.poster });
        all.truncate(LATELY);
        let _ = self.store.set_setting(self.st.borrow().profile, "live-last", &all);
    }
    fn last_channels(&self) -> Vec<LibraryItem> { self.store.setting(self.st.borrow().profile, "live-last").ok().flatten().unwrap_or_default() }
    /// Channels for the home screen: the profile's favourites or the last ones watched, if their list is still installed.
    pub fn home_channels(&self, st: &crate::app::State, kept: bool) -> Vec<LibraryItem> {
        let lists: Vec<_> = st.addons.iter().filter(|a| a.enabled && !st.kids && m3u::is_list(&a.url)).collect();
        if lists.is_empty() { return vec![] }
        let mut all: Vec<LibraryItem> = if kept { self.store.library(st.profile).unwrap_or_default() } else { self.store.setting(st.profile, "live-last").ok().flatten().unwrap_or_default() };
        // The films in the lists are not channels.
        all.retain(|c| c.kind != crate::app::FILES && m3u::is_list(&c.id) && lists.iter().any(|a| a.manifest.provides("meta", &c.kind, &c.id)));
        all
    }
    pub fn keep_live(self: &Rc<Self>, i: i32) {
        if self.press_hit(i) { return }
        let only = {
            let n = &mut *self.channels.st.borrow_mut();
            let Some(c) = n.list.as_ref().and_then(|l| l.channels.get(*n.shown.get(i as usize)?)) else { return };
            let m = c.meta();
            let kept = match self.store.toggle_library(self.st.borrow().profile, &LibraryItem { id: m.id.clone(), kind: m.kind, name: m.name, poster: m.poster }) { Ok(k) => k, Err(e) => { note!("favourites: {e}"); return } };
            if kept { n.kept.insert(m.id); } else { n.kept.remove(&m.id); }
            if let Some(mut r) = n.rows.row_data(i as usize) { r.kept = kept; n.rows.set_row_data(i as usize, r) }
            n.last.only
        };
        if only { self.fill_live(false) }
    }
    /// Only the favourites.
    pub fn only_kept(self: &Rc<Self>) { self.channels.st.borrow_mut().last.only = true; self.save_live(); self.fill_live(true) }
    /// Buttons at the top.
    pub fn act_live(self: &Rc<Self>, id: &str) {
        match id {
            "grid" => {
                { let n = &mut *self.channels.st.borrow_mut(); n.last.grid = !n.last.grid; n.grid = Grid { cursor: time::now(), ..Default::default() }; }
                self.save_live();
                self.note_live();
                self.forget_slots();
                self.show_live();
            }
            "only" => { { let l = &mut self.channels.st.borrow_mut().last; l.only = !l.only; } self.save_live(); self.fill_live(true) }
            "films" => { let url = self.channels.st.borrow().last.url.clone(); self.browse_films(&url) }
            "remove" => {
                let url = self.channels.st.borrow().last.url.clone();
                let at = self.st.borrow().addons.iter().position(|a| a.url == url);
                if let Some(i) = at { self.remove_addon(i) }
                let mut g = self.guides();
                if g.remove(&url).is_some() { let _ = self.store.set_setting(1, "guides", &g); }
                self.load_live(None);
            }
            _ => {
                let (names, now) = {
                    let mut n = self.channels.st.borrow_mut();
                    n.lists = id == "list";
                    if n.lists { let l = self.lists(); (l.iter().map(|l| l.1.as_str().into()).collect::<Vec<SharedString>>(), l.iter().position(|l| l.0 == n.last.url).unwrap_or(0)) }
                    else {
                        let Some(l) = &n.list else { return };
                        (std::iter::once(self.ui.global::<Str>().get_any()).chain(l.groups.iter().map(|g| g.as_str().into())).collect(), n.last.group.as_ref().and_then(|g| l.groups.iter().position(|x| x == g)).map_or(0, |i| i + 1))
                    }
                };
                let g = self.ui.global::<Browse>();
                g.set_options(model(names));
                g.set_current(now as i32);
                g.set_open(true);
            }
        }
    }
    /// Option chosen in the panel opened by `act_live`.
    pub fn choose_live(self: &Rc<Self>, i: usize) {
        if self.channels.st.borrow().lists { if let Some(l) = self.lists().get(i) { self.load_live(Some(&l.0)) } return }
        { let n = &mut *self.channels.st.borrow_mut(); n.last.group = i.checked_sub(1).and_then(|i| n.list.as_ref()?.groups.get(i).cloned()); }
        self.save_live();
        self.fill_live(true);
    }
    // ---- Hourly guide ----
    /// The programmes of each channel have to be looked up again.
    pub fn forget_slots(&self) {
        let bells = bells::of(&self.store, self.st.borrow().profile);
        let n = &mut *self.channels.st.borrow_mut();
        n.grid.done.clear();
        n.grid.bells = bells;
        let (offset, now) = (self.store.offset(), time::now());
        if n.grid.base == 0 { n.grid.base = crate::dates::day(now, offset) * 86_400 - offset; n.grid.cursor = now }
    }
    /// Hours at the top and what is said about the chosen programme.
    fn show_hours(&self) {
        let (g, offset, now) = (self.ui.global::<Live>(), self.store.offset(), time::now());
        let n = self.channels.st.borrow();
        let minute = |at: i64| ((at - n.grid.base).div_euclid(60)) as i32;
        g.set_from(minute(n.grid.from));
        g.set_cursor(minute(n.grid.cursor));
        g.set_now_at(minute(now));
        g.set_marks(model((0..g.get_span() as i64 / 30).map(|i| hour(n.grid.from + i * 1800, offset).into()).collect()));
        g.set_day(crate::dates::short(&self.st.borrow().settings.language, crate::dates::day(n.grid.from, offset), crate::dates::day(now, offset)).into());
        let about = n.list.as_ref().zip(n.guide.as_ref()).and_then(|(l, gd)| {
            let c = &l.channels[*n.shown.get(g.get_pick().max(0) as usize)?];
            let s = gd.between(&c.tvg, &c.name, n.grid.cursor, n.grid.cursor + 1).first()?;
            Some((format!("{}–{}  {}", hour(s.start, offset), hour(s.end, offset), s.title), s.start > now, n.grid.bells.iter().any(|b| b.id == c.id && b.start == s.start)))
        });
        let (text, later, bell) = about.unwrap_or_default();
        g.set_about(text.into());
        g.set_later(later);
        g.set_bell(bell);
    }
    pub fn look_grid(&self) { if self.ui.global::<Live>().get_grid() { self.show_hours() } }
    /// Goes to the next or previous programme of the chosen channel. False if there are no more backwards.
    pub fn move_grid(self: &Rc<Self>, by: i32) -> bool {
        let (offset, now) = (self.store.offset(), time::now());
        let g = self.ui.global::<Live>();
        let span = i64::from(g.get_span().max(30)) * 60;
        let moved = {
            let n = &mut *self.channels.st.borrow_mut();
            let first = half(now, offset);
            let at = n.grid.cursor;
            let to = {
                let Some((l, gd)) = n.list.as_ref().zip(n.guide.as_ref()) else { return false };
                let Some(c) = n.shown.get(g.get_pick().max(0) as usize).map(|i| &l.channels[*i]) else { return false };
                if by > 0 {
                    // Past the last known thing there is nothing to choose.
                    let end = gd.between(&c.tvg, &c.name, at, at + 1).first().map_or(at + 1800, |s| s.end);
                    if gd.between(&c.tvg, &c.name, end, end + 6 * 3600).is_empty() { return true }
                    end
                } else {
                    let start = gd.between(&c.tvg, &c.name, at, at + 1).first().map_or(at, |s| s.start);
                    if start <= now.max(first) { return false }
                    gd.between(&c.tvg, &c.name, start - 1, start).first().map_or(start - 1800, |s| s.start).max(first)
                }
            };
            // In the one already started, the point is now: so going up and down shows what is on at the same time.
            n.grid.cursor = if to <= now { now } else { to };
            let from = n.grid.from;
            if n.grid.cursor >= from + span || n.grid.cursor < from { n.grid.from = half(n.grid.cursor, offset).max(first) }
            n.grid.from != from
        };
        if moved { self.forget_slots(); self.show_live() } else { self.show_hours() }
        true
    }
    /// One screen of hours forwards or backwards; zero, now.
    pub fn jump_grid(self: &Rc<Self>, by: i32) {
        let (offset, now) = (self.store.offset(), time::now());
        let span = i64::from(self.ui.global::<Live>().get_span().max(30)) * 60;
        {
            let g = &mut self.channels.st.borrow_mut().grid;
            let first = half(now, offset);
            // The guide keeps two days.
            g.from = if by == 0 { first } else { (g.from + span * i64::from(by)).clamp(first, half(now + 2 * 86_400 - span, offset)) };
            g.cursor = g.from.max(now);
        }
        self.forget_slots();
        self.show_live();
    }
    /// Pressing a programme: if it has started, it plays; if not, its reminder is set or removed. `at`: its minute, or -1 for the chosen one.
    pub fn press_grid(self: &Rc<Self>, i: i32, at: i32) {
        let now = time::now();
        let bell = {
            let n = &mut *self.channels.st.borrow_mut();
            // The minute comes rounded down.
            if at >= 0 { n.grid.cursor = (n.grid.base + i64::from(at) * 60 + 59).max(now) }
            let t = n.grid.cursor;
            let Some(c) = n.list.as_ref().and_then(|l| l.channels.get(*n.shown.get(i as usize)?)) else { return };
            n.guide.as_ref().and_then(|g| g.between(&c.tvg, &c.name, t, t + 1).first()).filter(|s| s.start > now).map(|s| bell_of(c, s))
        };
        match bell { Some(b) => self.set_bell(b), None => self.play_live(i) }
    }

    /// Own guide for the open list; empty, it goes back to the one the list gives.
    pub fn set_guide(self: &Rc<Self>, address: &str) {
        let address = address.trim();
        if !address.is_empty() && !address.starts_with("http://") && !address.starts_with("https://") { self.say(self.ui.global::<Str>().get_guide_failed()); return }
        let (url, epoch) = { let mut n = self.channels.st.borrow_mut(); (n.guide, n.program) = (None, Program::Waiting); (n.last.url.clone(), n.epoch) };
        let mut g = self.guides();
        if address.is_empty() { g.remove(&url); } else { g.insert(url, address.into()); }
        let _ = self.store.set_setting(1, "guides", &g);
        self.note_live();
        self.show_live();
        self.load_program(epoch);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hours() { assert_eq!([(0, 3600), (86_340, 0), (1_800, -3600)].map(|(t, o)| super::hour(t, o)), ["1:00", "23:59", "23:30"]); }
    #[test]
    fn half_hours() { assert_eq!([(3_000, 0), (1_799, 0), (1_000, 20_700)].map(|(t, o)| super::half(t, o)), [1_800, 0, 900]); }
}
