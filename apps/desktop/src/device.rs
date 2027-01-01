//! What is asked of the device: screen on, rotation, brightness, floating window and notifications.

/// How the screen should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Browsing: however the user holds it and with the system bars.
    Free,
    /// Watching a video full screen, landscape or portrait.
    Video { wide: bool },
    /// Leaving the app while keeping it open in the background.
    Leave,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level { Brightness, Volume }

/// What is playing, for the controls outside the app.
#[derive(Debug, Clone)]
pub struct Now { pub title: String, pub paused: bool, pub position: f64, pub duration: f64, pub speed: f64, pub next: bool }
/// What is requested from them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order { Play, Pause, Next, Forward, Back, Seek(f64) }
/// From any thread.
pub fn order(o: Order) { let _ = slint::invoke_from_event_loop(move || crate::app::with(|a| a.obey(o))); }

/// What only exists on Android; its startup provides it.
pub trait Device: Send + Sync {
    fn keep_on(&self, on: bool);
    fn screen(&self, to: Screen);
    /// Floating window. `auto`: appears on its own when leaving the app. `now`: appears at once.
    fn float(&self, auto: bool, now: bool, size: (i32, i32));
    /// From 0 to 1.
    fn level(&self, what: Level) -> f32;
    fn set_level(&self, what: Level, to: f32);
    /// Starts the download service, which goes on even if the app is closed.
    fn download(&self);
    fn playing(&self, now: Option<Now>);
    /// Notices of new episodes with the app closed. `ask`: request permission if missing.
    fn notices(&self, on: bool, ask: bool);
    /// Sets the programme reminders and removes the previous ones. One line per reminder: when, in milliseconds, title, detail and what it opens.
    fn bells(&self, all: &str);
    /// The app is in front and not in a floating window.
    fn watched(&self) -> bool;
    /// Louder voices and softer bangs in the player's sound.
    fn night(&self, on: bool);
    /// Sound session the player must open with for night mode to reach it.
    fn session(&self) -> i32;
    /// Redraws the widget with what is written in its folder.
    fn widget(&self);
    /// Installs a new version already verified.
    fn install(&self, path: &str);
    /// Opens the camera to read another device's code. `help`: what the user is told.
    fn scan(&self, help: &str);
    fn share(&self, text: &str);
    /// Lets the user choose a file; a copy reaches `picked`.
    fn pick(&self);
    /// Frames per second that suit the screen; zero, the usual ones.
    fn rate(&self, fps: f32);
    /// Name of the device, to recognise it from another.
    fn name(&self) -> String;
    /// There is something to dictate with.
    fn can_listen(&self) -> bool;
    /// Listens to a search. `language`: such as "es-ES".
    fn listen(&self, language: &str);
}
pub static DEVICE: std::sync::OnceLock<Box<dyn Device>> = std::sync::OnceLock::new();
fn with(f: impl FnOnce(&dyn Device)) { if let Some(d) = DEVICE.get() { f(&**d) } }

/// It must always be called from the interface thread: Windows records it per thread.
#[cfg(windows)]
pub fn set(on: bool) {
    #[link(name = "kernel32")]
    unsafe extern "system" { fn SetThreadExecutionState(flags: u32) -> u32; }
    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM: u32 = 1;
    const DISPLAY: u32 = 2;
    // SAFETY: system function without pointers.
    unsafe { SetThreadExecutionState(if on { CONTINUOUS | SYSTEM | DISPLAY } else { CONTINUOUS }); }
}
#[cfg(target_os = "android")]
pub fn set(on: bool) { with(|d| d.keep_on(on)) }
/// On Linux and macOS a system program does it, which ends on its own if Lumbra closes.
#[cfg(not(any(windows, target_os = "android")))]
pub fn set(on: bool) {
    static HELPER: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);
    let mut held = HELPER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if on == held.is_some() { return }
    if let Some(mut c) = held.take() { let _ = c.kill(); let _ = c.wait(); return }
    let id = std::process::id().to_string();
    let args: Vec<&str> = if cfg!(target_os = "macos") { vec!["caffeinate", "-d", "-w", &id] } else { vec!["systemd-inhibit", "--what=idle", concat!("--who=", env!("BRAND_NAME")), concat!("--why=", env!("BRAND_NAME")), "tail", "-f", "/dev/null", "--pid", &id] };
    *held = std::process::Command::new(args[0]).args(&args[1..]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().ok();
}

// On a TV there is nothing to rotate and no bars to hide.
pub fn screen(to: Screen) { if touch() { with(|d| d.screen(to)) } }
pub fn float(auto: bool, now: bool, size: (i32, i32)) { if touch() { with(|d| d.float(auto, now, size)) } }
pub fn level(what: Level) -> f32 { DEVICE.get().map_or(0.5, |d| d.level(what)) }
pub fn set_level(what: Level, to: f32) { with(|d| d.set_level(what, to)) }
#[cfg(target_os = "android")]
pub fn download() { with(|d| d.download()) }
#[cfg(target_os = "android")]
pub fn notices(on: bool, ask: bool) { with(|d| d.notices(on, ask)) }
#[cfg(target_os = "android")]
pub fn install(path: &str) { with(|d| d.install(path)) }
#[cfg(target_os = "android")]
pub fn bells(all: &str) { with(|d| d.bells(all)) }
#[cfg(target_os = "android")]
pub fn watched() -> bool { DEVICE.get().is_none_or(|d| d.watched()) }
#[cfg(windows)]
pub fn watched() -> bool {
    // In tests the window is not in front.
    if cfg!(feature = "script") { return true }
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut id = 0;
    // SAFETY: it only asks which process owns the front window; `id` lives during the call.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut id) };
    id == std::process::id()
}
/// The others have no system reminders: the app always gives them.
#[cfg(not(any(windows, target_os = "android")))]
pub fn watched() -> bool { true }
pub fn night(on: bool) { with(|d| d.night(on)) }
pub fn session() -> Option<i32> { DEVICE.get().map(|d| d.session()).filter(|s| *s > 0) }
pub fn widget() { with(|d| d.widget()) }
/// What was tapped in the widget, until the app can open it.
static WANTED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// From any thread, even before the app starts.
pub fn open(line: &str) {
    if let Ok(mut w) = WANTED.lock() { *w = Some(line.into()) }
    let _ = slint::invoke_from_event_loop(|| crate::app::with(|a| a.open_wanted()));
}
pub fn wanted() -> Option<String> { WANTED.lock().ok()?.take() }
pub fn scan(help: &str) { with(|d| d.scan(help)) }
#[cfg(target_os = "android")]
pub fn pick() { with(|d| d.pick()) }
#[cfg(not(windows))]
pub fn rate(fps: f32) { with(|d| d.rate(fps)) }
/// The copy of what was chosen with `pick`. From any thread.
pub fn picked(path: &str) { let path = std::path::PathBuf::from(path); let _ = slint::invoke_from_event_loop(move || crate::app::with(|a| a.import_file(path, true))); }
/// Outside Android, the computer's.
pub fn name() -> String {
    DEVICE.get().map(|d| d.name()).or_else(|| std::env::var("COMPUTERNAME").ok()).or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| crate::BRAND.into())
}
pub fn share(text: &str) { with(|d| d.share(text)) }
pub fn can_listen() -> bool { DEVICE.get().is_some_and(|d| d.can_listen()) }
pub fn listen(language: &str) { with(|d| d.listen(language)) }
/// What the microphone understood. From any thread.
pub fn heard(text: &str) { let text = text.to_string(); let _ = slint::invoke_from_event_loop(move || crate::app::with(|a| a.heard(&text))); }
/// What the camera has read. True if it is a Lumbra code. From any thread.
pub fn scanned(text: &str) -> bool {
    if lumbra_core::transfer::from_qr(text).is_none() { return false }
    let text = text.to_string();
    let _ = slint::invoke_from_event_loop(move || crate::app::with(|a| a.scanned(&text)));
    true
}
pub fn playing(now: Option<Now>) { with(|d| d.playing(now)) }

/// The device is used with a finger. TVs use the remote control screens.
pub static TOUCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn touch() -> bool {
    // To see the phone screens on the computer during tests.
    cfg!(feature = "script") && std::env::var_os("LUMBRA_PHONE").is_some() || TOUCH.load(std::sync::atomic::Ordering::Relaxed)
}

/// Driven with a remote. They have slow graphics and little memory.
pub fn tv() -> bool { !touch() && (cfg!(target_os = "android") || cfg!(feature = "script") && std::env::var_os("LUMBRA_TV").is_some()) }

/// Tells Slint which system font to use for each script. Up to Android 11, `fonts.xml` does not name them in the way
/// Slint looks for, and Japanese and Korean are listed by language: without this they show as boxes.
#[cfg(target_os = "android")]
pub fn add_letters() {
    use slint::fontique_012::{fontique::{FallbackKey, Script}, shared_collection};
    const LETTERS: &[(&[&[u8; 4]], &[&str])] = &[
        (&[b"Arab"], &["Noto Naskh Arabic UI", "Noto Naskh Arabic"]),
        (&[b"Deva"], &["Noto Sans Devanagari UI", "Noto Sans Devanagari"]),
        (&[b"Hira", b"Kana", b"Hani", b"Bopo"], &["Noto Sans CJK JP", "Noto Serif CJK JP"]),
        (&[b"Hang"], &["Noto Sans CJK KR", "Noto Sans CJK JP"]),
        (&[b"Thai"], &["Noto Sans Thai UI", "Noto Sans Thai"]),
        (&[b"Hebr"], &["Noto Sans Hebrew", "Noto Serif Hebrew"]),
        (&[b"Beng"], &["Noto Sans Bengali UI", "Noto Sans Bengali"]),
        (&[b"Taml"], &["Noto Sans Tamil UI", "Noto Sans Tamil"]),
        (&[b"Telu"], &["Noto Sans Telugu UI", "Noto Sans Telugu"]),
        (&[b"Armn"], &["Noto Sans Armenian", "Noto Serif Armenian"]),
        (&[b"Geor"], &["Noto Sans Georgian", "Noto Serif Georgian"]),
    ];
    let mut fonts = shared_collection();
    for (scripts, names) in LETTERS {
        let found: Vec<_> = names.iter().filter_map(|n| fonts.family_id(n)).collect();
        if found.is_empty() { continue }
        for s in *scripts { fonts.set_fallbacks(FallbackKey::new(Script::from_bytes(**s), None), found.iter().copied()); }
    }
}
