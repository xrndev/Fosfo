//! What completes the details: episodes in the user's language, marking as watched, trailer and similar titles.
use crate::app::{work, App, Open, model};
use crate::browse::Browsing;
use crate::shelf::Card;
use crate::*;
use lumbra_core::addon::Meta;
use lumbra_core::catalog::{self, Details as Found};
use lumbra_core::store::{Progress, Vote};
use lumbra_core::{Error, people, time};
use slint::ComponentHandle;
use std::rc::Rc;

/// Opens a page in the user's browser. Only addresses fixed in the code.
#[cfg(target_os = "android")]
pub fn open_page(url: &str) -> bool { webbrowser::open(url).is_ok() }
#[cfg(not(target_os = "android"))]
pub fn open_page(url: &str) -> bool {
    #[cfg(windows)]
    let (program, args) = ("rundll32", ["url.dll,FileProtocolHandler", url]);
    #[cfg(target_os = "macos")]
    let (program, args) = ("open", ["-u", url]);
    #[cfg(not(any(windows, target_os = "macos")))]
    let (program, args) = ("xdg-open", [url]);
    std::process::Command::new(program).args(args).spawn().is_ok()
}

pub fn aired(released: Option<&str>, today: &str) -> bool { released.and_then(|r| r.get(..10)).is_none_or(|d| d <= today) }

impl App {
    /// Requests what is missing from the open details. `overview`: the current synopsis is not in the user's language.
    pub fn complete_detail(self: &Rc<Self>, epoch: u64, overview: bool) {
        let ((kind, id), language) = { let st = self.st.borrow(); let Some(o) = &st.open else { return }; (work(&o.meta), st.settings.language.clone()) };
        if !id.starts_with("tt") || !matches!(kind.as_str(), "series" | "movie") { return }
        let series = kind == "series";
        self.find_saga(epoch);
        let (http, store) = (self.http.clone(), self.store.clone());
        self.task(async move {
            let c = catalog::Catalog::new(&http, &store, crate::settings::region(&language).1);
            // The similar titles take a few seconds: the rest is shown first.
            if let Some(d) = c.quick(&id, series).await { let _ = slint::invoke_from_event_loop(move || crate::app::with(|a| a.put_detail(epoch, overview, d))); }
            c.details(&id, series).await.map_err(|e| note!("details: {e}")).ok()
        }, move |a, d: Option<Found>| match d { Some(d) => a.put_detail(epoch, overview, d), None => a.load_cast(epoch, vec![]) });
    }
    fn put_detail(self: &Rc<Self>, epoch: u64, overview: bool, d: Found) {
        // The second time the cast has already been requested.
        let first = self.st.borrow().open.as_ref().is_some_and(|o| o.cast.is_empty());
        if first { self.load_cast(epoch, d.cast.iter().map(|n| (n.clone(), String::new())).collect()) }
            {
                let st = &mut *self.st.borrow_mut();
                if st.detail_epoch != epoch { return }
                let Some(o) = &mut st.open else { return };
                // A file keeps its title, which may contain the episode.
                if !d.title.is_empty() && o.meta.twin.is_none() { o.meta.name = d.title.clone() }
                if overview && !d.overview.is_empty() { o.meta.description = Some(d.overview.clone()) }
                if o.meta.genres.is_empty() { o.meta.genres = d.genres.iter().map(|g| g.0.clone()).collect() }
                if d.rating.is_some() { o.meta.imdb_rating = d.rating.clone() }
                o.similar = d.similar.into_iter().filter(|s| !st.kids || s.kids).collect();
            }
            if self.page() == Page::Details { self.show_detail() }
    }

    fn load_cast(self: &Rc<Self>, epoch: u64, known: Vec<(String, String)>) {
        let (id, series) = { let st = self.st.borrow(); let Some(o) = st.open.as_ref().filter(|_| st.detail_epoch == epoch) else { return }; { let (kind, id) = work(&o.meta); (id, kind == "series") } };
        // While the photos arrive the names are already shown.
        if !known.is_empty() { self.put_cast(epoch, known.iter().map(|(name, role)| people::Actor { name: name.clone(), role: role.clone(), photo: None }).collect()) }
        let (http, store) = (self.http.clone(), self.store.clone());
        self.task(async move { people::cast(&http, &store, &id, series, &known).await }, move |a, r| match r { Ok(v) => a.put_cast(epoch, v), Err(e) => note!("cast: {e}") });
    }
    fn put_cast(self: &Rc<Self>, epoch: u64, cast: Vec<people::Actor>) {
        { let st = &mut *self.st.borrow_mut(); if st.detail_epoch != epoch { return } let Some(o) = &mut st.open else { return }; o.cast = cast }
        self.show_cast();
    }
    fn show_cast(self: &Rc<Self>) {
        let (cast, epoch) = { let st = self.st.borrow(); (st.open.as_ref().map(|o| o.cast.clone()).unwrap_or_default(), st.detail_epoch) };
        let faces = Rc::new(slint::VecModel::from_iter(cast.iter().map(|c| Face { name: c.name.as_str().into(), role: c.role.as_str().into(), letter: c.name.chars().next().unwrap_or(' ').to_uppercase().to_string().into(), ..Default::default() })));
        let d = self.ui.global::<Details>();
        d.set_cast(faces.into());
        let size = (72.0 * self.ui.window().scale_factor().clamp(1.0, 2.5)) as u32;
        for (i, url) in cast.into_iter().enumerate().filter_map(|(i, c)| Some((i, c.photo?))) {
            let images = self.images();
            self.task(async move { images.load(&url, size, size).await }, move |a, r| {
                use slint::Model;
                if a.st.borrow().detail_epoch != epoch { return }
                let m = a.ui.global::<Details>().get_cast();
                if let Ok(b) = r && let Some(mut f) = m.row_data(i) { f.image = slint::Image::from_rgb8(b); m.set_row_data(i, f) }
            });
        }
    }
    /// Other titles by an actor, in a grid that goes back to the details.
    pub fn open_person(self: &Rc<Self>, i: usize) {
        let (name, epoch, language) = { let st = self.st.borrow(); let Some(c) = st.open.as_ref().filter(|_| !st.kids).and_then(|o| o.cast.get(i)) else { return }; (c.name.clone(), st.detail_epoch, crate::settings::region(&st.settings.language).1) };
        let (http, store) = (self.http.clone(), self.store.clone());
        self.say(name.as_str().into());
        self.task(async move {
            let key = format!("persona:{language}:{}", name.trim().chars().map(lumbra_core::lang::fold).collect::<String>());
            if let Some((b, age)) = store.cached(&key)? && age < 14 * 86_400 && let Ok(Some(p)) = serde_json::from_str::<Option<people::Person>>(&b) { return Ok(Some(p)) }
            let p = people::find(&http, &name, language).await?;
            store.save_cache(&key, &serde_json::to_string(&p)?)?;
            Ok::<_, Error>(p)
        }, move |a, r| {
            if a.page() != Page::Details || a.st.borrow().detail_epoch != epoch { return }
            match r {
                Ok(Some(p)) if !p.works.is_empty() => a.leave_detail(p.name, p.works.iter().map(|w| a.rated(crate::app::from_meta(&w.meta()))).collect()),
                r => { if let Err(e) = r { note!("people: {e}") } a.say(a.ui.global::<Str>().get_nothing()) }
            }
        });
    }
    /// Grid opened from the details: going back must show these, not the last ones opened from there.
    fn leave_detail(self: &Rc<Self>, title: String, cards: Vec<Card>) {
        {
            let st = &mut *self.st.borrow_mut();
            let Some(o) = st.open.take() else { return };
            let image = self.ui.global::<Details>().get_item().image;
            st.trail.push((o, image, std::mem::take(&mut st.browsing)));
            st.detail_epoch += 1;
        }
        self.start_browse(Browsing::fixed(title, cards));
        self.show(Page::Browse);
    }

    /// Buttons on the second row of the details.
    pub fn show_extras(&self) {
        let t = self.ui.global::<Str>();
        let st = self.st.borrow();
        let Some(o) = &st.open else { return };
        let row = |id: &str, name: slint::SharedString, active| Action { id: id.into(), name, active };
        let mut v = Vec::new();
        // At the front: whoever sees the wrong details will not look for it at the end.
        if o.meta.file.is_some() { v.push(row("fix", t.get_not_this(), false)) }
        if !o.meta.trailers.is_empty() && !st.kids { v.push(row("trailer", t.get_trailer(), false)) }
        if !o.similar.is_empty() { v.push(row("similar", t.get_similar(), false)) }
        if o.saga.parts.len() > 1 { v.push(row("saga", o.saga.name.as_str().into(), false)) }
        let vote = self.store.vote(st.profile, &o.meta.id);
        if o.meta.id.starts_with("tt") { v.push(row("like", t.get_like(), vote == Some(true))); v.push(row("dislike", t.get_dislike(), vote == Some(false))) }
        // A broadcast is not downloaded nor finished.
        let listed = lumbra_core::m3u::is_list(&o.meta.id) && o.meta.kind != crate::app::FILES;
        if !listed { v.push(row("download", t.get_download_action(), false)) }
        if o.shown.len() > 1 { v.push(row("season", t.get_download_season(), false)) }
        if o.meta.kind == "series" && !o.meta.videos.is_empty() { v.push(row("auto", t.get_auto_download(), self.is_auto(&o.meta.id, st.profile))) }
        let (items, seen) = self.markable(o, st.profile);
        if !items.is_empty() && !listed { v.push(row("watched", match (o.shown.is_empty(), seen) { (true, false) => t.get_mark_watched(), (true, true) => t.get_is_watched(), (_, false) => t.get_mark_season(), (_, true) => t.get_season_watched() }, seen)) }
        self.ui.global::<Details>().set_actions(model(v));
    }
    /// The film, or the aired episodes of the season; and whether all are watched.
    fn markable(&self, o: &Open, profile: i64) -> (Vec<Progress>, bool) {
        let today = time::iso(time::now());
        let items: Vec<Progress> = if o.meta.videos.is_empty() || o.meta.kind == "movie" { vec![entry(&o.meta, &o.meta.id)] }
            else { o.shown.iter().map(|i| &o.meta.videos[*i]).filter(|v| aired(v.released.as_deref(), &today[..10])).map(|v| entry(&o.meta, &v.id)).collect() };
        let seen = items.iter().all(|p| self.store.progress(profile, &p.video).ok().flatten().is_some_and(|p| p.watched));
        (items, seen)
    }
    pub fn mark(self: &Rc<Self>, episode: Option<i32>) {
        let r = {
            let st = self.st.borrow();
            let Some(o) = &st.open else { return };
            let (items, seen) = match episode {
                None => self.markable(o, st.profile),
                Some(i) => {
                    let Some(v) = o.shown.get(i as usize).map(|i| &o.meta.videos[*i]) else { return };
                    (vec![entry(&o.meta, &v.id)], self.store.progress(st.profile, &v.id).ok().flatten().is_some_and(|p| p.watched))
                }
            };
            self.store.mark_watched(st.profile, &items, !seen)
        };
        if let Err(e) = r { self.say(e.to_string().into()) }
        self.show_detail();
        self.sync_trakt(false);
    }
    /// Voting the same again removes it.
    pub fn set_vote(self: &Rc<Self>, id: &str, kind: &str, name: &str, like: bool) {
        let profile = self.st.borrow().profile;
        let vote = (self.store.vote(profile, id) != Some(like)).then(|| Vote { kind: kind.into(), name: name.into(), like });
        let on = vote.is_some();
        if let Err(e) = self.store.set_vote(profile, id, vote).and_then(|()| self.store.forget_cache(&format!("foryou:{profile}:"))) { self.say(e.to_string().into()); return }
        if on { self.say(self.ui.global::<Str>().get_liked()) }
    }
    pub fn detail_action(self: &Rc<Self>, id: &str) {
        match id {
            "watched" => self.mark(None),
            "download" => self.download_default(),
            "auto" => self.toggle_auto(),
            "fix" => {
                let card = self.st.borrow().open.as_ref().map(|o| crate::app::from_meta(&o.meta));
                if let Some(c) = card { self.open_fix(&c) }
            }
            "like" | "dislike" => {
                let item = self.st.borrow().open.as_ref().map(|o| (o.meta.id.clone(), o.meta.kind.clone(), o.meta.name.clone()));
                if let Some((id_, kind, name)) = item { self.set_vote(&id_, &kind, &name, id == "like"); self.show_extras() }
            }
            "season" => {
                let today = time::iso(time::now());
                let all = self.st.borrow().open.as_ref().map(|o| o.shown.iter().copied().filter(|i| aired(o.meta.videos[*i].released.as_deref(), &today[..10])).collect()).unwrap_or_default();
                self.download_season(all);
            }
            "trailer" => {
                let video = self.st.borrow().open.as_ref().and_then(|o| o.meta.trailers.first().cloned());
                if let Some(v) = video && !open_page(&format!("https://www.youtube.com/watch?v={v}")) { self.say(self.ui.global::<Str>().get_play_error()) }
            }
            "saga" => {
                let found = self.st.borrow().open.as_ref().map(|o| (o.saga.name.clone(), crate::sagas::cards(&o.saga)));
                if let Some((title, cards)) = found { self.leave_detail(title, cards.into_iter().map(|c| self.rated(c)).collect()) }
            }
            "similar" => {
                let found = self.st.borrow().open.as_ref().map(|o| (format!("{} · {}", self.ui.global::<Str>().get_similar(), o.meta.name), o.similar.iter().map(|s| Card { local: true, ..crate::app::from_meta(&s.meta()) }).collect()));
                if let Some((title, cards)) = found { self.leave_detail(title, cards) }
            }
            _ => {}
        }
    }
    /// Goes back from the similar titles to the details it came from.
    pub fn restore_detail(self: &Rc<Self>) {
        let Some((o, image, browsing)) = self.st.borrow_mut().trail.pop() else { return };
        self.st.borrow_mut().open = Some(o);
        let d = self.ui.global::<Details>();
        d.set_loading(false);
        d.set_item(Detail { image, ..Default::default() });
        self.show_cast();
        self.start_browse(browsing);
    }
}
fn entry(m: &Meta, video: &str) -> Progress {
    Progress { video: video.into(), meta: m.id.clone(), kind: m.kind.clone(), name: m.name.clone(), poster: m.poster.clone(), position: 0.0, duration: 0.0, watched: true }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn already_out() {
        assert!(aired(None, "2026-01-02") && aired(Some("2026-01-02T00:00"), "2026-01-02") && !aired(Some("2026-01-03"), "2026-01-02"));
    }
}
