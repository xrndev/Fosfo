//! Correcting which title a user's file is when its name misleads.
use crate::app::{App, Place};
use crate::shelf::Card;
use crate::*;
use lumbra_core::addon::Meta;
use lumbra_core::{catalog::Catalog as Works, files};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

/// File being corrected and what was found. `epoch` changes with each search.
#[derive(Default)]
pub struct Fixing { file: RefCell<String>, now: RefCell<String>, found: RefCell<Vec<Meta>>, rows: RefCell<Rc<VecModel<FixRow>>>, epoch: std::cell::Cell<u64> }

impl App {
    pub fn open_fix(self: &Rc<Self>, c: &Card) {
        let Some(file) = c.file.clone() else { return };
        let g = self.ui.global::<Fix>();
        let fixes: std::collections::HashMap<String, Option<Meta>> = self.store.setting(1, files::FIXES).ok().flatten().unwrap_or_default();
        g.set_fixed(fixes.contains_key(&files::fix_key(&file)));
        g.set_file(file.as_str().into());
        let query = files::parse(&file).map_or_else(|| file.clone(), |n| n.title);
        self.fixing.file.replace(file);
        self.fixing.now.replace(c.twin.as_ref().map(|t| t.1.clone()).unwrap_or_default());
        g.set_query(query.as_str().into());
        g.set_open(true);
        self.find_fix(&query);
    }
    pub fn find_fix(self: &Rc<Self>, q: &str) {
        let g = self.ui.global::<Fix>();
        let epoch = self.fixing.epoch.get() + 1;
        self.fixing.epoch.set(epoch);
        self.fixing.found.borrow_mut().clear();
        g.set_rows(ModelRc::default());
        g.set_loading(true);
        let (http, store, language, q) = (self.http.clone(), self.store.clone(), settings::region(&self.st.borrow().settings.language).1, q.to_string());
        self.task(async move { Works::new(&http, &store, language).works(&q).await }, move |a, r| {
            if a.fixing.epoch.get() != epoch { return }
            let (g, t) = (a.ui.global::<Fix>(), a.ui.global::<Str>());
            g.set_loading(false);
            let v = r.unwrap_or_else(|e| { note!("fix: {e}"); a.say(t.get_offline()); vec![] });
            let now = a.fixing.now.borrow().clone();
            let rows: Vec<FixRow> = v.iter().map(|m| FixRow {
                title: m.name.as_str().into(), now: m.id == now, image: Image::default(),
                detail: [m.release_info.clone().unwrap_or_default(), if m.kind == "series" { t.get_one_series() } else { t.get_one_movie() }.to_string()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ").into(),
            }).collect();
            let rows = Rc::new(VecModel::from(rows));
            g.set_rows(rows.clone().into());
            a.fixing.rows.replace(rows);
            for (i, url) in v.iter().enumerate().filter_map(|(i, m)| Some((i, m.poster.clone()?))) {
                let images = a.images();
                a.task(async move { tokio::time::timeout(crate::images::TIMEOUT, images.load(&url, 92, 138)).await }, move |a, r| {
                    if a.fixing.epoch.get() != epoch { return }
                    let rows = a.fixing.rows.borrow();
                    if let (Ok(Ok(b)), Some(mut row)) = (r, rows.row_data(i)) { row.image = Image::from_rgb8(b); rows.set_row_data(i, row) }
                });
            }
            a.fixing.found.replace(v);
        });
    }
    /// One of those found; -1, none; -2, whichever the name suggests.
    pub fn choose_fix(self: &Rc<Self>, i: i32) {
        let work = match i { -2 => None, -1 => Some(None), i => match self.fixing.found.borrow().get(i as usize).cloned() { Some(m) => Some(Some(m)), None => return } };
        self.ui.global::<Fix>().set_open(false);
        self.fixing.epoch.set(self.fixing.epoch.get() + 1);
        if let Err(e) = Works::fix(&self.store, &self.fixing.file.borrow(), work) { self.say(e.to_string().into()); return }
        // Rows with files are rebuilt with the new information.
        let keys: Vec<String> = { let st = self.st.borrow(); self.all_feeds(&st).into_iter().filter(|f| matches!(&f.from, Place::Addon(_, k, _) if k == crate::app::FILES)).map(|f| f.key).collect() };
        for k in keys { let _ = self.store.forget_cache(&k); }
        // The open details no longer belong to that file.
        if self.page() == Page::Details { self.back() }
        self.load_home();
        if self.page() == Page::Browse { self.reload_browse() }
        self.say(self.ui.global::<Str>().get_fixed());
    }
}
