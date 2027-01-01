//! Rows of posters. Only those in view or nearby have an image in memory.
use crate::{Poster, Rail};
use slint::{Image, Model, ModelRc, VecModel};
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

#[derive(Debug, Clone, Default)]
pub struct Card { pub id: String, pub kind: String, pub name: String, pub year: String, pub poster: Option<String>, pub background: Option<String>, pub description: String, pub rating: String, pub progress: f32, pub video: Option<String>,
    /// The title and synopsis are already in the user's language.
    pub local: bool,
    /// User list the card belongs to.
    pub list: Option<i64>,
    /// Type and id of the title inside one of the user's files.
    pub twin: Option<(String, String)>,
    /// Name of that file.
    pub file: Option<String>,
    /// Text under the poster if the title is not enough.
    pub label: Option<String> }

pub struct Row { pub token: u64, pub title: String, pub cards: Vec<Card>, model: Rc<VecModel<Poster>>, loaded: HashSet<usize>,
    /// It has a full catalogue to browse.
    pub more: bool,
    /// First visible poster when the row is not the chosen one.
    first: usize }
thread_local!(static NEXT: Cell<u64> = const { Cell::new(1) });

impl Row {
    pub fn new(title: &str, cards: Vec<Card>) -> Self {
        let model = Rc::new(VecModel::from_iter(cards.iter().map(|c| Poster {
            id: c.id.as_str().into(), title: c.name.as_str().into(), label: c.label.as_deref().unwrap_or(&c.name).into(), year: c.year.as_str().into(), image: Image::default(), progress: c.progress, rating: c.rating.as_str().into(),
        })));
        Self { token: NEXT.replace(NEXT.get() + 1), title: title.into(), cards, model, loaded: HashSet::new(), more: false, first: 0 }
    }
    /// Changes the titles found in `names` without reloading the posters.
    pub fn rename(&mut self, names: &std::collections::HashMap<String, String>) {
        for (i, c) in self.cards.iter_mut().enumerate() {
            let Some(n) = names.get(&c.id).filter(|n| **n != c.name) else { continue };
            c.name = n.clone();
            if let Some(mut p) = self.model.row_data(i) { p.title = n.into(); if c.label.is_none() { p.label = n.into() } self.model.set_row_data(i, p) }
        }
    }
}

#[derive(Default)]
pub struct Shelf { pub rows: Vec<Row>, model: Rc<VecModel<Rail>>,
    /// Rows in `model`, in their order.
    shown: Vec<u64> }
impl Shelf {
    pub fn model(&self) -> ModelRc<Rail> { self.model.clone().into() }
    /// Changes only the rows that differ: rebuilding them all would cut the finger gesture and lose each one's position.
    pub fn publish(&mut self) {
        for (i, r) in self.rows.iter().enumerate() {
            while self.shown.get(i).is_some_and(|t| *t != r.token && !self.rows.iter().any(|r| r.token == *t)) { self.shown.remove(i); self.model.remove(i); }
            if self.shown.get(i) == Some(&r.token) { continue }
            if let Some(old) = self.shown.iter().position(|t| *t == r.token) { self.shown.remove(old); self.model.remove(old); }
            self.shown.insert(i, r.token);
            self.model.insert(i, Rail { title: r.title.as_str().into(), items: r.model.clone().into(), first: r.first as i32, more: r.more });
        }
        while self.shown.len() > self.rows.len() { self.shown.pop(); self.model.remove(self.shown.len()); }
    }
    pub fn set(&mut self, rows: Vec<Row>) {
        self.rows = rows.into_iter().filter(|r| !r.cards.is_empty()).collect();
        self.publish();
    }
    pub fn card(&self, row: i32, col: i32) -> Option<&Card> { self.rows.get(row as usize)?.cards.get(col as usize) }

    pub fn image(&self, row: i32, col: i32) -> Image { self.rows.get(row as usize).and_then(|r| r.model.row_data(col as usize)).map(|p| p.image).unwrap_or_default() }

    /// Scrolls a row with the mouse without choosing it.
    pub fn scroll(&mut self, row: usize, first: usize) {
        let Some(line) = self.rows.get_mut(row) else { return };
        line.first = first.min(line.cards.len().saturating_sub(1));
        if let Some(mut r) = self.model.row_data(row) { r.first = line.first as i32; self.model.set_row_data(row, r) }
    }

    /// Releases distant images and returns those still to load: row, column and URL.
    /// `tall`: rows that fit below the chosen one.
    pub fn look_at(&mut self, row: usize, first: usize, visible: usize, tall: usize) -> Vec<(u64, usize, String)> {
        // The chosen row follows the selection and forgets the mouse scrolling.
        if self.rows.get(row).is_some_and(|r| r.first != 0) { self.scroll(row, 0) }
        self.gather(row, Some(first), visible, tall)
    }
    /// The same, for the touch screens: there is no chosen row and each keeps its own position.
    pub fn look_near(&mut self, top: usize, visible: usize, tall: usize) -> Vec<(u64, usize, String)> { self.gather(top, None, visible, tall) }
    fn gather(&mut self, row: usize, first: Option<usize>, visible: usize, tall: usize) -> Vec<(u64, usize, String)> {
        let mut missing = Vec::new();
        // Each poster takes memory twice, here and on the graphics chip, and TVs have little.
        let spare = if crate::device::tv() { 1 } else { 2 };
        for (r, line) in self.rows.iter_mut().enumerate() {
            let near = r + 1 >= row && r <= row + tall;
            let start = first.filter(|_| r == row).unwrap_or(line.first);
            let range = if near { start.saturating_sub(spare)..(start + visible + spare + 1).min(line.cards.len()) } else { 0..0 };
            let model = &line.model;
            line.loaded.retain(|i| {
                let keep = range.contains(i);
                if !keep && let Some(mut p) = model.row_data(*i) { p.image = Image::default(); model.set_row_data(*i, p) }
                keep
            });
            for i in range {
                if let Some(url) = &line.cards[i].poster && line.loaded.insert(i) { missing.push((line.token, i, url.clone())) }
            }
        }
        missing
    }
    /// Releases all the images; they load again when the screen is shown.
    pub fn release(&mut self) {
        for line in &mut self.rows {
            for i in line.loaded.drain() { if let Some(mut p) = line.model.row_data(i) { p.image = Image::default(); line.model.set_row_data(i, p) } }
        }
    }
    pub fn set_image(&self, token: u64, col: usize, image: Image) {
        if let Some(line) = self.rows.iter().find(|r| r.token == token && r.loaded.contains(&col))
            && let Some(mut p) = line.model.row_data(col) { p.image = image; line.model.set_row_data(col, p) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publishes_only_what_changed() {
        let card = || vec![Card { id: "x".into(), ..Default::default() }];
        let titles = |s: &Shelf| s.model.iter().map(|r| r.title.to_string()).collect::<String>();
        let mut s = Shelf::default();
        s.set("abc".chars().map(|c| Row::new(&c.to_string(), card())).collect());
        assert_eq!(titles(&s), "abc");
        // One comes in at the top, the middle one leaves and the order changes.
        let mut rows = std::mem::take(&mut s.rows);
        rows.remove(1);
        rows.swap(0, 1);
        rows.insert(0, Row::new("n", card()));
        s.set(rows);
        assert_eq!(titles(&s), "nca");
        s.set(vec![]);
        assert_eq!(titles(&s), "");
    }
    #[test]
    fn loads_only_what_is_near() {
        let cards = |n| (0..n).map(|i| Card { id: i.to_string(), poster: Some(format!("u{i}")), ..Default::default() }).collect::<Vec<_>>();
        let mut s = Shelf::default();
        s.set(vec![Row::new("a", cards(50)), Row::new("vacía", vec![]), Row::new("b", cards(50)), Row::new("c", cards(2))]);
        assert_eq!(s.rows.len(), 3);
        assert_eq!(s.look_at(0, 0, 5, 2).len(), 8 + 8 + 2);
        assert!(s.look_at(0, 0, 5, 2).is_empty());
        // On advancing, the first ones are released and the new ones requested.
        assert_eq!(s.look_at(0, 20, 5, 2).iter().map(|m| m.1).collect::<Vec<_>>(), (18..28).collect::<Vec<_>>());
        assert_eq!(s.rows[0].loaded.len(), 10);
        // A row moved with the mouse loads what it shows, and goes back to the start when chosen.
        s.scroll(1, 30);
        assert!(s.look_at(0, 20, 5, 2).iter().any(|m| m.1 == 34));
        assert_eq!(s.model.row_data(1).unwrap().first, 30);
        s.look_at(1, 0, 5, 2);
        assert_eq!(s.model.row_data(1).unwrap().first, 0);
        s.release();
        assert!(s.rows.iter().all(|r| r.loaded.is_empty()));
        assert_eq!(s.look_at(0, 0, 5, 0).len(), 8);
    }
}
