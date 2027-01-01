//! Installing the recommended add-ons without typing addresses.
use crate::app::{App, model};
use crate::*;
use lumbra_core::market::{About, OFFERS};
use slint::ComponentHandle;
use std::rc::Rc;

impl App {
    pub fn open_market(&self) { self.ui.global::<Market>().set_open(true); self.show_market() }
    pub fn show_market(&self) {
        let g = self.ui.global::<Market>();
        if !g.get_open() { return }
        let t = self.ui.global::<Str>();
        let st = self.st.borrow();
        g.set_rows(model(OFFERS.iter().map(|o| MarketRow {
            name: o.name.into(), setup: o.setup, have: st.addons.iter().any(|a| a.url == o.url),
            about: match o.about {
                About::Details => t.get_offer_details(), About::PublicDomain => t.get_offer_public(), About::Subtitles => t.get_offer_subtitles(), About::Platforms => t.get_offer_platforms(),
                About::Sagas => t.get_offer_sagas(), About::Lists => t.get_offer_lists(), About::Anime => t.get_offer_anime(), About::OwnServer => t.get_offer_server(),
            },
        }).collect()));
    }
    pub fn take_market(self: &Rc<Self>, i: usize) {
        let Some(o) = OFFERS.get(i) else { return };
        if self.st.borrow().addons.iter().any(|a| a.url == o.url) { return }
        if !o.setup { self.add_addon(o.url); return }
        // Its page gives the address already configured, which is pasted in Add-ons.
        let t = self.ui.global::<Str>();
        self.say(if crate::extra::open_page(&o.page()) { t.get_market_setup() } else { o.page().into() });
    }
}
