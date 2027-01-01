//! Lumbra's startup on Android. Everything else is the same app as on the desktop.
#![cfg(target_os = "android")]
use slint::android::{AndroidApp, android_activity::WindowManagerFlags};
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString};
use jni::{EnvUnowned, jni_sig, jni_str};
use lumbra_desktop::device::{self, Device, Level, Now, Order, Screen};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use slint::android::android_activity::ndk::configuration::{Touchscreen, UiModeType};
use std::ffi::{c_int, c_void};

/// Gives FFmpeg access to the Java machine, which it needs to use the device's decoder.
fn give_java(app: &AndroidApp) -> Result<(), libloading::Error> {
    // SAFETY: signature of `av_jni_set_java_vm` in libavcodec/jni.h; the pointer lives as long as the process.
    unsafe {
        let lib = libloading::Library::new("libavcodec.so")?;
        let set = lib.get::<unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int>(b"av_jni_set_java_vm\0")?;
        set(app.vm_as_ptr(), std::ptr::null_mut());
        // It must stay loaded while the app is running.
        std::mem::forget(lib);
    }
    Ok(())
}

/// Tells the subtitles where the device's fonts are: without this they are not drawn.
fn give_fonts(dir: &std::path::Path) -> std::io::Result<()> {
    let file = dir.join("letras.conf");
    std::fs::create_dir_all(dir)?;
    std::fs::write(&file, format!(r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
<dir>/system/fonts</dir>
<cachedir>{}</cachedir>
<alias binding="same"><family>sans-serif</family><prefer><family>Roboto</family><family>Noto Sans</family></prefer></alias>
</fontconfig>
"#, dir.join("letras").display()))?;
    // SAFETY: called before creating any thread.
    unsafe { std::env::set_var("FONTCONFIG_FILE", &file) }
    Ok(())
}

type Java<'a, 'b> = (&'a mut jni::Env<'b>, &'a JClass<'b>, &'a JObject<'b>);

/// Calls `java/app/lumbra/Mobile.java` from this thread.
fn java<R: Default>(app: &AndroidApp, f: impl for<'a, 'b> FnOnce(Java<'a, 'b>) -> jni::errors::Result<R>) -> R {
    // SAFETY: the Java machine and the activity stay alive as long as `AndroidApp` does.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<R> {
        let raw = app.activity_as_ptr().cast();
        // SAFETY: global reference to the activity, borrowed during the call; here it is only copied.
        let activity = unsafe { env.as_cast_raw::<jni::refs::Global<JObject>>(&raw)? };
        let activity = env.new_local_ref(activity.as_ref())?;
        // A Rust thread cannot find the app's classes by name: its loader has to be asked for them.
        let loader = env.call_method(&activity, jni_str!("getClassLoader"), jni_sig!("()Ljava/lang/ClassLoader;"), &[])?.l()?;
        let name = JString::new(env, "app.lumbra.Mobile")?;
        let class = env.call_method(&loader, jni_str!("loadClass"), jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"), &[(&name).into()])?.l()?;
        let class = env.cast_local::<JClass>(class)?;
        f((env, &class, &activity))
    }).unwrap_or_else(|e| { eprintln!("java: {e}"); R::default() })
}

/// The activity and the player's sound session.
struct Phone(AndroidApp, std::sync::OnceLock<i32>);
impl Phone {
    /// The same, but on Java's main thread.
    fn later(&self, f: impl for<'a, 'b> FnOnce(Java<'a, 'b>) -> jni::errors::Result<()> + Send + 'static) {
        let app = self.0.clone();
        self.0.run_on_java_main_thread(Box::new(move || java(&app, f)));
    }
}
impl Phone {
    /// `Mobile` method that receives the activity and a text.
    fn with_text(&self, method: &str, text: &str) {
        let (method, text) = (jni::strings::JNIString::from(method), text.to_string());
        self.later(move |(env, class, activity)| { let t = JString::new(env, &text)?; env.call_static_method(class, &method, jni_sig!("(Landroid/app/Activity;Ljava/lang/String;)V"), &[activity.into(), (&t).into()]).map(drop) });
    }
}
impl Device for Phone {
    fn keep_on(&self, on: bool) {
        let (keep, none) = (WindowManagerFlags::KEEP_SCREEN_ON, WindowManagerFlags::empty());
        if on { self.0.set_window_flags(keep, none) } else { self.0.set_window_flags(none, keep) }
    }
    fn screen(&self, to: Screen) {
        self.later(move |(env, class, activity)| {
            // SCREEN_ORIENTATION_USER, SENSOR_LANDSCAPE and SENSOR_PORTRAIT.
            let (turn, video): (i32, bool) = match to {
                Screen::Leave => return env.call_method(activity, jni_str!("moveTaskToBack"), jni_sig!("(Z)Z"), &[true.into()]).map(drop),
                Screen::Video { wide } => (if wide { 6 } else { 7 }, true),
                Screen::Free => (2, false),
            };
            env.call_static_method(class, jni_str!("screen"), jni_sig!("(Landroid/app/Activity;IZ)V"), &[activity.into(), turn.into(), video.into()]).map(drop)
        });
    }
    fn float(&self, auto: bool, now: bool, (w, h): (i32, i32)) {
        self.later(move |(env, class, activity)| env.call_static_method(class, jni_str!("floating"), jni_sig!("(Landroid/app/Activity;ZZII)V"), &[activity.into(), auto.into(), now.into(), w.into(), h.into()]).map(drop));
    }
    fn level(&self, what: Level) -> f32 {
        java(&self.0, |(env, class, activity)| match what {
            Level::Volume => env.call_static_method(class, jni_str!("volume"), jni_sig!("(Landroid/content/Context;)F"), &[activity.into()])?.f(),
            Level::Brightness => env.call_static_method(class, jni_str!("brightness"), jni_sig!("(Landroid/app/Activity;)F"), &[activity.into()])?.f(),
        })
    }
    fn set_level(&self, what: Level, to: f32) {
        self.later(move |(env, class, activity)| match what {
            Level::Volume => env.call_static_method(class, jni_str!("setVolume"), jni_sig!("(Landroid/content/Context;F)V"), &[activity.into(), to.into()]).map(drop),
            Level::Brightness => env.call_static_method(class, jni_str!("setBrightness"), jni_sig!("(Landroid/app/Activity;F)V"), &[activity.into(), to.into()]).map(drop),
        });
    }
    fn download(&self) {
        self.later(|(env, class, activity)| env.call_static_method(class, jni_str!("download"), jni_sig!("(Landroid/app/Activity;)V"), &[activity.into()]).map(drop));
    }
    fn playing(&self, now: Option<Now>) {
        let call = move |(env, class, activity): Java| {
            let title = match &now { Some(n) => JString::new(env, &n.title)?, None => JString::null() };
            let n = now.unwrap_or(Now { title: String::new(), paused: true, position: 0.0, duration: 0.0, speed: 1.0, next: false });
            env.call_static_method(class, jni_str!("playing"), jni_sig!("(Landroid/app/Activity;Ljava/lang/String;ZJJFZ)V"),
                &[activity.into(), (&title).into(), n.paused.into(), ((n.position * 1000.0) as i64).into(), ((n.duration * 1000.0) as i64).into(), (n.speed as f32).into(), n.next.into()]).map(drop)
        };
        self.later(call);
    }
    fn notices(&self, on: bool, ask: bool) {
        self.later(move |(env, class, activity)| env.call_static_method(class, jni_str!("notices"), jni_sig!("(Landroid/app/Activity;ZZ)V"), &[activity.into(), on.into(), ask.into()]).map(drop));
    }
    fn night(&self, on: bool) {
        let session = self.session();
        self.later(move |(env, class, _)| env.call_static_method(class, jni_str!("night"), jni_sig!("(IZ)V"), &[session.into(), on.into()]).map(drop));
    }
    fn session(&self) -> i32 {
        *self.1.get_or_init(|| java(&self.0, |(env, class, activity)| env.call_static_method(class, jni_str!("session"), jni_sig!("(Landroid/content/Context;)I"), &[activity.into()])?.i()))
    }
    fn widget(&self) { self.later(|(env, class, activity)| env.call_static_method(class, jni_str!("widget"), jni_sig!("(Landroid/app/Activity;)V"), &[activity.into()]).map(drop)); }
    fn install(&self, path: &str) { self.with_text("install", path) }
    fn scan(&self, help: &str) { self.with_text("scan", help) }
    fn share(&self, text: &str) { self.with_text("share", text) }
    fn can_listen(&self) -> bool { java(&self.0, |(env, class, activity)| env.call_static_method(class, jni_str!("canListen"), jni_sig!("(Landroid/content/Context;)Z"), &[activity.into()])?.z()) }
    fn bells(&self, all: &str) { self.with_text("reminders", all) }
    fn watched(&self) -> bool { java(&self.0, |(env, class, activity)| env.call_static_method(class, jni_str!("watched"), jni_sig!("(Landroid/app/Activity;)Z"), &[activity.into()])?.z()) }
    fn listen(&self, language: &str) { self.with_text("listen", language) }
    fn name(&self) -> String {
        java(&self.0, |(env, class, activity)| {
            let s = env.call_static_method(class, jni_str!("deviceName"), jni_sig!("(Landroid/content/Context;)Ljava/lang/String;"), &[activity.into()])?.l()?;
            Ok(env.cast_local::<JString>(s)?.to_string())
        })
    }
    fn pick(&self) { self.later(|(env, class, activity)| env.call_static_method(class, jni_str!("pickFile"), jni_sig!("(Landroid/app/Activity;)V"), &[activity.into()]).map(drop)); }
    fn rate(&self, fps: f32) { self.later(move |(env, class, activity)| env.call_static_method(class, jni_str!("frameRate"), jni_sig!("(Landroid/app/Activity;F)V"), &[activity.into(), fps.into()]).map(drop)); }
}

// ---- What Java asks of Rust ----
type Outcome<T> = jni::errors::Result<T>;
/// The numbers are those of `MediaControls.java`.
#[unsafe(no_mangle)]
extern "system" fn Java_app_lumbra_Mobile_command<'a>(_env: EnvUnowned<'a>, _class: JClass<'a>, what: i32, value: i64) {
    device::order(match what { 1 => Order::Play, 2 => Order::Pause, 3 => Order::Next, 4 => Order::Forward, 5 => Order::Back, 6 => Order::Seek(value as f64 / 1000.0), _ => return });
}
/// There is a network without a data limit.
static WIFI: AtomicBool = AtomicBool::new(false);
#[unsafe(no_mangle)]
extern "system" fn Java_app_lumbra_Downloads_wifi<'a>(_env: EnvUnowned<'a>, _class: JClass<'a>, on: bool) { WIFI.store(on, Relaxed) }
/// In the service's process: downloads until the queue is empty.
#[unsafe(no_mangle)]
extern "system" fn Java_app_lumbra_Downloads_work<'a>(mut env: EnvUnowned<'a>, class: JClass<'a>, dir: JString<'a>) {
    env.with_env(|env| -> Outcome<()> {
        let dir = std::path::PathBuf::from(dir.to_string());
        let env = std::cell::RefCell::new(env);
        lumbra_desktop::download_queue(&dir, || WIFI.load(Relaxed), |title, detail, part| {
            let r = env.borrow_mut().with_local_frame(8, |env| -> Outcome<()> {
                let (t, d) = (JString::new(env, title)?, JString::new(env, detail)?);
                env.call_static_method(&class, jni_str!("notice"), jni_sig!("(Ljava/lang/String;Ljava/lang/String;I)V"), &[(&t).into(), (&d).into(), part.into()]).map(drop)
            });
            if let Err(e) = r { eprintln!("notice: {e}") }
        });
        Ok(())
    }).resolve::<jni::errors::LogErrorAndDefault>()
}
/// Looks for a Lumbra code in a grey image. `stride`: bytes in each row.
#[unsafe(no_mangle)]
extern "system" fn Java_app_lumbra_Scanner_read<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, grey: JByteArray<'a>, width: i32, height: i32, stride: i32) -> bool {
    env.with_env(|env| -> Outcome<bool> {
        let px = env.convert_byte_array(&grey)?;
        let (w, h, stride) = (width.max(0) as usize, height.max(0) as usize, stride.max(0) as usize);
        let mut image = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| px.get(y * stride + x).copied().unwrap_or(255));
        Ok(image.detect_grids().iter().filter_map(|g| g.decode().ok()).any(|(_, text)| device::scanned(&text)))
    }).resolve::<jni::errors::LogErrorAndDefault>()
}
#[unsafe(no_mangle)]
extern "system" fn Java_app_lumbra_VoiceInput_heard<'a>(_env: EnvUnowned<'a>, _class: JClass<'a>, text: JString<'a>) { device::heard(&text.to_string()) }
/// The copy of the chosen file.
#[unsafe(no_mangle)]
extern "system" fn Java_app_lumbra_PickFile_picked<'a>(_env: EnvUnowned<'a>, _class: JClass<'a>, path: JString<'a>) { device::picked(&path.to_string()) }
/// The title tapped in the widget. The app may not have started yet.
#[unsafe(no_mangle)]
extern "system" fn Java_app_lumbra_OpenTitle_open<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, line: JString<'a>) {
    // Without `with_env` the text cannot be read if this is the first thing to run.
    env.with_env(|_| -> Outcome<()> { device::open(&line.to_string()); Ok(()) }).resolve::<jni::errors::LogErrorAndDefault>()
}
/// Title and detail of each new episode, one after another.
#[unsafe(no_mangle)]
extern "system" fn Java_app_lumbra_Notices_newEpisodes<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, dir: JString<'a>) -> JObjectArray<'a, JString<'a>> {
    env.with_env(|env| -> Outcome<_> {
        let all = lumbra_desktop::notices::pending(std::path::Path::new(&dir.to_string()));
        let out = JObjectArray::<JString>::new(env, all.len() * 2, JString::null())?;
        for (i, s) in all.iter().flat_map(|(t, d)| [t, d]).enumerate() { let s = JString::new(env, s)?; out.set_element(env, i, s)?; }
        Ok(out)
    }).resolve::<jni::errors::LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    if let Some(dir) = app.internal_data_path() {
        if let Err(e) = give_fonts(&dir) { eprintln!("no fonts for the subtitles: {e}") }
        // SAFETY: there are no other threads reading the environment yet.
        unsafe { std::env::set_var("LUMBRA_DATA", dir) }
    }
    #[cfg(feature = "testing")]
    if let Ok(d) = std::env::var("LUMBRA_DATA") {
        // SAFETY: same as above.
        unsafe { std::env::set_var("LUMBRA_LOG", format!("{d}/mpv.log")) }
    }
    if let Err(e) = give_java(&app) { eprintln!("no device decoder: {e}") }
    let config = app.config();
    device::TOUCH.store(config.touchscreen() == Touchscreen::Finger && config.ui_mode_type() != UiModeType::Television, std::sync::atomic::Ordering::Relaxed);
    let _ = device::DEVICE.set(Box::new(Phone(app.clone(), Default::default())));
    device::screen(Screen::Free);
    if let Err(e) = slint::android::init(app) { eprintln!("no screen: {e}"); return }
    // For tests: a video left in the private folder opens at startup.
    let test = std::env::var("LUMBRA_DATA").ok().filter(|_| cfg!(feature = "testing")).map(|d| format!("{d}/test.mkv")).filter(|p| std::path::Path::new(p).is_file());
    // Or the address written in `test.txt`.
    let test = test.or_else(|| std::env::var("LUMBRA_DATA").ok().filter(|_| cfg!(feature = "testing")).and_then(|d| std::fs::read_to_string(format!("{d}/test.txt")).ok()).map(|s| s.trim().to_string()));
    if let Err(e) = lumbra_desktop::run(test) { eprintln!("{e}") }
    // Android may reopen the app in the same process, and the interface is only set up once.
    // `exit` would destroy what Android's drawing threads are still using, and the system would count it as a crash.
    unsafe extern "C" { fn _exit(code: std::ffi::c_int) -> !; }
    // SAFETY: `run` has already saved everything and closed the database.
    unsafe { _exit(0) }
}

/// libc++'s `std::__hash_memory`: the prebuilt Skia asks for it and the NDK does not have it yet.
/// It only spreads keys across Skia's internal tables, so any hash function will do (FNV-1a).
#[cfg_attr(target_pointer_width = "64", unsafe(export_name = "_ZNSt6__ndk113__hash_memoryEPKvm"))]
#[cfg_attr(target_pointer_width = "32", unsafe(export_name = "_ZNSt6__ndk113__hash_memoryEPKvj"))]
unsafe extern "C" fn hash_memory(data: *const u8, len: usize) -> usize {
    if len == 0 { return 0 }
    // SAFETY: Skia passes a readable block of `len` bytes.
    unsafe { std::slice::from_raw_parts(data, len) }.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)) as usize
}
