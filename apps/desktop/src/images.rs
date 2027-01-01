//! Downloading, disk cache and downsizing of posters outside the interface thread.
use lumbra_core::{Error, Result, http};
use sha2::{Digest, Sha256};
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use tokio::sync::Semaphore;

const MAX_DISK: u64 = 250 << 20;
/// TVs have a few gigabytes for everything.
const TV_DISK: u64 = 100 << 20;

/// Size of the covers that fill the screen.
pub const WIDE: (u32, u32) = (1280, 720);

/// What the home paints over the cover, applied to the image itself. TVs draw slowly, and each gradient repaints the whole screen.
#[derive(Clone, Copy)]
pub struct Shade {
    pub to: [u8; 3],
    /// How much of the height the menu's shadow takes.
    pub menu: f32,
}

pub struct Images { http: reqwest::Client, dir: PathBuf, net: Semaphore, /** Images being opened at once. */ slots: Semaphore, /** Apart, so that the cover does not wait behind the posters. */ wide: Semaphore, turn: AtomicU64 }

impl Images {
    pub fn new(http: reqwest::Client, dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        // Each one takes several megabytes while it is being opened, and TVs have few.
        Self { http, dir, net: Semaphore::new(6), slots: Semaphore::new(if crate::device::tv() { 3 } else { 6 }), wide: Semaphore::new(2), turn: AtomicU64::new(0) }
    }
    fn path(&self, url: &str) -> PathBuf { self.dir.join(Sha256::digest(url.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect::<String>()) }

    /// A full screen image for a TV. The first time it is stored small, because opening the original takes several tenths of a second.
    pub async fn small(&self, url: &str) -> Result<SharedPixelBuffer<Rgb8Pixel>> {
        let ready = self.path(url).with_extension("wide");
        match tokio::fs::read(&ready).await {
            Ok(b) => tokio::task::spawn_blocking(move || { used(&ready); decode(&b, WIDE.0, WIDE.1) }).await.map_err(|e| Error::Data(e.to_string()))?,
            Err(_) => self.shrink(url, ready).await,
        }
    }
    /// The same, already shaded for the home.
    pub async fn cover(&self, url: &str, shade: Shade) -> Result<SharedPixelBuffer<Rgb8Pixel>> {
        let out = self.small(url).await?;
        tokio::task::spawn_blocking(move || shaded(&out, shade)).await.map_err(|e| Error::Data(e.to_string()))
    }
    async fn shrink(&self, url: &str, ready: PathBuf) -> Result<SharedPixelBuffer<Rgb8Pixel>> {
        let _slot = self.wide.acquire().await.map_err(|_| Error::Timeout)?;
        let r = self.http.get(url).send().await?;
        if !r.status().is_success() { return Err(Error::Status(r.status().as_u16())) }
        let bytes = http::read_limited(r, 12 << 20).await?;
        let (small, out) = tokio::task::spawn_blocking(move || {
            let out = decode(&bytes, WIDE.0, WIDE.1)?;
            let mut small = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut small, 88).encode(out.as_bytes(), out.width(), out.height(), image::ExtendedColorType::Rgb8).map_err(|e| Error::Data(e.to_string()))?;
            Ok::<_, Error>((small, out))
        }).await.map_err(|e| Error::Data(e.to_string()))??;
        let _ = tokio::fs::write(&ready, small).await;
        Ok(out)
    }
    /// The selection has moved: what was being prepared for the previous place no longer matters.
    pub fn next_turn(&self) -> u64 { self.turn.fetch_add(1, Ordering::Relaxed) + 1 }
    /// Stores the covers of the titles nearby, one by one, while the selection does not move.
    pub async fn prepare(&self, urls: Vec<String>, turn: u64) {
        for url in urls {
            if self.turn.load(Ordering::Relaxed) != turn { return }
            let ready = self.path(&url).with_extension("wide");
            if !tokio::fs::try_exists(&ready).await.unwrap_or(true) { let _ = tokio::time::timeout(TIMEOUT, self.shrink(&url, ready)).await; }
        }
    }

    /// Image cropped to the requested size, in pixels.
    pub async fn load(&self, url: &str, w: u32, h: u32) -> Result<SharedPixelBuffer<Rgb8Pixel>> {
        let path = self.path(url);
        let logo = url.ends_with(lumbra_core::m3u::LOGO);
        let (bytes, fresh) = match tokio::fs::read(&path).await {
            Ok(b) => (b, false),
            Err(_) => {
                let _place = self.net.acquire().await.map_err(|_| Error::Timeout)?;
                let r = self.http.get(url).send().await?;
                if !r.status().is_success() { return Err(Error::Status(r.status().as_u16())) }
                (http::read_limited(r, 12 << 20).await?, true)
            }
        };
        let _slot = self.slots.acquire().await.map_err(|_| Error::Timeout)?;
        let place = path.clone();
        let (bytes, out) = tokio::task::spawn_blocking(move || { if !fresh { used(&place) } let out = if logo { framed(&bytes, w, h) } else { decode(&bytes, w, h) }; (bytes, out) }).await.map_err(|e| Error::Data(e.to_string()))?;
        let out = out?;
        if fresh { let _ = tokio::fs::write(&path, bytes).await; }
        Ok(out)
    }

    /// Deletes what has gone longest without being used if the cache goes over the limit.
    pub fn prune(dir: &Path) { Self::prune_to(dir, if crate::device::tv() { TV_DISK } else { MAX_DISK }) }
    fn prune_to(dir: &Path, max: u64) {
        let mut files: Vec<(SystemTime, u64, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
            .filter_map(|e| { let m = e.metadata().ok()?; m.is_file().then(|| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len(), e.path())) }).collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort();
        for (_, size, path) in files {
            if total <= max { break }
            if std::fs::remove_file(path).is_ok() { total -= size }
        }
    }
}

/// Marks the file as in use, at most once a day: a write each time would wear out a TV's storage.
fn used(path: &Path) {
    let now = SystemTime::now();
    let old = std::fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|m| now.duration_since(m).is_ok_and(|d| d > Duration::from_secs(86_400)));
    if old && let Ok(f) = std::fs::File::options().write(true).open(path) { let _ = f.set_modified(now); }
}

fn decode(bytes: &[u8], w: u32, h: u32) -> Result<SharedPixelBuffer<Rgb8Pixel>> {
    let bad = |e: &dyn std::fmt::Display| Error::Data(e.to_string());
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| bad(&e))?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(8000), Some(8000), Some(160 << 20));
    reader.limits(limits);
    let img = reader.decode().map_err(|e| bad(&e))?;
    let scale = (w as f32 / img.width() as f32).max(h as f32 / img.height() as f32);
    // It is never enlarged: it would only take more memory.
    let img = if scale < 1.0 {
        let (nw, nh) = ((img.width() as f32 * scale).ceil() as u32, (img.height() as f32 * scale).ceil() as u32);
        img.thumbnail_exact(nw.max(1), nh.max(1))
    } else { img };
    let rgb = img.into_rgb8();
    Ok(SharedPixelBuffer::clone_from_slice(rgb.as_raw(), rgb.width(), rgb.height()))
}

/// Cuts the image to the shape of the screen, from the top, and darkens it like the gradients in `HomePage` and `NavBar`.
fn shaded(img: &SharedPixelBuffer<Rgb8Pixel>, shade: Shade) -> SharedPixelBuffer<Rgb8Pixel> {
    let (iw, ih) = (img.width() as usize, img.height() as usize);
    let (w, h) = if iw * 9 > ih * 16 { (ih * 16 / 9, ih) } else { (iw, iw * 9 / 16) };
    let (w, h) = (w.max(1), h.clamp(1, ih.max(1)));
    // How much of the image is left, out of 256: the shadow of the text, the one at the bottom and the menu's.
    let mix = |v: f32, from: f32, to: f32, a: f32, b: f32| a + (b - a) * ((v - from) / (to - from)).clamp(0.0, 1.0);
    let left = |x: f32| 1.0 - if x < 0.38 { mix(x, 0.0, 0.38, 0.92, 0.55) } else { mix(x, 0.38, 0.72, 0.55, 0.0) };
    let below = |y: f32| { let up = (1.0 - y) / 0.72; 1.0 - if up < 0.42 { mix(up, 0.0, 0.42, 1.0, 0.94) } else { mix(up, 0.42, 1.0, 0.94, 0.0) } };
    let menu = |y: f32| 1.0 - if y < shade.menu { mix(y, 0.0, shade.menu, 0.9, 0.0) } else { 0.0 };
    let across: Vec<f32> = (0..w).map(|x| left((x as f32 + 0.5) / w as f32) * 256.0).collect();
    let skip = (iw - w) / 2;
    let mut out = SharedPixelBuffer::<Rgb8Pixel>::new(w as u32, h as u32);
    for (y, (to, from)) in out.make_mut_slice().chunks_exact_mut(w).zip(img.as_slice().chunks_exact(iw.max(1))).enumerate() {
        let v = (y as f32 + 0.5) / h as f32;
        let down = below(v) * menu(v);
        for ((o, i), a) in to.iter_mut().zip(&from[skip..]).zip(&across) {
            let keep = (a * down) as i32;
            let one = |c: u8, to: u8| (i32::from(to) + (((i32::from(c) - i32::from(to)) * keep + 128) >> 8)) as u8;
            *o = Rgb8Pixel { r: one(i.r, shade.to[0]), g: one(i.g, shade.to[1]), b: one(i.b, shade.to[2]) };
        }
    }
    out
}

/// A whole logo centred on grey: there are white logos and black logos.
fn framed(bytes: &[u8], w: u32, h: u32) -> Result<SharedPixelBuffer<Rgb8Pixel>> {
    let bad = |e: &dyn std::fmt::Display| Error::Data(e.to_string());
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| bad(&e))?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(8000), Some(8000), Some(160 << 20));
    reader.limits(limits);
    let logo = reader.decode().map_err(|e| bad(&e))?;
    let (iw, ih) = ((w * 3 / 4).max(1), (h * 3 / 4).max(1));
    let logo = if logo.width() > iw || logo.height() > ih { logo.thumbnail(iw, ih) } else { logo }.into_rgba8();
    let mut out = image::RgbaImage::from_pixel(w, h, image::Rgba([74, 76, 82, 255]));
    image::imageops::overlay(&mut out, &logo, i64::from((w - logo.width()) / 2), i64::from((h - logo.height()) / 2));
    let rgb = image::DynamicImage::ImageRgba8(out).into_rgb8();
    Ok(SharedPixelBuffer::clone_from_slice(rgb.as_raw(), w, h))
}

pub const TIMEOUT: Duration = Duration::from_secs(20);

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_what_is_used() {
        use std::time::{Duration, SystemTime};
        let dir = std::env::temp_dir().join(format!("lumbra-prune-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, days) in [("a", 9), ("b", 8), ("c", 7)] {
            std::fs::write(dir.join(name), [0; 100]).unwrap();
            std::fs::File::options().write(true).open(dir.join(name)).unwrap().set_modified(SystemTime::now() - Duration::from_secs(days * 86_400)).unwrap();
        }
        // The oldest one has just been seen: the next one goes.
        super::used(&dir.join("a"));
        super::Images::prune_to(&dir, 200);
        assert!(dir.join("a").exists() && !dir.join("b").exists() && dir.join("c").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn shades_like_the_gradients() {
        use slint::{Rgb8Pixel, SharedPixelBuffer};
        let white = |w, h| { let mut b = SharedPixelBuffer::<Rgb8Pixel>::new(w, h); b.make_mut_slice().fill(Rgb8Pixel { r: 255, g: 255, b: 255 }); b };
        let shade = super::Shade { to: [6, 16, 11], menu: 0.17 };
        let out = super::shaded(&white(1280, 720), shade);
        let at = |x: usize, y: usize| out.as_slice()[y * 1280 + x];
        // Clean above on the right, the background colour at the bottom and almost dark next to the text.
        assert_eq!((out.width(), out.height(), at(1270, 190).r), (1280, 720, 255));
        assert_eq!((at(1270, 719).r, at(1270, 719).g, at(1270, 719).b), (6, 16, 11));
        assert!(at(2, 190).r < 30 && at(486, 190).r.abs_diff(118) < 4 && at(1270, 0).r < 35);
        // A poster is cut to the shape of the screen.
        let tall = super::shaded(&white(300, 450), shade);
        assert_eq!((tall.width(), tall.height()), (300, 168));
        let long = super::shaded(&white(1000, 100), shade);
        assert_eq!((long.width(), long.height()), (177, 100));
    }
    #[test]
    fn shrinks_and_rejects_garbage() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(800, 1200).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let out = super::decode(&png, 200, 300).unwrap();
        assert_eq!((out.width(), out.height()), (200, 300));
        // The logo is not distorted or cropped.
        let logo = super::framed(&png, 200, 100).unwrap();
        assert_eq!((logo.width(), logo.height(), logo.as_slice()[0].r, logo.as_slice()[50 * 200 + 100].r), (200, 100, 74, 0));
        assert!(super::decode(b"no soy una imagen", 10, 10).is_err());
    }
}
