//! The complete app: screens and state. The desktop and Android only provide the startup.
#[macro_use]
pub mod report;
mod account;
mod app;
mod bells;
mod browse;
mod captions;
mod channels;
mod dates;
mod discover;
mod extra;
mod files;
mod fix;
mod fit;
mod flags;
mod gl;
#[doc(hidden)]
mod cloud;
pub mod device;
#[cfg(feature = "script")]
mod script;
mod guide;
mod images;
mod import;
mod limit;
mod market;
pub mod notices;
mod going;
mod offline;
mod pairing;
mod people;
mod playback;
mod rate;
mod remote;
mod room;
mod sagas;
mod settings;
mod shelf;
mod sources;
mod thumbs;
mod tv;

slint::include_modules!();

/// Name of the app being built (Lumbra or one of `brands/`) and the same in lower case, for the system.
pub const BRAND: &str = env!("BRAND_NAME");
pub const BRAND_ID: &str = env!("BRAND_ID");

use lumbra_mpv::Renderer;
use slint::{ComponentHandle, GraphicsAPI, RenderingState};
use std::cell::RefCell;
use std::rc::Rc;

/// Opens the app and does not return until it closes. `target`: video or link to open at startup.
pub fn run(target: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    report::catch_crashes();
    // On Android its startup already chooses it.
    #[cfg(not(target_os = "android"))]
    slint::BackendSelector::new().require_opengl().select()?;
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(4).thread_name(BRAND_ID).enable_all().build()?;
    let ui = AppWindow::new()?;
    #[cfg(target_os = "android")]
    device::add_letters();
    ui.global::<Ui>().set_mobile(cfg!(target_os = "android") || (cfg!(feature = "script") && std::env::var_os("LUMBRA_TV").is_some()));
    ui.global::<Ui>().set_touch(device::touch());
    ui.global::<Theme>().set_brisk(device::tv());
    ui.global::<Ui>().set_can_listen(device::can_listen());
    let app = app::App::start(ui.clone_strong(), runtime.handle().clone())?;

    let renderer: Rc<RefCell<Option<Renderer>>> = Rc::default();
    ui.window().set_rendering_notifier({
        let (weak, app) = (ui.as_weak(), Rc::downgrade(&app));
        let mut canvas = gl::Canvas::default();
        move |state, api| match state {
            #[cfg(feature = "script")]
            RenderingState::RenderingSetup => if let GraphicsAPI::NativeOpenGL { get_proc_address } = api { script::setup(get_proc_address) },
            RenderingState::BeforeRendering => {
                let (Some(ui), Some(app)) = (weak.upgrade(), app.upgrade()) else { return };
                if !app.zoom_held() { slint::Timer::single_shot(std::time::Duration::ZERO, || app::with(|a| a.apply_zoom())) }
                let playing = ui.global::<Ui>().get_page() == Page::Player;
                if playing && renderer.borrow().is_none() && app.waiting.borrow().is_some() && let GraphicsAPI::NativeOpenGL { get_proc_address } = api {
                    let redraw = weak.clone();
                    let made = canvas.with(|| app.player.renderer(get_proc_address, move || {
                        let _ = redraw.upgrade_in_event_loop(|ui| ui.window().request_redraw());
                    }));
                    match made {
                        Some(Ok(r)) => {
                            // Without a graphics card, mpv's quality drawing stutters, and Ubuntu 24.04's comes out black.
                            if gl::no_gpu(get_proc_address) && let Err(e) = app.player.command_async(&["apply-profile", "fast"]) { note!("fast profile: {e}") }
                            *renderer.borrow_mut() = Some(r); app.video_ready.set(true)
                        }
                        Some(Err(e)) => note!("no video: {e}"),
                        None => note!("no context for the video"),
                    }
                    app.eye.setup(get_proc_address);
                    // Outside the drawing: opening the video changes the interface.
                    let app = Rc::downgrade(&app);
                    slint::Timer::single_shot(std::time::Duration::ZERO, move || if let Some(a) = app.upgrade() { a.load_waiting() });
                }
                // Video memory is not kept outside the player.
                if !playing && app.waiting.borrow().is_none() && let Some(r) = renderer.take() { app.video_ready.set(false); canvas.with(move || drop(r)); canvas.free(); }
                let held = renderer.borrow();
                let Some(r) = &*held else { return };
                let _fresh = r.has_new_frame();
                if playing {
                    let size = ui.window().size();
                    canvas.paint(size.width, size.height, |to| { let _ = r.draw(to, size.width, size.height); }, || app.eye.look(size.width, size.height));
                    #[cfg(feature = "script")]
                    script::video_frame(_fresh);
                }
            }
            RenderingState::AfterRendering => {
                if let Some(r) = &*renderer.borrow() { r.report_swap() }
                #[cfg(feature = "script")]
                script::frame(weak.upgrade().map(|ui| ui.window().size()));
            }
            RenderingState::RenderingTeardown => {
                // Android removes the window when going to the background, not only on closing.
                #[cfg(target_os = "android")]
                if let Some(a) = app.upgrade() { a.suspend() }
                if let Some(r) = renderer.take() { canvas.with(move || drop(r)); }
                canvas = gl::Canvas::default();
                if let Some(a) = app.upgrade() { a.video_ready.set(false) }
            }
            _ => {}
        }
    })?;

    #[cfg(feature = "script")]
    let _script = script::start(&app);
    if let Some(target) = target { app.open_external(&target) }
    app.open_wanted();
    ui.run()?;
    app.close_player();
    app.finish_update();
    app::App::finish();
    runtime.shutdown_timeout(std::time::Duration::from_millis(500));
    Ok(())
}

/// Empties the download queue without an interface, for the Android service. `tell`: title, detail and percentage
/// (-1 if unknown, 100 when finished and -2 if it has failed).
pub fn download_queue(dir: &std::path::Path, wifi: impl Fn() -> bool, tell: impl Fn(&str, &str, i32)) {
    use lumbra_core::{Error, download::{self, Report}, http, store::Store};
    let work = || -> lumbra_core::Result<()> {
        let client = http::client()?;
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| Error::Storage(e.to_string()))?;
        let main = Store::open(&dir.join("lumbra.db"))?;
        let allowed = || wifi() || !main.setting(1, offline::WIFI).ok().flatten().unwrap_or(false);
        let tell = |r: Report<'_>| match r {
            Report::Working { title, done, total, speed } => tell(title, &format!("{} / {} · {:.1} MB/s", offline::size(done), if total > 0 { offline::size(total) } else { "?".into() }, speed as f64 / 1e6), (done * 100).checked_div(total).map_or(-1, |p| p.min(99) as i32)),
            Report::Waiting { title } => tell(title, "Wi-Fi…", -1),
            Report::Done { title, size } => tell(title, &offline::size(size), 100),
            Report::Failed { title } => tell(title, "", -2),
        };
        // Everyone's queue, until nothing is left in any of them.
        loop {
            let all = people::files(dir).iter().map(|p| Store::open(p)).collect::<lumbra_core::Result<Vec<_>>>()?;
            if !all.iter().any(|s| s.offline(None).is_ok_and(|v| v.iter().any(|o| o.pending()))) { return Ok(()) }
            for s in &all { rt.block_on(download::work(s, &client, allowed, tell))?; }
        }
    };
    if let Err(e) = work() { note!("downloads: {e}") }
}
