//! Tests of the real interface: `LUMBRA_SCRIPT="wait 3000; key Down; shot inicio; quit"` with screenshots in `LUMBRA_OUT`.
use crate::app::App;
use lumbra_mpv::Player;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Frames { last: Option<Instant>, millis: Vec<f32>, video: u32 }
thread_local!(static FRAMES: RefCell<Frames> = RefCell::default());

type ReadPixels = unsafe extern "system" fn(i32, i32, i32, i32, u32, u32, *mut std::ffi::c_void);
thread_local! {
    static READ: std::cell::Cell<Option<ReadPixels>> = const { std::cell::Cell::new(None) };
    static WANTED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}
pub fn setup(proc: &dyn Fn(&std::ffi::CStr) -> *const std::ffi::c_void) {
    let p = proc(c"glReadPixels");
    // SAFETY: glReadPixels pointer supplied by the context itself; the signature is OpenGL's.
    if !p.is_null() { READ.set(Some(unsafe { std::mem::transmute::<*const std::ffi::c_void, ReadPixels>(p) })) }
}
/// Saves the frame already composed, video included, which "shot" does not capture.
fn save_frame(size: slint::PhysicalSize) {
    let (Some(path), Some(read)) = (WANTED.take(), READ.get()) else { return };
    let (w, h) = (size.width as usize, size.height as usize);
    let mut px = vec![0u8; w * h * 4];
    // SAFETY: context active during the draw callback and buffer of w*h RGBA pixels (0x1908) of one byte (0x1401).
    unsafe { read(0, 0, w as i32, h as i32, 0x1908, 0x1401, px.as_mut_ptr().cast()) }
    let rgb: Vec<u8> = px.chunks_exact(w * 4).rev().flat_map(|r| r.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]])).collect();
    let _ = image::save_buffer(path, &rgb, size.width, size.height, image::ExtendedColorType::Rgb8);
}

pub fn frame(size: Option<slint::PhysicalSize>) {
    if let Some(s) = size { save_frame(s) }
    FRAMES.with_borrow_mut(|f| { let now = Instant::now(); if let Some(l) = f.last.replace(now) { f.millis.push((now - l).as_secs_f32() * 1000.0) } })
}
pub fn video_frame(fresh: bool) { FRAMES.with_borrow_mut(|f| f.video += u32::from(fresh)) }

fn report(name: &str) -> String {
    FRAMES.with_borrow_mut(|f| {
        let (mut m, video) = (std::mem::take(&mut f.millis), std::mem::take(&mut f.video));
        f.last = None;
        // Long pauses are rest, not slowness.
        m.retain(|v| *v < 250.0);
        if m.is_empty() { return format!("{name}: no frames\n") }
        m.sort_by(f32::total_cmp);
        let at = |p: f32| m[((m.len() - 1) as f32 * p) as usize];
        format!("{name}: {} fotogramas, {:.0} fps, p50 {:.1} ms, p99 {:.1} ms, max {:.1} ms, >16,7 ms: {}, video nuevos: {video}\n",
            m.len(), m.len() as f32 * 1000.0 / m.iter().sum::<f32>(), at(0.5), at(0.99), at(1.0), m.iter().filter(|v| **v > 16.7).count())
    })
}

fn stats(p: &Player) -> String {
    ["hwdec-current", "video-codec", "video-params/w", "video-params/h", "frame-drop-count", "decoder-frame-drop-count", "aid", "sid", "time-pos"].iter().map(|k| format!("  {k} = {}\n", p.get(k).unwrap_or_default())).collect()
}

pub fn start(app: &Rc<App>) -> Option<Timer> {
    let mut steps: VecDeque<String> = std::env::var("LUMBRA_SCRIPT").ok()?.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let out = PathBuf::from(std::env::var_os("LUMBRA_OUT").unwrap_or_else(|| ".".into()));
    let _ = std::fs::write(out.join("pid.txt"), std::process::id().to_string());
    let (weak, timer) = (Rc::downgrade(app), Timer::default());
    let mut mouse = slint::LogicalPosition::default();
    let (mut until, mut log) = (Instant::now(), String::new());
    timer.start(TimerMode::Repeated, Duration::from_millis(15), move || {
        let Some(app) = weak.upgrade() else { return };
        if Instant::now() < until { return }
        let Some(step) = steps.pop_front() else { return };
        let (cmd, arg) = step.split_once(' ').unwrap_or((&step, ""));
        let send = |t: slint::SharedString| {
            app.ui.window().dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
            app.ui.window().dispatch_event(WindowEvent::KeyReleased { text: t });
        };
        match cmd {
            "wait" => until = Instant::now() + Duration::from_millis(arg.parse().unwrap_or(0)),
            "key" => {
                let (name, times) = arg.split_once(" x").map_or((arg, 1), |(n, t)| (n, t.parse().unwrap_or(1)));
                send(match name { "Up" => Key::UpArrow.into(), "Down" => Key::DownArrow.into(), "Left" => Key::LeftArrow.into(), "Right" => Key::RightArrow.into(), "Enter" => Key::Return.into(), "Esc" => Key::Escape.into(), "Del" => Key::Delete.into(), "PageUp" => Key::PageUp.into(), "PageDown" => Key::PageDown.into(), k => k.into() });
                if times > 1 { steps.push_front(format!("key {name} x{}", times - 1)) }
                until = Instant::now() + Duration::from_millis(110);
            }
            // Mouse, in logical pixels: "move x y", "click x y" and "wheel dx dy" over the last point.
            "move" | "click" | "wheel" => {
                let n: Vec<f32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect();
                let &[x, y] = n.as_slice() else { log += &format!("faltan coordenadas: {step}\n"); return };
                let w = app.ui.window();
                if cmd == "wheel" { w.dispatch_event(WindowEvent::PointerScrolled { position: mouse, delta_x: x, delta_y: y }) }
                else { mouse = slint::LogicalPosition::new(x, y); w.dispatch_event(WindowEvent::PointerMoved { position: mouse }) }
                if cmd == "click" {
                    let button = slint::platform::PointerEventButton::Left;
                    w.dispatch_event(WindowEvent::PointerPressed { position: mouse, button });
                    w.dispatch_event(WindowEvent::PointerReleased { position: mouse, button });
                }
                until = Instant::now() + Duration::from_millis(110);
            }
            // Finger: "drag x1 y1 x2 y2" drags in ten steps.
            "drag" => {
                let n: Vec<f32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect();
                let &[x1, y1, x2, y2] = n.as_slice() else { log += &format!("faltan coordenadas: {step}\n"); return };
                let button = slint::platform::PointerEventButton::Left;
                let at = |k: f32| slint::LogicalPosition::new(x1 + (x2 - x1) * k, y1 + (y2 - y1) * k);
                app.ui.window().dispatch_event(WindowEvent::PointerMoved { position: at(0.0) });
                app.ui.window().dispatch_event(WindowEvent::PointerPressed { position: at(0.0), button });
                steps.push_front(format!("up {x2} {y2}"));
                for i in (1..=10).rev() { let p = at(i as f32 / 10.0); steps.push_front(format!("to {} {}", p.x, p.y)); }
            }
            "to" | "up" => {
                let n: Vec<f32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect();
                let &[x, y] = n.as_slice() else { return };
                let position = slint::LogicalPosition::new(x, y);
                app.ui.window().dispatch_event(if cmd == "to" { WindowEvent::PointerMoved { position } } else { WindowEvent::PointerReleased { position, button: slint::platform::PointerEventButton::Left } });
                until = Instant::now() + Duration::from_millis(16);
            }
            "text" => for c in arg.chars() { send(c.to_string().into()) },
            // The last six-digit code written by the test account server.
            "code" => for c in std::fs::read_to_string(arg).unwrap_or_default().trim().chars().rev().take(6).collect::<Vec<_>>().into_iter().rev() { send(c.to_string().into()) },
            // The code for another device, from one test to another: "give file" saves it and "type file" types it.
            "give" => { let _ = std::fs::write(arg, app.st.borrow().giving.as_ref().map_or("", |g| &g.0)); }
            "type" => for c in std::fs::read_to_string(arg).unwrap_or_default().trim().chars() { send(c.to_string().into()) },
            "shot" => match app.ui.window().take_snapshot() {
                Ok(b) => { let _ = image::save_buffer(out.join(format!("{arg}.png")), b.as_bytes(), b.width(), b.height(), image::ExtendedColorType::Rgba8); }
                Err(e) => log += &format!("captura {arg}: {e}\n"),
            },
            "frame" => { WANTED.set(Some(out.join(format!("{arg}.png")))); app.ui.window().request_redraw(); until = Instant::now() + Duration::from_millis(300); }
            // Video and subtitles without the interface, even if the window is covered. Advances to the next one. "place x y" moves it off the screen.
            "film" => { let _ = app.player.command(&["screenshot-to-file", &out.join(format!("{arg}.png")).to_string_lossy(), "subtitles"]); let _ = app.player.command(&["frame-step"]); until = Instant::now() + Duration::from_millis(180); }
            "mpv" => if let Some((k, v)) = arg.split_once(' ') { let _ = app.player.set(k, v); }
            "place" => { let n: Vec<i32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect(); if let &[x, y] = n.as_slice() { app.ui.window().set_position(slint::PhysicalPosition::new(x, y)) } }
            "size" => { let n: Vec<f32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect(); if let &[w, h] = n.as_slice() { app.ui.window().set_size(slint::LogicalSize::new(w, h)) } until = Instant::now() + Duration::from_millis(400) }
            "page" => if let Some(p) = [("home", crate::Page::Home), ("browse", crate::Page::Browse), ("search", crate::Page::Search), ("library", crate::Page::Library), ("downloads", crate::Page::Downloads), ("addons", crate::Page::Addons), ("settings", crate::Page::Settings), ("profiles", crate::Page::Profiles), ("more", crate::Page::More), ("tv", crate::Page::Tv)].iter().find(|p| p.0 == arg) { app.ui.global::<crate::Ui>().invoke_go(p.1) },
            // Details of a title without searching for it: "open id type name".
            "open" => { let p: Vec<&str> = arg.splitn(3, ' ').collect(); if let &[id, kind, name] = p.as_slice() { app.open_item(crate::shelf::Card { id: id.into(), kind: kind.into(), name: name.into(), ..Default::default() }) } }
            // Rooms: "room new" creates one, "room save file" saves its code and "room join file" joins.
            "room" => match arg.split_once(' ') { Some(("save", f)) => { let _ = std::fs::write(f, app.ui.global::<crate::Room>().get_code().as_str()); } Some(("join", f)) => app.enter_room(std::fs::read_to_string(f).ok().as_deref()), _ => app.enter_room(None) },
            // Remote: "remote offer", "remote press up", "remote text something", "remote bring", "remote send 0" and "remote log name".
            "remote" => match arg.split_once(' ').unwrap_or((arg, "")) {
                ("offer", _) => app.offer_remote(), ("open", _) => app.open_remote(), ("press", k) => app.remote_press(k), ("text", t) => app.remote_text(t), ("bring", _) => app.bring(),
                ("send", i) => app.send_device(i.parse().unwrap_or(0)),
                (_, n) => { let g = app.ui.global::<crate::RemotePad>(); log += &format!("{n}: paso {} «{}» {} pausa={} volumen={}\n", g.get_step(), g.get_title(), g.get_time(), g.get_paused(), g.get_volume()); }
            },
            // "market" opens the recommended add-ons; "import file"; "limit" moves to the next limit of the active profile and "limit 5" leaves five seconds.
            // Account panel on a step: 0 sign in, 1 create, 6 delete.
            "account" => app.open_account(arg.parse().unwrap_or(0)),
            // "signin email password" presses the button of the panel; "signout" leaves the account.
            "signin" => if let Some((email, pass)) = arg.split_once(' ') { app.submit_account(0, email, pass) },
            "keep" => if let Some((name, value)) = arg.split_once(' ') { app.save_secret(name, value); },
            // "member password" signs in whoever in the family was tapped; "seat email" is who that is.
            "seat" => { let g = app.ui.global::<crate::Account>(); app.open_account(7); g.set_email(arg.into()); }
            "member" => app.submit_account(7, arg, ""),
            "signout" => app.account_action(crate::settings::Key::Logout),
            "mine" => { let g = app.ui.global::<crate::Account>(); log += &format!("{arg}: user={} library={} addons={} profiles={} pending={} keys={} error={}\n", app.store.account().email, app.store.library(1).map_or(0, |l| l.len()), app.st.borrow().addons.len(), app.store.profiles().map_or(0, |p| p.len()), app.store.is_pending(), crate::account::shared_keys().filter(|n| crate::settings::secret(n).is_some()).count(), g.get_error()); }
            "market" => app.open_market(),
            "legal" => app.show_legal(),
            "import" => if arg.is_empty() { app.open_import() } else { app.import_file(arg.into(), false) },
            "tweak" => app.tweak(arg),
            "limit" => { let p = app.st.borrow().profile; if arg.is_empty() { app.turn_limit(p) } else { app.leave_time(arg.parse().unwrap_or(0.0)) } }
            "subs" => log += &format!("{arg}: {:?} {} sid={} segundo={} velocidad={} retraso={} «{}» / «{}»\n", (app.sub_file(), app.syncing.get()), app.player.get("time-pos").unwrap_or_default(), app.player.get("sid").unwrap_or_default(), app.player.get("secondary-sid").unwrap_or_default(), app.player.get("sub-speed").unwrap_or_default(), app.player.get("sub-delay").unwrap_or_default(), app.player.get("sub-text").unwrap_or_default(), app.player.get("secondary-sub-text").unwrap_or_default()),
            // "choose English" chooses the downloaded ones in that language.
            "choose" => { let i = app.st.borrow().playing.as_ref().and_then(|p| p.external.iter().position(|e| format!("{:?}", e.0) == arg)); app.choose_by_hand(&i.map_or(arg.into(), |i| format!("x{i}"))) }
            "second" => { app.st.borrow_mut().settings.subtitles2 = app.tracks().iter().filter_map(|t| t.lang).find(|l| format!("{l:?}") == arg).or(Some(lumbra_core::lang::Lang::Castellano)); app.choose_second() }
            "clock" => log += &format!("{arg}: {} pausa={} sala={}\n", app.player.get("time-pos").unwrap_or_default(), app.player.get("pause").unwrap_or_default(), app.in_room()),
            "language" => { app.st.borrow_mut().settings.language = arg.into(); app.apply_settings() }
            "restore" => app.restore_file(arg),
            "reset" => drop(report("")),
            "report" => log += &report(arg),
            "stats" => log += &stats(&app.player),
            "quit" => { let _ = std::fs::write(out.join("script.txt"), &log); let _ = slint::quit_event_loop(); }
            _ => log += &format!("orden desconocida: {step}\n"),
        }
    });
    Some(timer)
}
