//! Picture size: enlarges the video as much as the screen allows.
//! Many films carry the black bars inside the video itself, so the frames are examined to leave them out.
use crate::app::App;
use crate::{Page, Playback, Str, Ui};
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;
use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fit {
    /// As large as possible without losing any of the picture.
    #[default]
    Auto,
    /// The whole screen, even if the edges are cut.
    Fill,
    Original,
}
impl Fit {
    pub fn next(self) -> Self { match self { Self::Auto => Self::Fill, Self::Fill => Self::Original, Self::Original => Self::Auto } }
}

/// Tallest part that can be a bar: that of 2.76:1 inside 16:9 measures 0.18.
const MOST: f64 = 0.2;
/// Samples needed before trusting it: a dark scene seems to have bars.
const ENOUGH: u32 = 4;

/// How much to enlarge a video that already fits whole. `window` and `video`: width over height. `bar`: part of the height taken by each bar.
pub fn scale(fit: Fit, window: f64, video: f64, bar: f64) -> f64 {
    if !(window > 0.0 && video > 0.0) { return 1.0 }
    // In portrait, filling the screen would only show a strip.
    let fit = if window < 1.0 && fit == Fit::Fill { Fit::Auto } else { fit };
    // Measurements of the fitted video, with the window having side 1 each way.
    let (wide, tall) = ((video / window).min(1.0), (window / video).min(1.0) * (1.0 - 2.0 * bar));
    match fit {
        Fit::Auto => (1.0 / wide).min(1.0 / tall),
        Fit::Fill => (1.0 / wide).max(1.0 / tall),
        Fit::Original => 1.0,
    }.clamp(1.0, 4.0)
}

/// Height of the bar in a frame, as part of the video. `lit`: which rows of the window have light, from top to bottom.
/// Subtitles may occupy one of the two bars: the larger counts. `None` if the frame settles nothing.
fn bar(lit: &[bool], top: f64, tall: f64) -> Option<f64> {
    let at = |row: usize| (row as f64 - top) / tall;
    let first = lit.iter().position(|l| *l)?;
    let last = lit.len() - lit.iter().rev().position(|l| *l)?;
    let bar = at(first).max(1.0 - at(last));
    if bar > MOST { return None }
    Some(if bar < 0.015 { 0.0 } else { bar })
}

type ReadPixels = unsafe extern "system" fn(i32, i32, i32, i32, u32, u32, *mut c_void);

#[derive(Default)]
pub struct Eye {
    read: Cell<Option<ReadPixels>>,
    video: Cell<f64>, applied: Cell<f64>,
    /// The smallest bar seen and in how many frames.
    bar: Cell<Option<f64>>, seen: Cell<u32>,
    next: Cell<Option<Instant>>,
    /// Frames dropped when it was last looked at, and whether the light drawing is already on.
    drops: Cell<Option<(u32, Instant)>>, light: Cell<bool>,
}
/// Seconds between looks at the dropped frames, and how many are too many. A few are normal when starting and seeking.
const LOOK: Duration = Duration::from_secs(5);
const MANY: u32 = 12;
fn stutters(before: u32, now: u32) -> bool { now >= before.saturating_add(MANY) }
impl Eye {
    pub fn setup(&self, proc: &dyn Fn(&CStr) -> *const c_void) {
        let p = proc(c"glReadPixels");
        // SAFETY: glReadPixels pointer supplied by the context itself; the signature is OpenGL's.
        if !p.is_null() { self.read.set(Some(unsafe { std::mem::transmute::<*const c_void, ReadPixels>(p) })) }
    }
    pub fn reset(&self) { self.video.set(0.0); self.applied.set(0.0); self.bar.set(None); self.seen.set(0); self.next.set(None); self.drops.set(None); }
    fn known(&self) -> f64 { if self.seen.get() >= ENOUGH { self.bar.get().unwrap_or(0.0) } else { 0.0 } }
    /// Looks at a few columns of the frame just drawn. Called with mpv's context active; it almost never does anything.
    pub fn look(&self, width: u32, height: u32) {
        let (Some(read), video, zoom) = (self.read.get(), self.video.get(), self.applied.get()) else { return };
        if video <= 0.0 || zoom <= 0.0 || height < 100 || self.next.get().is_some_and(|n| Instant::now() < n) { return }
        self.next.set(Some(Instant::now() + Duration::from_millis(if self.seen.get() < ENOUGH { 700 } else { 4000 })));
        let (w, h) = (f64::from(width), f64::from(height));
        let tall = (w / video).min(h) * zoom;
        let mut lit = vec![false; height as usize];
        let mut px = vec![0u8; height as usize * 4];
        for c in 1..8 {
            let x = (w * f64::from(c) / 8.0) as i32;
            // SAFETY: active context and buffer of 1 x height RGBA pixels (0x1908) of one byte (0x1401).
            unsafe { read(x, 0, 1, height as i32, 0x1908, 0x1401, px.as_mut_ptr().cast()) }
            // OpenGL counts rows from the bottom.
            for (row, p) in lit.iter_mut().rev().zip(px.as_chunks::<4>().0) { *row |= p[0].max(p[1]).max(p[2]) > 26 }
        }
        if let Some(b) = bar(&lit, (h - tall) / 2.0, tall) { self.bar.set(Some(self.bar.get().map_or(b, |o| o.min(b)))); self.seen.set(self.seen.get() + 1) }
    }
}

impl App {
    /// If a TV cannot draw every frame, mpv changes to its light drawing until the app closes: smooth is better than sharp.
    fn lighten(&self) {
        if !crate::device::tv() || self.eye.light.get() { return }
        if self.eye.drops.get().is_some_and(|(_, at)| at.elapsed() < LOOK) { return }
        let Some(now) = self.player.get("frame-drop-count").and_then(|v| v.parse().ok()) else { return };
        if self.eye.drops.replace(Some((now, Instant::now()))).is_some_and(|(before, _)| stutters(before, now)) {
            note!("the video drops frames: light drawing");
            self.eye.light.set(true);
            if let Err(e) = self.player.command_async(&["apply-profile", "fast"]) { note!("fast profile: {e}") }
        }
    }
    /// Applies the chosen size. Called often: the window rotates and the bars are discovered along the way.
    pub fn refit(&self) {
        if self.ui.global::<Ui>().get_page() != Page::Player { return }
        self.lighten();
        let number = |k: &str| self.player.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.0);
        let Some(video) = number("video-params/aspect") else { return };
        let size = self.ui.window().size();
        if size.height == 0 { return }
        let turned = number("video-params/rotate").is_some_and(|r| r as i64 % 180 == 90);
        let video = if turned { 1.0 / video } else { video };
        let fit = self.st.borrow().settings.fit;
        let to = scale(fit, f64::from(size.width) / f64::from(size.height), video, self.eye.known());
        self.eye.video.set(video);
        if (to - self.eye.applied.get()).abs() < 0.004 { return }
        self.eye.applied.set(to);
        let _ = self.player.set("video-zoom", &format!("{:.4}", to.log2()));
        // With the picture enlarged, subtitles are placed relative to the screen so that they are not cut.
        let on = if to > 1.0 { "yes" } else { "no" };
        for k in ["sub-ass-force-margins", "stretch-image-subs-to-screen"] { let _ = self.player.set(k, on); }
    }
    pub fn show_fit(&self) {
        let t = self.ui.global::<Str>();
        let fit = self.st.borrow().settings.fit;
        self.ui.global::<Playback>().set_fit(match fit { Fit::Auto => t.get_fit_auto(), Fit::Fill => t.get_fit_fill(), Fit::Original => t.get_fit_original() });
    }
    /// `None`: moves to the next one.
    pub fn set_fit(&self, to: Option<Fit>) {
        { let s = &mut self.st.borrow_mut().settings; s.fit = to.unwrap_or(s.fit.next()); }
        self.show_fit();
        self.refit();
        self.say(self.ui.global::<Playback>().get_fit());
        self.save_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_few_lost_frames_are_normal() { assert!(!stutters(3, 10) && stutters(3, 15) && !stutters(40, 0)); }
    fn near(a: f64, b: f64) { assert!((a - b).abs() < 0.01, "{a} no es {b}") }
    #[test]
    fn grows_without_losing_picture() {
        let (phone, video) = (2340.0 / 1080.0, 16.0 / 9.0);
        // Without bars it cannot be enlarged without cutting.
        near(scale(Fit::Auto, phone, video, 0.0), 1.0);
        // 2.39:1 film inside 16:9: grows until it touches the sides.
        let bar = (1.0 - video / 2.39) / 2.0;
        near(scale(Fit::Auto, phone, video, bar), phone / video);
        near(scale(Fit::Fill, phone, video, bar), 2.39 / video);
        near(scale(Fit::Fill, phone, video, 0.0), phone / video);
        near(scale(Fit::Original, phone, video, bar), 1.0);
        // In portrait it is never cropped.
        near(scale(Fit::Fill, 1.0 / phone, video, bar), 1.0);
        near(scale(Fit::Auto, 0.0, video, bar), 1.0);
    }
    #[test]
    fn measures_the_bars() {
        let rows = |from: usize, to: usize| (0..1000).map(|i| (from..to).contains(&i)).collect::<Vec<_>>();
        near(bar(&rows(128, 872), 0.0, 1000.0).unwrap(), 0.128);
        // Subtitles inside the bottom bar.
        near(bar(&rows(128, 960), 0.0, 1000.0).unwrap(), 0.128);
        near(bar(&rows(0, 1000), 0.0, 1000.0).unwrap(), 0.0);
        // All black, or just a logo in the centre.
        assert_eq!(bar(&rows(0, 0), 0.0, 1000.0), None);
        assert_eq!(bar(&rows(400, 600), 0.0, 1000.0), None);
        // Already enlarged: the video starts above the window.
        near(bar(&rows(46, 954), -110.0, 1220.0).unwrap(), 0.128);
    }
}
