//! First start guide: language, account and add-ons.
use crate::app::{App, model};
use crate::settings::{self, LANGUAGES};
use crate::*;
use slint::ComponentHandle;
use std::rc::Rc;

const DONE: &str = "guia-hecha";

impl App {
    /// Only on a new device: anyone who already used Lumbra does not need it.
    pub fn first_guide(&self) {
        let has = |k: &str| self.store.setting::<bool>(1, k).ok().flatten().unwrap_or(false);
        if !has(DONE) && !has("defaults-installed") && !self.st.borrow().locked { self.open_guide() }
    }
    pub fn open_guide(&self) {
        let g = self.ui.global::<Welcome>();
        g.set_languages(model(LANGUAGES.iter().map(|l| l.1.into()).collect()));
        g.set_step(0);
        self.show_guide();
        self.show_addons();
        g.set_open(true);
    }
    fn show_guide(&self) {
        let g = self.ui.global::<Welcome>();
        let now = self.st.borrow().settings.language.clone();
        g.set_language(LANGUAGES.iter().position(|l| l.0 == now).map_or(0, |i| i as i32));
    }
    /// Whoever chooses a language also wants the audio and subtitles in it.
    pub fn guide_language(&self, i: usize) {
        let Some(l) = LANGUAGES.get(i) else { return };
        {
            let s = &mut self.st.borrow_mut().settings;
            s.language = l.0.into();
            s.audio = settings::spoken(l.0);
            s.subtitles = s.audio;
        }
        self.save_settings();
        self.reload_settings();
        self.show_guide();
    }
    /// After the language comes the account, unless there is one already or this copy has no server.
    pub fn next_guide(&self) { if self.needs_account() { self.shut() } else { self.ui.global::<Welcome>().set_step(1) } }
    pub fn finish_guide(&self) {
        let _ = self.store.set_setting(1, DONE, &true);
        self.ui.global::<Welcome>().set_open(false);
    }
    pub fn end_guide(self: &Rc<Self>) { self.finish_guide(); self.gate(); if self.page() == Page::Home { self.load_home() } }
}
