//! Browse: the whole of our own catalogue or an add-on's, with filters.
use crate::app::{App, Place, from_meta, model};
use crate::shelf::{Card, Row};
use crate::*;
use lumbra_core::catalog::{self, Filter, Sort};
use lumbra_core::{Error, addon, time};
use slint::{ComponentHandle, SharedString};
use std::rc::Rc;

/// Catalogue of an add-on: it only accepts its own genre.
#[derive(Clone)]
struct Origin { url: String, kind: String, id: String, title: String, genres: Vec<String>, genre: Option<String> }

impl Origin {
    fn of(st: &crate::app::State, url: String, kind: String, id: String, title: String) -> Self {
        let genres = st.addons.iter().find(|a| a.url == url).and_then(|a| a.manifest.catalogs.iter().find(|c| c.kind == kind && c.id == id))
            .and_then(|c| c.extra.iter().find(|e| e.name == "genre")).and_then(|e| e.options.clone()).unwrap_or_default();
        Self { url, kind, id, title, genres: genres.iter().filter_map(|g| g.as_str().map(Into::into)).collect(), genre: None }
    }
}

#[derive(Default)]
pub struct Browsing {
    /// Title of a closed list, with no filters or further pages.
    fixed: Option<String>,
    pub filter: Filter, addon: Option<Origin>,
    cards: Vec<Card>, columns: usize, epoch: u64, busy: bool,
    /// Where to continue from; nothing on reaching the end.
    next: Option<String>,
    /// Filter whose options are open.
    chip: usize,
}

impl Browsing {
    pub fn fixed(title: String, cards: Vec<Card>) -> Self { Self { fixed: Some(title), cards, ..Default::default() } }
}

const SCORES: [Option<u8>; 6] = [None, Some(5), Some(6), Some(7), Some(8), Some(9)];
/// Last three years, and before that by decades.
fn years() -> Vec<Option<(u32, u32)>> {
    let y = time::date(time::now()).0 as u32;
    let decade = y / 10 * 10;
    [None, Some((y, y)), Some((y - 1, y - 1)), Some((y - 2, y - 2))].into_iter().chain((0..5).map(|i| Some((decade - i * 10, decade - i * 10 + 9)))).chain([Some((1900, decade - 41))]).collect()
}
fn year_name(y: Option<(u32, u32)>, any: &SharedString) -> SharedString {
    match y { None => any.clone(), Some((a, b)) if a == b => a.to_string().into(), Some((1900, b)) => format!("< {}", b + 1).into(), Some((a, b)) => format!("{a}–{b}").into() }
}

impl App {
    /// Films and series of an M3U list.
    pub fn browse_films(self: &Rc<Self>, url: &str) {
        let b = { let st = self.st.borrow(); Origin::of(&st, url.into(), lumbra_core::m3u::FILES.into(), lumbra_core::m3u::FILMS.into(), self.ui.global::<Str>().get_films().into()) };
        self.start_browse(Browsing { addon: Some(b), ..Default::default() });
        self.show(Page::Browse);
    }
    /// Opens the full catalogue of a home row, or the general browser.
    pub fn browse_row(self: &Rc<Self>, row: i32) {
        let place = {
            let st = self.st.borrow();
            let Some(title) = st.home.rows.get(row as usize).map(|r| r.title.clone()) else { return };
            // A computed row has no more than what is shown: it opens as a grid.
            let cards = st.home.rows[row as usize].cards.clone();
            self.feeds(&st).into_iter().find(|f| f.title == title).map(|f| (f.from, title, cards))
        };
        let mut b = Browsing::default();
        match place {
            Some((Place::Channels { kept }, ..)) => { self.go(Page::Tv); if kept { self.only_kept() } return }
            Some((Place::Pick(f), ..)) => b.filter = f,
            Some((Place::ForYou | Place::Because(_), title, cards)) => b = Browsing::fixed(title, cards),
            Some((Place::Addon(url, kind, id), title, _)) => {
                let st = self.st.borrow();
                b.addon = Some(Origin::of(&st, url, kind, id, title));
            }
            _ => return,
        }
        self.start_browse(b);
        self.show(Page::Browse);
    }
    pub fn start_browse(self: &Rc<Self>, mut b: Browsing) {
        {
            let st = &mut *self.st.borrow_mut();
            b.filter.kids = st.kids;
            b.epoch = st.browsing.epoch;
            b.columns = self.ui.get_columns().max(1) as usize;
            st.browsing = b;
        }
        self.reload_browse();
    }
    pub fn reload_browse(self: &Rc<Self>) {
        {
            let st = &mut *self.st.borrow_mut();
            let b = &mut st.browsing;
            b.epoch += 1;
            (b.next, b.busy) = (None, false);
            if b.fixed.is_none() { b.cards.clear() }
            st.browse.set(vec![]);
        }
        let g = self.ui.global::<Browse>();
        g.set_reset(!g.get_reset());
        self.show_chips();
        if self.st.borrow().browsing.fixed.is_some() { g.set_loading(false); self.fill_grid(true); self.refresh_posters(Page::Browse) } else { self.more_browse(true) }
    }
    fn more_browse(self: &Rc<Self>, first: bool) {
        let (epoch, addon, filter, next, loaded) = {
            let b = &mut self.st.borrow_mut().browsing;
            if b.busy || !first && b.next.is_none() { return }
            b.busy = true;
            (b.epoch, b.addon.clone(), b.filter.clone(), b.next.clone(), b.cards.len())
        };
        self.ui.global::<Browse>().set_loading(true);
        let (http, store, client, language) = (self.http.clone(), self.store.clone(), self.addon.clone(), crate::settings::region(&self.st.borrow().settings.language).1);
        let local = addon.is_none();
        let dress = addon.as_ref().is_some_and(|o| self.holds_files(&o.url, &o.kind));
        self.task(async move {
            let Some(o) = addon else { return catalog::Catalog::new(&http, &store, language).browse_named(&filter, next.as_deref()).await };
            let skip = loaded.to_string();
            let mut extra = Vec::new();
            if let Some(g) = &o.genre { extra.push(("genre", g.as_str())) }
            if loaded > 0 { extra.push(("skip", &skip)) }
            let v: Vec<addon::Meta> = client.catalog(&o.url, &o.kind, &o.id, &extra).await?;
            let v = if dress { catalog::Catalog::new(&http, &store, language).dress(v).await } else { v };
            let more = (!v.is_empty()).then(|| "skip".to_string());
            Ok::<_, Error>((v, more))
        }, move |a, r| {
            {
                let b = &mut a.st.borrow_mut().browsing;
                if b.epoch != epoch { return }
                b.busy = false;
                match r {
                    Ok((v, next)) => {
                        let known: std::collections::HashSet<String> = b.cards.iter().map(|c| c.id.clone()).collect();
                        let new: Vec<Card> = v.iter().filter(|m| !known.contains(&m.id)).map(from_meta).collect();
                        // An add-on that repeats the same thing has no more pages.
                        b.next = next.filter(|_| !local || !v.is_empty()).filter(|_| local || !new.is_empty());
                        b.cards.extend(new);
                    }
                    Err(e) => { note!("browse: {e}"); b.next = None }
                }
            }
            a.ui.global::<Browse>().set_loading(false);
            a.fill_grid(false);
            a.refresh_posters(Page::Browse);
        });
    }
    /// Spreads the cards into rows. Rows already complete are kept with their posters.
    fn fill_grid(&self, all: bool) {
        let st = &mut *self.st.borrow_mut();
        let n = st.browsing.columns;
        let mut rows = if all { vec![] } else { std::mem::take(&mut st.browse.rows) };
        if rows.last().is_some_and(|r| r.cards.len() < n) { rows.pop(); }
        let done = rows.len() * n;
        rows.extend(st.browsing.cards.get(done..).unwrap_or(&[]).chunks(n).map(|c| Row::new("", c.to_vec())));
        st.browse.set(rows);
    }
    /// Called when moving around the grid: fits the columns to the width and requests more near the end.
    pub fn browse_seen(self: &Rc<Self>, row: i32) {
        let (resize, near) = {
            let b = &mut self.st.borrow_mut().browsing;
            // Not the grid's own figure: when created it does not have its final width yet.
            let n = self.ui.get_columns().max(1) as usize;
            let resize = b.columns != n;
            b.columns = n;
            (resize, (row as usize + 4) * n > b.cards.len())
        };
        if resize { self.fill_grid(true) }
        if near { self.more_browse(false) }
    }

    fn show_chips(&self) {
        let t = self.ui.global::<Str>();
        let g = self.ui.global::<Browse>();
        let st = self.st.borrow();
        let b = &st.browsing;
        let any = t.get_any();
        let chip = |label: SharedString, value: SharedString| SharedString::from(format!("{label}: {value}"));
        if let Some(title) = &b.fixed { g.set_title(title.as_str().into()); g.set_chips(model(vec![])); return }
        if let Some(o) = &b.addon {
            g.set_title(o.title.as_str().into());
            g.set_chips(model(if o.genres.is_empty() { vec![] } else { vec![chip(t.get_genre(), o.genre.as_deref().map_or(any, Into::into))] }));
            return;
        }
        g.set_title(t.get_explore());
        let f = &b.filter;
        let genre = f.genre.as_ref().map_or(any.clone(), |g| catalog::genre(g, crate::settings::region(&st.settings.language).1).into());
        g.set_chips(model(vec![
            chip(t.get_kind(), self.kind_name(f.series)), chip(t.get_genre(), genre), chip(t.get_year(), year_name(f.years, &any)),
            chip(t.get_score(), f.score.map_or(any.clone(), |s| format!("★ {s}+").into())), chip(t.get_order(), self.sort_name(f.sort)),
        ]));
    }
    fn kind_name(&self, series: Option<bool>) -> SharedString {
        let t = self.ui.global::<Str>();
        match series { None => t.get_any(), Some(true) => t.get_series(), Some(false) => t.get_movies() }
    }
    fn sort_name(&self, s: Sort) -> SharedString {
        let t = self.ui.global::<Str>();
        match s { Sort::Popular => t.get_popular(), Sort::Score => t.get_score(), Sort::Newest => t.get_newest() }
    }
    /// Opens the options of a filter.
    pub fn open_chip(&self, chip: i32) {
        self.st.borrow_mut().choosing = None;
        let genres = catalog::genres(crate::settings::region(&self.st.borrow().settings.language).1);
        let any = self.ui.global::<Str>().get_any();
        let (names, current): (Vec<SharedString>, usize) = {
            let b = &mut self.st.borrow_mut().browsing;
            b.chip = chip as usize;
            let f = &b.filter;
            let with_any = |v: Vec<SharedString>| std::iter::once(any.clone()).chain(v).collect::<Vec<_>>();
            if let Some(o) = &b.addon {
                (with_any(o.genres.iter().map(|g| g.as_str().into()).collect()), o.genre.as_ref().and_then(|c| o.genres.iter().position(|g| g == c)).map_or(0, |i| i + 1))
            } else { match chip {
                0 => ([None, Some(true), Some(false)].map(|k| self.kind_name(k)).into(), match f.series { None => 0, Some(true) => 1, Some(false) => 2 }),
                1 => (with_any(genres.iter().map(|g| g.1.as_str().into()).collect()), f.genre.as_ref().and_then(|c| genres.iter().position(|g| g.0 == *c)).map_or(0, |i| i + 1)),
                2 => { let y = years(); (y.iter().map(|y| year_name(*y, &any)).collect(), y.iter().position(|y| *y == f.years).unwrap_or(0)) }
                3 => (SCORES.iter().map(|s| s.map_or(any.clone(), |s| format!("★ {s}+").into())).collect(), SCORES.iter().position(|s| *s == f.score).unwrap_or(0)),
                _ => ([Sort::Popular, Sort::Score, Sort::Newest].map(|s| self.sort_name(s)).into(), f.sort as usize),
            } }
        };
        let g = self.ui.global::<Browse>();
        g.set_options(model(names));
        g.set_current(current as i32);
        g.set_open(true);
    }
    pub fn choose_option(self: &Rc<Self>, i: i32) {
        self.ui.global::<Browse>().set_open(false);
        let i = i.max(0) as usize;
        if self.page() == Page::Tv { self.choose_live(i); return }
        let setting = self.st.borrow_mut().choosing.take();
        if let Some(key) = setting { self.choose_setting(key, i); return }
        let genres = catalog::genres(crate::settings::region(&self.st.borrow().settings.language).1);
        {
            let b = &mut self.st.borrow_mut().browsing;
            let f = &mut b.filter;
            if let Some(o) = &mut b.addon { o.genre = i.checked_sub(1).and_then(|i| o.genres.get(i).cloned()) }
            else { match b.chip {
                0 => f.series = [None, Some(true), Some(false)][i.min(2)],
                1 => f.genre = i.checked_sub(1).and_then(|i| genres.get(i)).map(|g| g.0.clone()),
                2 => f.years = years().get(i).copied().flatten(),
                3 => f.score = SCORES[i.min(5)],
                _ => f.sort = [Sort::Popular, Sort::Score, Sort::Newest][i.min(2)],
            } }
        }
        self.reload_browse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn year_options() {
        let any = SharedString::from("Todos");
        assert_eq!([None, Some((2026, 2026)), Some((2010, 2019)), Some((1900, 1979))].map(|y| year_name(y, &any).to_string()), ["Todos", "2026", "2010–2019", "< 1980"]);
        // The decades leave no gaps.
        let y: Vec<_> = years().into_iter().flatten().skip(3).collect();
        assert!(y.windows(2).all(|w| w[0].0 == w[1].1 + 1), "{y:?}");
    }
}
