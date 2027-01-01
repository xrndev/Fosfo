//! "Continue watching" for the Android widget and the Android TV home screen: it is left written in the data's `widget` folder, and Java paints it.
use crate::{Page, app::App};
use crate::shelf::Card;
use slint::ComponentHandle;
use std::rc::Rc;

const SIZE: (u32, u32) = (240, 360);
const MAX: u32 = 4;

/// Without line breaks or tabs, which separate the data.
fn clean(s: &str) -> String { s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect() }
/// What is passed back on tapping: profile (with the person in front, if not the owner), title id, type, poster and name.
pub fn line(seat: &str, profile: i64, c: &Card) -> String { format!("{}{profile}\t{}\t{}\t{}\t{}", if seat.is_empty() { String::new() } else { format!("{seat}:") }, clean(&c.id), clean(&c.kind), clean(c.poster.as_deref().unwrap_or("")), clean(&c.name)) }
fn parse(s: &str) -> Option<(String, i64, Card)> {
    let mut p = s.splitn(5, '\t');
    let who = p.next()?;
    let (seat, profile) = who.split_once(':').unwrap_or(("", who));
    let profile = profile.parse().ok()?;
    let (id, kind, poster, name) = (p.next()?, p.next()?, p.next()?, p.next()?);
    Some((seat.into(), profile, Card { id: id.into(), kind: kind.into(), poster: Some(poster.to_string()).filter(|p| !p.is_empty()), name: name.into(), ..Default::default() }))
}

impl App {
    pub fn write_widget(self: &Rc<Self>) {
        if crate::device::DEVICE.get().is_none() && !cfg!(feature = "script") { return }
        let profile = self.st.borrow().profile;
        // What a profile with a PIN has is not shown outside the app.
        let secret = self.store.profiles().unwrap_or_default().iter().any(|p| p.id == profile && p.locked);
        let seen = if secret { vec![] } else { self.store.continue_watching(profile, MAX).unwrap_or_default() };
        let all: Vec<Card> = seen.iter().map(crate::app::from_progress).collect();
        let t = self.ui.global::<crate::Str>();
        let mut text = format!("{}\n{}\n", clean(&t.get_continue_watching()), clean(&t.get_widget_empty()));
        let ms = |s: f64| (s * 1000.0) as i64;
        for (c, p) in all.iter().zip(&seen) { text += &format!("{}\t{}\t{}\t{}\t{}\n", (c.progress * 100.0) as i32, if p.watched { 0 } else { ms(p.position) }, ms(p.duration), clean(&c.name), line(self.store.seat(), profile, c)) }
        if *self.widget.borrow() == text { return }
        self.widget.replace(text.clone());
        let (dir, images) = (self.dir.join("widget"), self.images());
        self.task(async move {
            tokio::fs::create_dir_all(&dir).await?;
            for (i, c) in all.iter().enumerate() {
                let path = dir.join(format!("{i}.jpg"));
                let Some(b) = images.load(c.poster.as_deref().unwrap_or(""), SIZE.0, SIZE.1).await.ok() else { let _ = tokio::fs::remove_file(&path).await; continue };
                let mut jpg = Vec::new();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88).encode(b.as_bytes(), b.width(), b.height(), image::ExtendedColorType::Rgb8).map_err(std::io::Error::other)?;
                tokio::fs::write(&path, jpg).await?;
            }
            tokio::fs::write(dir.join("list.txt"), text).await
        }, |_, r: std::io::Result<()>| match r { Ok(()) => crate::device::widget(), Err(e) => note!("widget: {e}") });
    }
    /// What was tapped in the widget, in the profile of whoever was watching it.
    pub fn open_wanted(self: &Rc<Self>) {
        let Some((seat, profile, card)) = crate::device::wanted().and_then(|l| parse(&l)) else { return };
        if self.is_shut() || !self.is_open(&seat, profile) { return }
        if self.page() == Page::Player { self.close_player() }
        let other = { let st = self.st.borrow(); seat != self.store.seat() || st.profile != profile || st.locked };
        if other { self.enter_as(&seat, profile) }
        self.open_item(card);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let c = Card { id: "tt1".into(), kind: "series".into(), name: "Uno\ty dos".into(), ..Default::default() };
        assert_eq!(parse(&line("ab12", 3, &c)).map(|p| (p.0, p.1)), Some(("ab12".into(), 3)));
        let (_, p, back) = parse(&line("", 3, &c)).unwrap();
        assert_eq!((p, back.id.as_str(), back.kind.as_str(), back.poster, back.name.as_str()), (3, "tt1", "series", None, "Uno y dos"));
        assert!(parse("x\ttt1").is_none());
    }
}
