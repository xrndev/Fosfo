//! Finding what to watch: home order, recommendations, calendar, search by person or genre, "What shall we watch?" and the yearly summary.
use crate::app::{App, Feed, Open, from_meta, model};
use crate::browse::Browsing;
use crate::settings;
use crate::shelf::{Card, Row};
use crate::*;
use lumbra_core::addon::Meta;
use lumbra_core::news::{self, Aired};
use lumbra_core::catalog::{self, Similar};
use lumbra_core::store::LibraryItem;
use lumbra_core::{Error, people, taste, time};
use slint::{ComponentHandle, Image, SharedString};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

/// Days shown by the upcoming episodes row and by the calendar.
const SOON: i64 = 14;
const CALENDAR: i64 = 120;
/// Titles per round in "What shall we watch?".
const DECK: usize = 16;

/// Puts the rows in the user's order and sets the hidden ones aside. A new one stays next to its usual neighbour.
pub fn arrange<T>(all: Vec<T>, id: impl Fn(&T) -> &str, order: &[String], hidden: &[String]) -> (Vec<T>, Vec<T>) {
    let mut shown: Vec<T> = Vec::new();
    let mut fresh: Vec<(Option<String>, T)> = Vec::new();
    let mut before: Option<String> = None;
    for x in all {
        let me = id(&x).to_string();
        if order.contains(&me) { shown.push(x) } else { fresh.push((before.clone(), x)) }
        before = Some(me);
    }
    shown.sort_by_key(|x| order.iter().position(|o| o == id(x)));
    for (after, x) in fresh {
        let at = after.and_then(|a| shown.iter().position(|s| id(s) == a)).map_or(0, |i| i + 1);
        shown.insert(at, x);
    }
    shown.into_iter().partition(|x| !hidden.iter().any(|h| h == id(x)))
}
/// Identifier of an add-on's row. The address may contain a key: it is not stored.
pub fn addon_row(url: &str, kind: &str, id: &str) -> String {
    use sha2::Digest;
    format!("addon:{}", &lumbra_core::download::hex(&sha2::Sha256::digest(format!("{url}|{kind}|{id}").as_bytes()))[..12])
}
fn same(a: &Row, b: &Row) -> bool { a.cards.len() == b.cards.len() && a.cards.iter().zip(&b.cards).all(|(x, y)| x.id == y.id && x.label == y.label && x.poster == y.poster) }
fn card(s: &Similar) -> Card { from_meta(&s.meta()) }
fn item_card(i: &LibraryItem) -> Card { Card { id: i.id.clone(), kind: i.kind.clone(), name: i.name.clone(), poster: i.poster.clone(), ..Default::default() } }
fn fold(s: &str) -> String { s.trim().chars().map(lumbra_core::lang::fold).collect() }

/// Episodes of a series on the same day, in a single card: "2×05" or "2×05–08".
fn grouped(aired: &[Aired], offset: i64) -> Vec<(i64, &Aired, String)> {
    let mut out: Vec<(i64, &Aired, u32)> = Vec::new();
    for a in aired {
        let d = dates::day(a.at, offset);
        match out.iter_mut().find(|o| o.0 == d && o.1.series == a.series && o.1.season == a.season) { Some(o) => o.2 = o.2.max(a.episode), None => out.push((d, a, a.episode)) }
    }
    out.into_iter().map(|(d, a, last)| { let e = format!("{}×{:02}", a.season, a.episode); (d, a, if last > a.episode { format!("{e}–{last:02}") } else { e }) }).collect()
}

/// Round of "What shall we watch?".
#[derive(Default)]
pub struct Choosing { who: Option<(i64, String)>, deck: Vec<Card>, at: usize, second: bool, liked: [HashSet<String>; 2], epoch: u64, people: Vec<(i64, String)>, seen: HashSet<String> }

impl App {
    // ---- Home order ----
    pub fn show_rows(&self) {
        let (shown, hidden) = { let st = self.st.borrow(); let all = self.all_feeds(&st); arrange(all, |f| &f.id, &st.settings.home_order, &st.settings.home_hidden) };
        let mut ids = Vec::new();
        let rows = shown.into_iter().map(|f| (f, true)).chain(hidden.into_iter().map(|f| (f, false))).enumerate()
            .map(|(i, (f, has))| { ids.push(f.id); ListRow { id: i as i32, name: f.title.into(), count: 0, has } }).collect();
        self.st.borrow_mut().row_ids = ids;
        let g = self.ui.global::<Services>();
        g.set_rows(model(rows));
    }
    fn change_rows(self: &Rc<Self>, f: impl FnOnce(&mut Vec<String>, &mut Vec<String>)) {
        {
            let st = &mut *self.st.borrow_mut();
            let (mut order, mut hidden) = (std::mem::take(&mut st.row_ids), std::mem::take(&mut st.settings.home_hidden));
            f(&mut order, &mut hidden);
            // What does not exist now, such as a removed platform, keeps its place for when it returns.
            order.extend(st.settings.home_order.iter().filter(|o| !order.contains(o)).cloned().collect::<Vec<_>>());
            st.settings.home_order = order;
            st.settings.home_hidden = hidden;
        }
        self.save_settings();
        self.show_rows();
    }
    pub fn toggle_row(self: &Rc<Self>, i: usize) {
        self.change_rows(|order, hidden| {
            if i >= order.len() { return }
            let id = order.remove(i);
            let last = order.iter().position(|o| hidden.contains(o)).unwrap_or(order.len());
            if hidden.contains(&id) { hidden.retain(|h| *h != id) } else { hidden.push(id.clone()) }
            order.insert(last, id);
        });
    }
    pub fn move_row(self: &Rc<Self>, i: usize, by: i32) {
        self.change_rows(|order, _| { let to = i as i32 + by; if i < order.len() && to >= 0 && (to as usize) < order.len() { order.swap(i, to as usize) } });
    }

    // ---- Computed home rows ----
    /// Changes a row only if it brings something different: that way its posters are not reloaded.
    pub fn put_row(self: &Rc<Self>, slot: usize, epoch: u64, row: Row) {
        {
            let st = &mut *self.st.borrow_mut();
            if st.home_epoch != epoch { return }
            if row.cards.is_empty() { st.home.rows.retain(|r| r.title != row.title); }
            else if st.home.rows.iter().chain(st.home_slots.get(slot).into_iter().flatten()).any(|r| r.title == row.title && same(r, &row)) { return }
            if let Some(s) = st.home_slots.get_mut(slot) { *s = Some(row) }
        }
        self.publish_home();
    }
    pub fn load_foryou(self: &Rc<Self>, slot: usize, epoch: u64, f: Feed, stored: Option<Vec<Similar>>, fresh: bool, then: Vec<(usize, String, LibraryItem)>) {
        if let Some(v) = stored { self.fill_foryou(slot, epoch, &f.title, &v) }
        if fresh { return }
        let (profile, kids, region) = { let st = self.st.borrow(); (st.profile, st.kids, settings::region(&st.settings.language)) };
        let (http, store) = (self.http.clone(), self.store.clone());
        self.task(async move {
            let v = taste::recommend(&http, &store, profile, region.1, kids).await?;
            // With an empty profile it is not stored, to try again as soon as something is watched.
            if !v.is_empty() { store.save_cache(&f.key, &serde_json::to_string(&v)?)?; }
            Ok::<_, Error>((v, f.title))
        }, move |a, r| {
            match r { Ok((v, title)) => a.fill_foryou(slot, epoch, &title, &v), Err(e) => note!("recommendations: {e}") }
            if !then.is_empty() && a.st.borrow().home_epoch == epoch { a.load_because(then, epoch) }
        });
    }
    fn fill_foryou(self: &Rc<Self>, slot: usize, epoch: u64, title: &str, v: &[Similar]) {
        let known: HashSet<String> = self.store.seeds(self.st.borrow().profile).unwrap_or_default().into_iter().map(|s| s.id).collect();
        let mut row = Row::new(title, v.iter().filter(|s| !known.contains(&s.id)).map(card).collect());
        row.more = row.cards.len() > 6;
        self.put_row(slot, epoch, row);
    }
    /// Similar to the last things watched. The details are already stored on disk. `all`: position of the row, its title and what it starts from.
    pub fn load_because(self: &Rc<Self>, all: Vec<(usize, String, LibraryItem)>, epoch: u64) {
        let (profile, kids, language) = { let st = self.st.borrow(); (st.profile, st.kids, settings::region(&st.settings.language).1) };
        // The start of "For you", which is what shows without scrolling the row.
        let shown: Vec<String> = { let st = self.st.borrow(); let title = self.ui.global::<Str>().get_foryou(); st.home.rows.iter().find(|r| r.title == title.as_str()).map(|r| r.cards.iter().take(12).map(|c| c.id.clone()).collect()).unwrap_or_default() };
        let (http, store) = (self.http.clone(), self.store.clone());
        self.task(async move {
            let known: HashSet<String> = store.seeds(profile).unwrap_or_default().into_iter().map(|s| s.id).chain(shown).collect();
            let c = catalog::Catalog::new(&http, &store, language);
            let (mut seen, mut out) = (known, Vec::new());
            for (slot, title, s) in all {
                match c.details(&s.id, s.kind == "series").await {
                    // What already appears in the first is not repeated in the second.
                    Ok(d) => { let v: Vec<Similar> = d.similar.into_iter().filter(|x| (!kids || x.kids) && seen.insert(x.id.clone())).take(30).collect(); out.push((slot, title, v)) }
                    Err(e) => note!("because you watched: {e}"),
                }
            }
            out
        }, move |a, v| for (slot, title, v) in v {
            // Four or five do not deserve a row.
            let mut row = Row::new(&title, if v.len() < 6 { vec![] } else { v.iter().map(card).collect() });
            row.more = row.cards.len() > 6;
            a.put_row(slot, epoch, row);
        });
    }
    pub fn load_soon(self: &Rc<Self>, slot: usize, epoch: u64, title: String) {
        self.upcoming(move |a, aired, own| {
            let (offset, language) = (a.store.offset(), a.st.borrow().settings.language.clone());
            let today = dates::day(time::now(), offset);
            // Only the first day of each series: the rest is in the calendar.
            let mut seen = HashSet::new();
            let cards = grouped(aired, offset).into_iter().filter(|(d, e, _)| *d <= today + SOON && seen.insert(e.series.clone()))
                .map(|(d, e, n)| soon_card(e, own, format!("{} · {n}", dates::short(&language, d, today)))).collect();
            a.put_row(slot, epoch, Row::new(&title, cards));
        });
    }
    /// Announced episodes, from today, of the series the profile follows.
    fn upcoming(self: &Rc<Self>, then: impl FnOnce(&Rc<App>, &[Aired], &[LibraryItem]) + Send + 'static) {
        let profile = self.st.borrow().profile;
        let own = self.store.followed(profile).unwrap_or_default();
        if own.is_empty() { then(self, &[], &own); return }
        let offset = self.store.offset();
        let since = dates::day(time::now(), offset) * 86_400 - offset;
        let ids: Vec<String> = own.iter().map(|i| i.id.clone()).collect();
        let (http, store) = (self.http.clone(), self.store.clone());
        self.task(async move { news::upcoming(&http, &store, &ids, since).await }, move |a, r| {
            if a.st.borrow().profile != profile { return }
            match r { Ok(v) => then(a, &v, &own), Err(e) => { note!("calendar: {e}"); then(a, &[], &own) } }
        });
    }

    // ---- Calendar ----
    pub fn load_calendar(self: &Rc<Self>) {
        let g = self.ui.global::<Catalog>();
        g.set_calendar_loading(true);
        self.upcoming(|a, aired, own| {
            let (offset, language) = (a.store.offset(), a.st.borrow().settings.language.clone());
            let today = dates::day(time::now(), offset);
            let mut rows: Vec<(i64, Vec<Card>)> = Vec::new();
            for (d, e, n) in grouped(aired, offset).into_iter().filter(|x| x.0 <= today + CALENDAR) {
                let c = soon_card(e, own, format!("{n} · {}", name_of(e, own)));
                match rows.last_mut().filter(|r| r.0 == d) { Some(r) => r.1.push(c), None => rows.push((d, vec![c])) }
            }
            let rows = rows.into_iter().map(|(d, c)| Row::new(&dates::long(&language, d, today), c)).collect();
            a.st.borrow_mut().calendar.set(rows);
            a.ui.global::<Catalog>().set_calendar_loading(false);
            a.refresh_posters(Page::Calendar);
        });
    }

    // ---- Search ----
    /// Adds rows to the current search. `rank` orders them: 0 genre, 1 exact person, 2 titles, 3 similar person.
    pub fn place_search(self: &Rc<Self>, epoch: u64, rank: u8, new: Vec<Row>) {
        {
            let st = &mut *self.st.borrow_mut();
            if st.search_epoch != epoch { return }
            let mut all = std::mem::take(&mut st.search.rows);
            // The previous search's results stay visible until something from this one arrives.
            if st.search_ranks.0 != epoch { all.clear(); st.search_ranks = (epoch, Default::default()) }
            let ranks = &mut st.search_ranks.1;
            all.retain(|r| ranks.get(&r.token) != Some(&rank));
            for r in &new { ranks.insert(r.token, rank); }
            all.extend(new);
            all.sort_by_key(|r| ranks.get(&r.token).copied().unwrap_or(2));
            st.search.set(all);
        }
        self.refresh_posters(Page::Search);
    }
    /// If the typed text is a genre or a film person, their titles.
    pub fn search_more(self: &Rc<Self>, epoch: u64, q: &str) {
        let (kids, language) = { let st = self.st.borrow(); (st.kids, st.settings.language.clone()) };
        let region = settings::region(&language);
        let wanted = fold(q);
        if let Some((code, name)) = catalog::genres(region.1).into_iter().find(|g| genre_fits(&g.1, &wanted)) {
            let (http, store) = (self.http.clone(), self.store.clone());
            self.task(async move { catalog::Catalog::new(&http, &store, region.1).browse_named(&catalog::Filter { genre: Some(code), kids, ..Default::default() }, None).await }, move |a, r| match r {
                Ok((v, _)) => a.place_search(epoch, 0, vec![Row::new(&name, v.iter().map(from_meta).collect())]),
                Err(e) => note!("genres: {e}"),
            });
        }
        // A name needs more letters, and nothing is asked while typing goes on.
        if kids || q.chars().count() < 4 { return }
        let (q, store) = (q.to_string(), self.store.clone());
        slint::Timer::single_shot(Duration::from_millis(500), move || crate::app::with(|a| {
            if a.st.borrow().search_epoch != epoch { return }
            let http = a.http.clone();
            let language = settings::region(&language).1;
            let wanted = fold(&q);
            a.task(async move {
                let key = format!("persona:{language}:{wanted}");
                if let Some((b, age)) = store.cached(&key)? && age < 14 * 86_400 { return Ok((serde_json::from_str::<Option<people::Person>>(&b)?, wanted)) }
                let p = people::find(&http, &q, language).await?;
                store.save_cache(&key, &serde_json::to_string(&p)?)?;
                Ok::<_, Error>((p, wanted))
            }, move |a, r| match r {
                Ok((Some(p), wanted)) if p.works.len() > 1 => a.place_search(epoch, if a.is_person(&p.name, &wanted) { 1 } else { 3 }, vec![Row::new(&p.name, p.works.iter().map(|w| from_meta(&w.meta())).collect())]),
                Ok(_) => {}
                Err(e) => note!("people: {e}"),
            });
        }));
    }
    /// The typed text is the first name or surname, and no title is called the same.
    fn is_person(&self, name: &str, wanted: &str) -> bool {
        let name = fold(name);
        name == wanted || name.ends_with(&format!(" {wanted}")) && !self.st.borrow().search.rows.iter().flat_map(|r| &r.cards).any(|c| fold(&c.name) == wanted)
    }
    /// What the microphone understood.
    pub fn heard(self: &Rc<Self>, text: &str) {
        if text.trim().is_empty() || self.st.borrow().locked { return }
        if self.page() != Page::Search { self.go(Page::Search) }
        self.ui.global::<Catalog>().set_heard(text.trim().into());
        self.find(text.trim().into());
    }

    // ---- What shall we watch? ----
    pub fn show_choose(&self) {
        let me = self.st.borrow().profile;
        let main = self.ui.global::<Str>().get_main_profile().to_string();
        // Those with a PIN are not offered: what they have saved would be seen.
        let people: Vec<(i64, String)> = self.store.profiles().unwrap_or_default().into_iter().filter(|p| p.id != me && !p.locked).map(|p| (p.id, if p.name.is_empty() { main.clone() } else { p.name })).collect();
        let g = self.ui.global::<Choose>();
        g.set_people(model(people.iter().map(|p| p.1.as_str().into()).chain([self.ui.global::<Str>().get_someone()]).collect()));
        { let c = &mut self.st.borrow_mut().choose; *c = Choosing { people, epoch: c.epoch + 1, ..Default::default() } }
        g.set_step(0);
        g.set_open(true);
    }
    /// Who with has been chosen: the first round is prepared.
    pub fn choose_with(self: &Rc<Self>, i: i32) {
        { let c = &mut self.st.borrow_mut().choose; c.who = c.people.get(i as usize).cloned(); }
        self.deal();
    }
    /// Deals another round with titles that have not come up.
    pub fn deal(self: &Rc<Self>) {
        let g = self.ui.global::<Choose>();
        g.set_loading(true);
        g.set_step(1);
        g.set_total(0);
        let (profiles, kids, region, seen, epoch) = {
            let st = &mut *self.st.borrow_mut();
            let c = &mut st.choose;
            c.epoch += 1;
            (c.at, c.second) = (0, false);
            c.liked = Default::default();
            c.deck.clear();
            let mut p = vec![(st.profile, st.kids)];
            if let Some((id, _)) = &c.who { p.push((*id, self.store.profiles().is_ok_and(|v| v.iter().any(|x| x.id == *id && x.kids)))) }
            let kids = p.iter().any(|x| x.1);
            (p, kids, settings::region(&st.settings.language), c.seen.clone(), c.epoch)
        };
        let (http, store) = (self.http.clone(), self.store.clone());
        self.task(async move {
            let mut piles: Vec<Vec<Card>> = Vec::new();
            let mut out = seen;
            for (p, _) in &profiles {
                out.extend(store.started(*p).unwrap_or_default());
                piles.push(taste::recommend(&http, &store, *p, region.1, kids).await.unwrap_or_default().iter().map(card).collect());
            }
            // What an adult has saved may not be for children.
            for (p, child) in &profiles { if *child || !kids { piles.push(store.library(*p).unwrap_or_default().iter().map(item_card).collect()) } }
            let filter = catalog::Filter { kids, ..Default::default() };
            piles.push(catalog::Catalog::new(&http, &store, region.1).browse_named(&filter, None).await.map(|r| r.0).unwrap_or_default().iter().map(from_meta).collect());
            mix(piles, &out, DECK)
        }, move |a, deck| {
            {
                let c = &mut a.st.borrow_mut().choose;
                if c.epoch != epoch { return }
                c.seen.extend(deck.iter().map(|d| d.id.clone()));
                c.deck = deck;
            }
            let g = a.ui.global::<Choose>();
            g.set_loading(false);
            a.show_vote();
        });
    }
    fn show_vote(self: &Rc<Self>) {
        let g = self.ui.global::<Choose>();
        let (card, next, at, total, epoch) = { let st = self.st.borrow(); let c = &st.choose; (c.deck.get(c.at).cloned(), c.deck.get(c.at + 1).and_then(|n| n.poster.clone()), c.at, c.deck.len(), c.epoch) };
        g.set_total(total as i32);
        g.set_index(at as i32);
        let Some(card) = card else { return };
        g.set_title(card.name.as_str().into());
        g.set_year(card.year.as_str().into());
        g.set_overview(self.told(&card).unwrap_or_default().into());
        if self.told(&card).is_none() { self.describe(&card, move |a, text| { let st = a.st.borrow(); if st.choose.epoch == epoch && st.choose.at == at { a.ui.global::<Choose>().set_overview(text.into()) } }) }
        g.set_image(Image::default());
        let k = self.ui.window().scale_factor().clamp(1.0, 2.0);
        let size = ((260.0 * k) as u32, (390.0 * k) as u32);
        let images = self.images();
        self.task(async move {
            let b = match &card.poster { Some(u) => images.load(u, size.0, size.1).await.ok(), None => None };
            (b, images, next)
        }, move |a, (b, images, next)| {
            { let st = a.st.borrow(); if st.choose.epoch != epoch || st.choose.at != at { return } }
            if let Some(b) = b { a.ui.global::<Choose>().set_image(Image::from_rgb8(b)) }
            // The next one, so that it appears at once.
            if let Some(u) = next { a.task(async move { let _ = images.load(&u, size.0, size.1).await; }, |_, ()| {}) }
        });
    }
    pub fn vote(self: &Rc<Self>, yes: bool) {
        let (done, second) = {
            let c = &mut self.st.borrow_mut().choose;
            let Some(card) = c.deck.get(c.at) else { return };
            let id = card.id.clone();
            if yes { c.liked[usize::from(c.second)].insert(id); }
            c.at += 1;
            (c.at >= c.deck.len(), c.second)
        };
        if !done { self.show_vote(); return }
        let g = self.ui.global::<Choose>();
        if second { self.agree() } else {
            let who = self.st.borrow().choose.who.as_ref().map(|w| w.1.clone());
            g.set_who(who.map_or(self.ui.global::<Str>().get_someone(), Into::into));
            g.set_step(2);
        }
    }
    /// It is the other person's turn, with the same titles.
    pub fn choose_turn(self: &Rc<Self>) {
        { let c = &mut self.st.borrow_mut().choose; c.second = true; c.at = 0 }
        self.ui.global::<Choose>().set_step(1);
        self.show_vote();
    }
    fn agree(self: &Rc<Self>) {
        let cards: Vec<Card> = { let st = self.st.borrow(); let c = &st.choose; c.deck.iter().filter(|d| c.liked.iter().all(|l| l.contains(&d.id))).cloned().collect() };
        let g = self.ui.global::<Choose>();
        if cards.is_empty() { g.set_step(3); return }
        g.set_open(false);
        self.start_browse(Browsing::fixed(self.ui.global::<Str>().get_agreed().into(), cards));
        self.show(Page::Browse);
    }

    // ---- Yearly summary ----
    /// `by`: previous year (-1), next (1) or the current one (0).
    pub fn show_year(self: &Rc<Self>, by: i32) {
        let offset = self.store.offset();
        let (now, month, _) = time::date(time::now() + offset);
        let g = self.ui.global::<Summary>();
        let (profile, language) = { let st = self.st.borrow(); (st.profile, st.settings.language.clone()) };
        // In January the one that has just ended is of interest.
        let first = if month == 1 && taste::year(&self.store, profile, now - 1, offset).is_ok_and(|y| y.seconds > 0.0) { now - 1 } else { now };
        let year = if by == 0 { first } else { (i64::from(g.get_year()) + i64::from(by)).clamp(now - 9, now) };
        let y = taste::year(&self.store, profile, year, offset).unwrap_or_default();
        g.set_year(year as i32);
        g.set_can_next(year < now);
        g.set_hours(hours(y.seconds).into());
        g.set_films(y.films as i32);
        g.set_episodes(y.episodes as i32);
        let best = (0..12).max_by(|a, b| y.months[*a].total_cmp(&y.months[*b])).filter(|_| y.seconds > 0.0);
        g.set_month(best.map_or(SharedString::default(), |m| dates::month(&language, m).into()));
        g.set_genres(model(vec![]));
        // Series first: they are what repeats most.
        let mut top: Vec<&(LibraryItem, u32, f64)> = y.titles.iter().filter(|t| t.0.kind == "series").take(4).collect();
        if top.len() < 4 { top.extend(y.titles.iter().filter(|t| t.0.kind != "series").take(4 - top.len())) }
        let posters: Vec<Poster> = top.iter().map(|t| Poster { id: t.0.id.as_str().into(), title: t.0.name.as_str().into(), label: hours(t.2).into(), ..Default::default() }).collect();
        g.set_titles(model(posters));
        g.set_open(true);
        let k = self.ui.window().scale_factor().clamp(1.0, 2.0);
        for (i, url) in top.iter().enumerate().filter_map(|(i, t)| Some((i, t.0.poster.clone()?))) {
            let images = self.images();
            self.task(async move { images.load(&url, (110.0 * k) as u32, (165.0 * k) as u32).await }, move |a, r| {
                use slint::Model;
                let g = a.ui.global::<Summary>();
                let m = g.get_titles();
                if let Ok(b) = r && g.get_year() == year as i32 && let Some(mut p) = m.row_data(i) { p.image = Image::from_rgb8(b); m.set_row_data(i, p) }
            });
        }
        if y.titles.is_empty() { return }
        let (http, store, region) = (self.http.clone(), self.store.clone(), settings::region(&language));
        self.task(async move { taste::genres(&http, &store, &y, region.1).await }, move |a, v| {
            let g = a.ui.global::<Summary>();
            if g.get_year() != year as i32 || a.st.borrow().profile != profile { return }
            let top = v.first().map_or(1.0, |x| x.1).max(0.01);
            g.set_genres(model(v.into_iter().take(5).map(|(name, share)| Bar { name: name.into(), share: share / top, percent: format!("{:.0} %", share * 100.0).into() }).collect()));
        });
    }
    pub fn share_year(&self) {
        use slint::Model;
        let (g, t) = (self.ui.global::<Summary>(), self.ui.global::<Str>());
        let list = |v: Vec<String>| v.join(", ");
        let mut out = format!("{} · {}\n{} · {}: {} · {}: {}", crate::BRAND, g.get_year(), g.get_hours(), t.get_movies(), g.get_films(), t.get_episodes(), g.get_episodes());
        let titles: Vec<String> = g.get_titles().iter().map(|p| p.title.to_string()).collect();
        let genres: Vec<String> = g.get_genres().iter().take(3).map(|b| b.name.to_string()).collect();
        for v in [titles, genres] { if !v.is_empty() { out += &format!("\n{}", list(v)) } }
        crate::device::share(&out);
    }
}
fn hours(seconds: f64) -> String { if seconds >= 3600.0 { format!("{:.0} h", seconds / 3600.0) } else { format!("{:.0} min", seconds / 60.0) } }
fn name_of<'a>(e: &'a Aired, own: &'a [LibraryItem]) -> &'a str { own.iter().find(|i| i.id == e.series).map_or(&e.name, |i| &i.name) }
fn soon_card(e: &Aired, own: &[LibraryItem], label: String) -> Card {
    let mine = own.iter().find(|i| i.id == e.series);
    Card { id: e.series.clone(), kind: "series".into(), name: name_of(e, own).into(), poster: mine.and_then(|i| i.poster.clone()).or(e.poster.clone()), description: e.title.clone(), label: Some(label), ..Default::default() }
}
/// "Terror" or "terro" match "Terror"; "te" does not.
fn genre_fits(genre: &str, wanted: &str) -> bool {
    let g = fold(genre);
    g == wanted || wanted.chars().count() >= 4 && g.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(wanted))
}
/// One card from each pile in turn, without repeats or what is already known.
fn mix(piles: Vec<Vec<Card>>, out: &HashSet<String>, n: usize) -> Vec<Card> {
    let mut seen = out.clone();
    let mut piles: Vec<_> = piles.into_iter().map(|p| p.into_iter().filter(|c| c.poster.is_some())).collect();
    let mut deck = Vec::new();
    loop {
        let mut any = false;
        for p in &mut piles {
            if let Some(c) = p.find(|c| !seen.contains(&c.id)) { any = true; seen.insert(c.id.clone()); deck.push(c); if deck.len() == n { return deck } }
        }
        if !any { return deck }
    }
}

// ---- Next episodes always downloaded ----
/// The profile's series whose next episodes download on their own. It belongs to this device.
const AUTO: &str = "auto-series";
/// Episodes kept ready for each one.
const READY: usize = 3;
/// The next `n` aired episodes still to watch.
fn due(store: &lumbra_core::store::Store, profile: i64, m: &Meta, today: &str, n: usize) -> Vec<usize> {
    let Some(first) = crate::app::default_episode(store, profile, m) else { return vec![] };
    let seen = |i: usize| store.progress(profile, &m.videos[i].id).ok().flatten().is_some_and(|p| p.watched);
    (first..m.videos.len()).take_while(|i| m.videos[*i].season.unwrap_or(0) > 0 && crate::extra::aired(m.videos[*i].released.as_deref(), today)).filter(|i| !seen(*i)).take(n).collect()
}
impl App {
    fn auto_series(&self) -> Vec<LibraryItem> { let p = self.st.borrow().profile; self.store.setting(p, AUTO).ok().flatten().unwrap_or_default() }
    pub fn is_auto(&self, id: &str, profile: i64) -> bool { self.store.setting::<Vec<LibraryItem>>(profile, AUTO).ok().flatten().unwrap_or_default().iter().any(|i| i.id == id) }
    pub fn toggle_auto(self: &Rc<Self>) {
        let item = { let st = self.st.borrow(); let Some(Open { meta: m, .. }) = &st.open else { return }; LibraryItem { id: m.id.clone(), kind: m.kind.clone(), name: m.name.clone(), poster: m.poster.clone() } };
        let mut all = self.auto_series();
        let on = !all.iter().any(|i| i.id == item.id);
        if on { all.push(item) } else { all.retain(|i| i.id != item.id) }
        let _ = self.store.set_setting(self.st.borrow().profile, AUTO, &all);
        let t = self.ui.global::<Str>();
        self.say(if on { t.get_auto_on() } else { t.get_auto_off() });
        self.show_extras();
        if on { self.keep_ready() }
    }
    /// Deletes what has been watched of those series and looks for what is missing.
    pub fn keep_ready(self: &Rc<Self>) {
        let profile = self.st.borrow().profile;
        let all = self.auto_series();
        if all.is_empty() || self.st.borrow().locked { return }
        for o in self.store.offline(Some(profile)).unwrap_or_default() {
            let ours = all.iter().any(|i| o.video.strip_prefix(&i.id).is_some_and(|r| r.starts_with(':')));
            if ours && o.ready && self.store.progress(profile, &o.video).ok().flatten().is_some_and(|p| p.watched) { self.discard(&o) }
        }
        let addons: Vec<_> = self.st.borrow().addons.iter().filter(|a| a.enabled).map(|a| (a.url.clone(), a.manifest.clone())).collect();
        for i in all {
            let urls: Vec<String> = addons.iter().filter(|a| a.1.provides("meta", &i.kind, &i.id)).map(|a| a.0.clone()).collect();
            let client = self.addon.clone();
            self.task(async move {
                for u in &urls { if let Ok(mut m) = client.meta(u, &i.kind, &i.id).await { m.name = i.name; m.poster = i.poster.or(m.poster); if m.kind.is_empty() { m.kind = i.kind } return Some(m) } }
                None
            }, move |a, m| {
                let Some(mut m) = m else { return };
                if a.st.borrow().profile != profile { return }
                m.videos.sort_by_key(|v| (v.season.unwrap_or(0) == 0, v.season, v.episode));
                let left = due(&a.store, profile, &m, &time::iso(time::now())[..10], READY);
                a.prepare_episodes(m, left);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumbra_core::addon::Video;
    use lumbra_core::store::{Progress, Store};
    fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }
    #[test]
    fn keeps_the_order() {
        let all = || vec!["going", "news", "nfx:0", "nfx:1", "addon"];
        let run = |order: &[&str], hidden: &[&str]| { let (a, b) = arrange(all(), |x| x, &s(order), &s(hidden)); (a.join(" "), b.join(" ")) };
        assert_eq!(run(&[], &[]), ("going news nfx:0 nfx:1 addon".into(), "".into()));
        // The unknown stays behind its neighbour.
        assert_eq!(run(&["addon", "nfx:0", "going", "gone"], &["going"]), ("addon nfx:0 nfx:1 news".into(), "going".into()));
    }
    #[test]
    fn deals_by_turns() {
        let c = |id: &str| Card { id: id.into(), poster: Some("p".into()), ..Default::default() };
        let d = mix(vec![vec![c("a"), c("b"), c("c")], vec![c("a"), c("x")], vec![Card { id: "sin".into(), ..Default::default() }]], &HashSet::from(["b".to_string()]), 10);
        assert_eq!(d.iter().map(|c| c.id.as_str()).collect::<String>(), "axc");
        assert!(genre_fits("Ciencia ficción", "ficcion") && genre_fits("Terror", "terr") && !genre_fits("Terror", "ter") && genre_fits("War", "war"));
    }
    #[test]
    fn joins_the_same_day() {
        let a = |series: &str, episode, at| Aired { series: series.into(), name: "X".into(), poster: None, season: 1, episode, at, title: String::new() };
        let v = [a("s", 1, 100), a("s", 2, 100), a("t", 4, 100), a("s", 3, 90_000)];
        assert_eq!(grouped(&v, 0).into_iter().map(|g| (g.0, g.2)).collect::<Vec<_>>(), [(0, "1×01–02".to_string()), (0, "1×04".into()), (1, "1×03".into())]);
    }
    #[test]
    fn next_ones_to_download() {
        let st = Store::in_memory().unwrap();
        let v = |id: &str, season, day: &str| Video { id: id.into(), season: Some(season), released: Some(day.into()), ..Default::default() };
        let m = Meta { id: "a".into(), kind: "series".into(), videos: vec![v("a1", 1, "2026-01-01"), v("a2", 1, "2026-01-02"), v("a3", 1, "2026-01-03"), v("a4", 1, "2027-01-01"), v("e", 0, "2025-01-01")], ..Default::default() };
        assert_eq!(due(&st, 1, &m, "2026-06-01", 2), [0, 1]);
        let p = |id: &str| Progress { video: id.into(), meta: "a".into(), kind: "series".into(), name: "".into(), poster: None, position: 0.0, duration: 0.0, watched: true };
        st.mark_watched(1, &[p("a1")], true).unwrap();
        assert_eq!(due(&st, 1, &m, "2026-06-01", 3), [1, 2]);
        st.mark_watched(1, &[p("a2"), p("a3")], true).unwrap();
        assert!(due(&st, 1, &m, "2026-06-01", 3).is_empty());
    }
}
