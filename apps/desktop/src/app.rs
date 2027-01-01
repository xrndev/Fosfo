//! State of the app and link between the screens and the core. Everything runs on the interface thread
//! except what is launched with `App::task`.
use crate::images::{self, Images};
use crate::settings::{self, Key, Settings, cycle};
use crate::shelf::{Card, Row, Shelf};
use crate::sources::SourceState;
use crate::playback::Playing;
use crate::*;
use lumbra_core::addon::{self, Catalog as AddonCatalog, Meta};
use lumbra_core::catalog::{self, Filter};
use lumbra_core::debrid::{self, Service};
use lumbra_core::lang::Lang;
use lumbra_core::store::{LibraryItem, Progress, Store, StoredAddon};
use crate::account::Ask;
use crate::browse::Browsing;
use lumbra_core::news::{self, Aired};
use lumbra_core::{Error, http, m3u, plugin, time, update, voice};
use lumbra_mpv::Player;
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel, invoke_from_event_loop};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

thread_local!(static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) });
pub fn app() -> Option<Rc<App>> { APP.with_borrow(Clone::clone) }
pub fn with(f: impl FnOnce(&Rc<App>)) { if let Some(a) = app() { f(&a) } }

/// Lifetime of stored catalogues, in seconds.
const CATALOG_AGE: i64 = 3 * 3600;
/// Type of the catalogues with the user's own files in their debrid service.
pub const FILES: &str = "other";
/// Height in points used to draw on a TV.
const TV_TALL: f32 = 700.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginRepo { pub url: String, pub manifest: plugin::Manifest, pub enabled: bool }

#[derive(Default)]
pub struct Open { pub meta: Meta, pub season: u32, pub shown: Vec<usize>, pub similar: Vec<catalog::Similar>, pub cast: Vec<lumbra_core::people::Actor>, pub saga: lumbra_core::sagas::Saga }

pub struct State {
    pub profile: i64,
    pub settings: Settings,
    pub addons: Vec<StoredAddon>,
    pub plugins: Vec<PluginRepo>,
    pub home: Shelf, pub search: Shelf, pub library: Shelf, pub browse: Shelf, pub calendar: Shelf, pub browsing: Browsing, pub sagas: Vec<lumbra_core::sagas::Saga>,
    pub home_slots: Vec<Option<Row>>, home_order: Vec<String>, /** Rows of the home as of the last load: working them out reads the database. */ home_feeds: Vec<Known>,
    stack: Vec<Page>,
    keys: Vec<Key>,
    pub search_epoch: u64, pub home_epoch: u64, pub detail_epoch: u64,
    pub open: Option<Open>,
    /// Titles to go back to from their similar ones, with their image and what was being browsed.
    pub trail: Vec<(Open, Image, Browsing)>,
    /// What opens next is the following episode.
    /// Installer already downloaded, for when the app closes.
    pub update_file: Option<PathBuf>,
    pub ahead: Option<crate::sources::Ahead>,
    pub batch: Option<crate::sources::Batch>,
    /// Episodes prepared on their own once whatever is running has finished.
    pub waiting_batches: std::collections::VecDeque<crate::sources::Batch>,
    /// Search the rows belong to and the rank of each one.
    pub search_ranks: (u64, HashMap<u64, u8>),
    pub choose: crate::discover::Choosing,
    /// Home rows shown by the panel for reordering them.
    pub row_ids: Vec<String>,
    pub keep_speed: bool,
    /// Video and second to resume at, when changing source or coming from another device.
    pub resume_at: Option<(String, f64)>,
    pub sources: SourceState,
    pub playing: Option<Playing>,
    /// Spanish that each file opened so far really contains.
    pub learned: HashMap<String, Vec<Lang>>,
    /// What the user has said by hand; it overrides everything else.
    pub marked: HashMap<String, Lang>,
    /// The active profile is a kids one.
    pub kids: bool,
    /// No profile chosen yet: only the profiles screen is shown.
    pub locked: bool,
    pub ask: Option<Ask>,
    /// Setting waiting for a second press.
    pub confirm: Option<Key>,
    /// Setting whose options are being shown.
    pub choosing: Option<Key>,
    /// Poster with its menu open: screen, row and column.
    held: Option<(Page, Card)>,
    /// Code shown while waiting for the other device; dropping the channel stops offering it.
    pub giving: Option<(String, tokio::sync::oneshot::Sender<()>)>,
    /// What has arrived from another device, until the user chooses what to copy.
    pub arrived: Option<serde_json::Value>,
    pub trakt_code: Option<String>, pub trakt_busy: bool,
    pub update: Option<update::Release>,
    pub voice_progress: Option<u8>,
}

/// Covers that rotate on the home screen.
#[derive(Default)]
struct Leads { cards: Vec<Card>, at: usize }
/// How many there are and how long each is shown.
const LEADS: usize = 7;
/// Pictures of episodes kept in memory.
const STILLS: usize = 150;
const LEAD_TIME: Duration = Duration::from_secs(9);

/// Where a home row comes from.
pub enum Place { Addon(String, String, String), Pick(Filter), News, Going, Soon, ForYou, /** Similar to something they have watched. */ Because(LibraryItem), Sagas, /** Channels: the favourites or the latest. */ Channels { kept: bool } }
pub struct Feed { pub id: String, pub title: String, pub key: String, pub from: Place }
/// What is needed of a `Feed` to place its row. `own`: from our own catalogue.
#[derive(Clone)]
pub struct Known { id: String, title: String, own: bool }
/// What was stored of a row, and its age in seconds.
pub type Kept<T> = Option<(T, i64)>;
pub enum Body { Metas(Vec<Meta>), Aired(Vec<Aired>), Similar(Vec<catalog::Similar>), Sagas(Vec<lumbra_core::sagas::Saga>) }
/// Adds the ratings known from the details already opened: one query for each title.
fn rate(store: &Store, all: &mut [Meta]) { for m in all { if m.imdb_rating.as_ref().is_none_or(|r| r.is_empty()) { m.imdb_rating = Some(store.rating(&m.id)) } } }
/// Reads and parses it. Slow on a TV: never on the interface thread.
fn kept(store: &Store, f: &Feed) -> Kept<Body> {
    if f.key.is_empty() { return None }
    let (b, age) = store.cached(&f.key).ok().flatten()?;
    let body = match f.from {
        Place::News => serde_json::from_str(&b).map(Body::Aired),
        Place::ForYou => serde_json::from_str(&b).map(Body::Similar),
        Place::Sagas => serde_json::from_str(&b).map(Body::Sagas),
        _ => serde_json::from_str(&b).map(|mut v: Vec<Meta>| { rate(store, &mut v); Body::Metas(v) }),
    };
    Some((body.ok()?, age))
}

pub struct App {
    /// Data folder and last thing written for the widget.
    /// A subtitle sync or translation is under way, and the adjustment in place.
    pub syncing: Cell<bool>, pub fine_on: RefCell<Option<crate::captions::Fine>>,
    pub clock: crate::limit::Clock, #[cfg(windows)] pub rate: crate::rate::Held,
    pub together: crate::room::Together, pub remote: crate::remote::Remote, pub bells: crate::bells::Bells, pub fixing: crate::fix::Fixing, pub dir: std::path::PathBuf, pub widget: RefCell<String>,
    pub ui: AppWindow, pub player: Player, pub store: crate::people::Held, pub people: crate::people::People,
    /// Changes with each person: what the previous one asked for is no longer valid.
    pub turn: Cell<u32>,
    pub http: reqwest::Client, pub sandbox: reqwest::Client, pub addon: addon::Client,
    images: Arc<Images>, runtime: tokio::runtime::Handle,
    pub st: RefCell<State>,
    toast: Timer, news_clock: Timer, hide: Timer, typing: Timer, hero: Timer, pub rush: Timer, pub fitting: Timer, pub stuck: Timer,
    pub eye: crate::fit::Eye,
    /// Touch screens: first visible row, how many rows and how many posters per row.
    views: RefCell<std::collections::HashMap<i32, (i32, i32, i32)>>,
    pub fullscreen: Cell<bool>,
    /// Interface zoom and the scale the screen asks for.
    zoom: Cell<(f32, f32)>,
    pub before_float: Cell<Option<slint::LogicalSize>>,
    pub channels: crate::channels::Channels, /** Pictures of episodes already seen, by address. Empty if there is none. */ stills: RefCell<HashMap<String, Image>>, leads: RefCell<Leads>, turning: Timer,
    pub offline: crate::offline::Queue, pub tv: crate::tv::Tv,
    pub cloud: crate::cloud::Cloud, pub thumbs: crate::thumbs::Thumbs,
    /// Video drawing is set up on the first playback: it takes a lot of memory.
    pub video_ready: Cell<bool>,
    /// Height of the subtitles of what is playing, when there are no controls over it.
    pub sub_place: Cell<u32>,
    pub waiting: RefCell<Option<String>>,
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("LUMBRA_DATA") { return d.into() }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    base.unwrap_or_else(|| ".".into()).join(crate::BRAND)
}

/// The data folders used to have Spanish names: they are renamed once, without losing the voice engine or the lists.
fn english_names(dir: &std::path::Path) {
    for (old, new) in [("voz", "voice"), ("voice/motor", "voice/engine"), ("voice/modelo.bin", "voice/model.bin"), ("listas", "lists"), ("traducidos", "translated"), ("actualizacion", "update"), ("antes-de-restaurar.db", "before-restore.db")] {
        let (old, new) = (dir.join(old), dir.join(new));
        if old.exists() && !new.exists() && let Err(e) = std::fs::rename(&old, &new) { note!("rename {}: {e}", old.display()) }
    }
}

pub fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }

impl App {
    pub fn start(ui: AppWindow, runtime: tokio::runtime::Handle) -> Result<Rc<Self>, Box<dyn std::error::Error>> {
        let dir = data_dir();
        std::fs::create_dir_all(&dir)?;
        english_names(&dir);
        let store = Arc::new(Store::open(&dir.join("lumbra.db"))?);
        let http = http::client()?;
        // Only test builds set it: the log contains the addresses of the videos.
        let log = std::env::var("LUMBRA_LOG").unwrap_or_default();
        // Android does not give mpv the system certificates: without them it rejects any https.
        #[cfg(target_os = "android")]
        let certs = { let p = dir.join("certificates.pem"); http::write_certs(&p)?; p.to_string_lossy().into_owned() };
        // On devices with 2 GB, the system closes other apps to make room.
        let small = cfg!(target_os = "android") && std::fs::read_to_string("/proc/meminfo").ok().and_then(|m| m.lines().next()?.split_whitespace().nth(1)?.parse::<u64>().ok()).is_some_and(|kb| kb < 2_300_000);
        let player = Player::new(
            &[#[cfg(target_os = "android")] ("tls-ca-file", &certs), #[cfg(target_os = "android")] ("tls-verify", "yes"), ("log-file", &log), ("hwdec", if cfg!(target_os = "android") { "mediacodec,mediacodec-copy" } else if cfg!(windows) { "auto" } else { "auto-safe" }), ("cache", "yes"), ("demuxer-max-bytes", if small { "64MiB" } else { "96MiB" }), ("demuxer-max-back-bytes", if small { "16MiB" } else { "32MiB" }), ("network-timeout", "20"), ("sub-auto", "no"), ("sub-font-size", "46")],
            |event| { let _ = invoke_from_event_loop(move || if let Some(a) = app() { a.on_player(event) }); },
        )?;
        let profiles = store.profiles()?;
        let profile = store.setting::<i64>(1, "active-profile")?.filter(|p| profiles.iter().any(|x| x.id == *p)).unwrap_or(1);
        let app = Rc::new(Self {
            player, runtime, http: http.clone(), sandbox: http::sandboxed_client()?, addon: addon::Client::with_lists(http.clone(), dir.join("lists")),
            images: Arc::new(Images::new(http, dir.join("images"))),
            st: RefCell::new(State {
                profile, settings: Settings::default(), addons: store.addons()?, plugins: store.setting(1, "plugins")?.unwrap_or_default(),
                home: Shelf::default(), search: Shelf::default(), library: Shelf::default(), browse: Shelf::default(), calendar: Shelf::default(), waiting_batches: Default::default(), sagas: vec![], search_ranks: Default::default(), choose: Default::default(), row_ids: vec![], browsing: Browsing::default(), home_slots: vec![], home_order: vec![], home_feeds: vec![], stack: vec![], keys: vec![],
                search_epoch: 0, home_epoch: 0, detail_epoch: 0, open: None, trail: vec![], keep_speed: false, resume_at: None, ahead: None, batch: None, update_file: None, sources: SourceState::default(), playing: None,
                learned: store.setting(1, "learned-spanish")?.unwrap_or_default(), marked: store.setting(1, "marked-spanish")?.unwrap_or_default(),
                kids: false, locked: false, ask: None, confirm: None, choosing: None, held: None, giving: None, arrived: None, trakt_code: None, trakt_busy: false, update: None, voice_progress: None,
            }),
            channels: Default::default(), stills: Default::default(), leads: Default::default(), turning: Timer::default(), syncing: Default::default(), fine_on: Default::default(), clock: Default::default(), #[cfg(windows)] rate: Default::default(),
            together: Default::default(), remote: Default::default(), bells: Default::default(), fixing: Default::default(), dir: dir.clone(), widget: RefCell::default(), store: crate::people::Held::new(store), people: Default::default(), turn: Default::default(), ui, toast: Timer::default(), news_clock: Timer::default(), hide: Timer::default(), typing: Timer::default(), hero: Timer::default(), rush: Timer::default(), fitting: Timer::default(), stuck: Timer::default(), eye: Default::default(), views: Default::default(), fullscreen: Cell::new(false), zoom: Cell::new((1.0, 0.0)), before_float: Cell::default(), offline: Default::default(), cloud: Default::default(), thumbs: Default::default(), tv: Default::default(), video_ready: Cell::new(false), sub_place: Cell::new(100), waiting: RefCell::default(),
        });
        APP.set(Some(app.clone()));
        {
            let st = app.st.borrow();
            let c = app.ui.global::<Catalog>();
            c.set_home(st.home.model());
            c.set_search(st.search.model());
            c.set_library(st.library.model());
            c.set_calendar(st.calendar.model());
            app.ui.global::<Browse>().set_grid(st.browse.model());
        }
        // So that night mode can be applied to the sound.
        if let Some(s) = crate::device::session() { for (k, v) in [("ao", "audiotrack,opensles"), ("audiotrack-session-id", &s.to_string())] { if let Err(e) = app.player.set(k, v) { note!("{k}: {e}") } } }
        app.wire();
        // Profiles that do not fit in the plan wait, without being deleted.
        let last = app.st.borrow().profile;
        if app.is_shut_out(last) { app.st.borrow_mut().profile = 1 }
        let choose = app.must_choose();
        app.st.borrow_mut().locked = choose;
        app.load_profile();
        // With several profiles it asks who is watching.
        if app.st.borrow().locked { app.go(Page::Profiles) }
        app.first_guide();
        app.first_run();
        if !app.st.borrow().locked { app.sync_trakt(true) }
        app.check_update(false);
        // A TV may keep the app open for weeks.
        app.news_clock.start(TimerMode::Repeated, Duration::from_secs(6 * 3600), || with(|a| a.check_update(false)));
        app.resume_downloads();
        app.start_cloud();
        app.start_remote();
        app.plan_bells();
        app.clean_downloads();
        // Once everything else is already running.
        Timer::single_shot(Duration::from_secs(12), || with(|a| a.keep_ready()));
        #[cfg(target_os = "android")]
        crate::device::notices(crate::notices::enabled(app.store.main()), false);
        let (s, d) = (app.store.clone(), dir.join("images"));
        app.runtime.spawn_blocking(move || { let _ = s.prune_cache(30, if small { 16 << 20 } else { 64 << 20 }); Images::prune(&d) });
        Ok(app)
    }
    pub fn finish() { APP.set(None) }

    /// Runs `work` in the background and `then` back on the interface thread, if the same person is still there.
    pub fn task<T: Send + 'static>(&self, work: impl Future<Output = T> + Send + 'static, then: impl FnOnce(&Rc<App>, T) + Send + 'static) {
        let turn = self.turn.get();
        self.anyway(work, move |a, out| if a.turn.get() == turn { then(a, out) });
    }
    /// Like `task`, for what belongs to the device and not to whoever uses it.
    pub fn anyway<T: Send + 'static>(&self, work: impl Future<Output = T> + Send + 'static, then: impl FnOnce(&Rc<App>, T) + Send + 'static) {
        self.runtime.spawn(async move {
            let out = work.await;
            let _ = invoke_from_event_loop(move || if let Some(a) = app() { then(&a, out) });
        });
    }

    pub fn runtime(&self) -> &tokio::runtime::Handle { &self.runtime }
    pub fn say(&self, text: SharedString) {
        self.ui.global::<Ui>().set_toast(text);
        let weak = self.ui.as_weak();
        self.toast.start(TimerMode::SingleShot, Duration::from_millis(3800), move || if let Some(ui) = weak.upgrade() { ui.global::<Ui>().set_toast("".into()) });
    }

    fn wire(self: &Rc<Self>) {
        macro_rules! on { ($global:ident . $method:ident ( $($arg:ident),* ) |$a:ident $(, $same:ident)*| $body:expr) => {
            self.ui.global::<$global>().$method(move |$($arg),*| if let Some($a) = app() { $body; })
        } }
        on!(Ui.on_go(p) |a, p| a.go(p));
        on!(Ui.on_back() |a| a.back());
        on!(Ui.on_fullscreen() |a| { a.fullscreen.set(!a.fullscreen.get()); a.ui.window().set_fullscreen(a.fullscreen.get()); a.match_rate() });
        on!(Ui.on_user_active() |a| a.show_controls());
        on!(Ui.on_float() |a| a.float());
        on!(Downloads.on_pick(i) |a, i| a.pick_download(i));
        on!(Downloads.on_remove(i) |a, i| a.remove_download(i));
        on!(Cast.on_find() |a| a.find_tvs());
        on!(Cast.on_pick(i) |a, i| a.send_to_tv(i));
        on!(Cast.on_leave() |a| a.leave_tv(true));
        on!(Catalog.on_scroll(p, r, f) |a, p, r, f| if let Some(s) = Self::shelf(&mut a.st.borrow_mut(), p) { s.scroll(r.max(0) as usize, f.max(0) as usize) });
        on!(Catalog.on_seen(p, r, f, v) |a, p, r, f, v| a.load_posters(p, r, f, v));
        on!(Catalog.on_view(p, top, rows, across) |a, p, top, rows, across| { a.views.borrow_mut().insert(p as i32, (top, rows, across)); a.refresh_posters(p) });
        on!(Catalog.on_pan(p, r, f) |a, p, r, f| { if let Some(s) = Self::shelf(&mut a.st.borrow_mut(), p) { s.scroll(r.max(0) as usize, f.max(0) as usize) } a.refresh_posters(p) });
        on!(Ui.on_enter(p) |a, p| a.enter_section(p));
        on!(Ui.on_shrink() |a| a.float_window(true));
        self.ui.global::<Ui>().on_level(|k| crate::device::level(if k == 1 { crate::device::Level::Brightness } else { crate::device::Level::Volume }));
        self.ui.global::<Ui>().on_set_level(|k, v| crate::device::set_level(if k == 1 { crate::device::Level::Brightness } else { crate::device::Level::Volume }, v));
        on!(Catalog.on_hold(p, r, c) |a, p, r, c| a.hold_card(p, r, c));
        on!(CardMenu.on_pick(id) |a, id| a.pick_card(&id));
        on!(Ui.on_turn(wide) |_a, wide| crate::device::screen(crate::device::Screen::Video { wide }));
        on!(Catalog.on_open(p, r, c) |a, p, r, c| a.open_card(p, r, c));
        on!(Catalog.on_find(q) |a, q| a.find(q));
        on!(Catalog.on_remove(r, c) |a, r, c| a.remove_card(r, c));
        on!(Catalog.on_browse(r) |a, r| a.browse_row(r));
        on!(Catalog.on_turn(by) |a, by| a.turn_lead(by));
        on!(Catalog.on_open_hero() |a| a.open_hero());
        on!(Live.on_view(f, n) |a, f, n| a.see_live(f, n));
        on!(Live.on_play(i) |a, i| a.play_live(i));
        on!(Live.on_grid_look() |a| a.look_grid());
        on!(Live.on_grid_jump(n) |a, n| a.jump_grid(n));
        on!(Live.on_grid_press(i, at) |a, i, at| a.press_grid(i, at));
        self.ui.global::<Live>().on_grid_move(|by| app().is_some_and(|a| a.move_grid(by)));
        on!(Fix.on_find(q) |a, q| a.find_fix(&q));
        on!(Fix.on_choose(i) |a, i| a.choose_fix(i));
        on!(Live.on_zap(n) |a, n| a.zap(n));
        on!(Live.on_keep(i) |a, i| a.keep_live(i));
        on!(Live.on_act(id) |a, id| a.act_live(&id));
        on!(Live.on_find(q) |a, q| a.find_live(&q));
        on!(Live.on_add(u) |a, u| a.add_list(u.trim()));
        on!(Live.on_set_guide(u) |a, u| a.set_guide(&u));
        on!(Browse.on_pick(c) |a, c| a.open_chip(c));
        on!(Browse.on_choose(i) |a, i| a.choose_option(i));
        on!(Services.on_toggle(id) |a, id| a.toggle_row(id as usize));
        on!(Services.on_shift(id, by) |a, id, by| a.move_row(id as usize, by));
        on!(Services.on_done() |a| a.ui.global::<Services>().set_open(false));
        on!(Choose.on_show() |a| a.show_choose());
        on!(Choose.on_with(i) |a, i| a.choose_with(i));
        on!(Choose.on_vote(yes) |a, yes| a.vote(yes));
        on!(Choose.on_turn() |a| a.choose_turn());
        on!(Choose.on_again() |a| a.deal());
        on!(Summary.on_show(by) |a, by| a.show_year(by));
        on!(Summary.on_share() |a| a.share_year());
        on!(Ui.on_listen() |a| crate::device::listen(&a.voice_language().replace('_', "-")));
        on!(Account.on_sign_up() |a| a.sign_up());
        on!(Account.on_leave() |a| a.leave_gate());
        on!(Account.on_manage() |a| a.enter_section(Page::Settings));
        on!(Account.on_sign_out() |a| a.sign_out());
        on!(Account.on_show() |a| a.show_account());
        on!(Account.on_submit(s, x, y) |a, s, x, y| a.submit_account(s, &x, &y));
        on!(Pair.on_take(c) |a, c| a.take_copy(c.into()));
        on!(Pair.on_apply(all) |a, all| a.apply_copy(all));
        on!(Pair.on_close() |a| a.close_pair());
        on!(Pair.on_scan() |a| crate::device::scan(&a.ui.global::<Str>().get_scan_help()));
        on!(Report.on_share() |a| crate::device::share(&a.ui.global::<Report>().get_text()));
        on!(Welcome.on_choose_language(i) |a, i| a.guide_language(i as usize));
        on!(Welcome.on_next() |a| a.next_guide());
        on!(Welcome.on_done() |a| a.end_guide());
        on!(Pin.on_done(t) |a, t| a.answer_pin(&t));
        on!(Details.on_play() |a| { let auto = a.st.borrow().settings.auto_source; a.play_default(auto) });
        on!(Details.on_action(id) |a, id| a.detail_action(&id));
        on!(Details.on_person(i) |a, i| a.open_person(i as usize));
        on!(Details.on_still(i) |a, i| a.load_still(i));
        on!(Details.on_mark(i) |a, i| a.mark(Some(i)));
        on!(Details.on_sources() |a| { let i = a.default_index(); a.open_sources(i, false) });
        on!(Details.on_episode(i) |a, i| a.play_episode(i));
        on!(Details.on_select_season(s) |a, s| { if let Some(o) = &mut a.st.borrow_mut().open { o.season = s as u32 } a.show_episodes() });
        on!(Details.on_save() |a| a.open_lists(false));
        on!(Lists.on_administer() |a| a.open_lists(true));
        on!(Lists.on_toggle(id) |a, id| a.toggle_list(id));
        on!(Lists.on_create(n) |a, n| a.create_list(&n));
        on!(Lists.on_rename(id, n) |a, id, n| a.rename_list(id, &n));
        on!(Lists.on_remove(id) |a, id| a.remove_list(id));
        on!(Sources.on_play(i) |a, i| { a.hold_sources(); a.play_source(i as usize, false) });
        on!(Sources.on_download(i) |a, i| { a.hold_sources(); a.play_source(i as usize, true) });
        on!(Sources.on_hold() |a| a.hold_sources());
        on!(Sources.on_cycle_language() |a| a.cycle_language());
        on!(Sources.on_cycle_resolution() |a| a.cycle_resolution());
        on!(Sources.on_toggle_cached() |a| a.toggle_cached());
        on!(Sources.on_cycle_origin() |a| a.cycle_origin());
        on!(Playback.on_toggle() |a| if a.casting() { a.tv_toggle() } else { let _ = a.player.command(&["cycle", "pause"]); });
        on!(Room.on_create() |a| a.enter_room(None));
        on!(Room.on_join(code) |a, code| a.enter_room(Some(&code)));
        on!(Room.on_leave() |a| a.leave_room());
        on!(Room.on_share() |a| crate::device::share(&a.ui.global::<Room>().get_code()));
        on!(Market.on_show() |a| a.open_market());
        on!(Market.on_pick(i) |a, i| a.take_market(i.max(0) as usize));
        on!(Import.on_login(e, p) |a, e, p| a.import_stremio(&e, &p));
        on!(Import.on_file() |a| a.pick_import());
        on!(RemotePad.on_press(id) |a, id| a.remote_press(&id));
        on!(RemotePad.on_text(t) |a, t| a.remote_text(&t));
        on!(RemotePad.on_seek(p) |a, p| a.remote_seek(p));
        on!(RemotePad.on_connect(i) |a, i| a.connect_device(i.max(0) as usize, None));
        on!(RemotePad.on_forget(i) |a, i| a.forget_device(i.max(0) as usize));
        on!(RemotePad.on_show() |a| a.open_remote());
        on!(RemotePad.on_add() |a| { a.ui.global::<RemotePad>().set_open(false); a.hang_up(); a.open_take(); a.ui.global::<Pair>().set_linking(true) });
        on!(RemotePad.on_bring() |a| a.bring());
        on!(RemotePad.on_close() |a| { a.ui.global::<RemotePad>().set_open(false); a.hang_up() });
        on!(Playback.on_seek_by(s) |a, s| if a.casting() { a.tv_seek(Some(s.into()), 0.0) } else { a.sought_by(s.into()); let _ = a.player.seek_by(s.into()); a.room_moved(None) });
        on!(Playback.on_seek_to(s) |a, s| if a.casting() { a.tv_seek(None, s.into()) } else { a.sought(s.into()); let _ = a.player.seek_to(s.into()); a.room_moved(Some(s.into())) });
        on!(Playback.on_set_volume(v) |a, v| a.set_volume(v));
        on!(Playback.on_pick_audio(id) |a, id| a.pick_audio(&id));
        on!(Playback.on_pick_subtitle(id) |a, id| a.choose_by_hand(&id));
        on!(Playback.on_next() |a| a.play_next());
        on!(Playback.on_stay() |a| a.stay());
        on!(Playback.on_skip_now() |a| a.skip_segment());
        on!(Playback.on_preview(s) |a, s| a.preview(s));
        on!(Playback.on_find_sources() |a| a.other_sources());
        on!(Playback.on_pick_source(id) |a, id| a.switch_source(&id));
        on!(Playback.on_tweak(id) |a, id| a.tweak(&id));
        on!(Config.on_add_addon(url) |a, url| a.add_addon(&url));
        on!(Config.on_toggle_addon(i) |a, i| a.toggle_addon(i as usize));
        on!(Config.on_remove_addon(i) |a, i| a.remove_addon(i as usize));
        on!(Config.on_change(i, by) |a, i, by| a.change_setting(i as usize, by));
        on!(Config.on_options(i) |a, i| a.show_options(i as usize));
        on!(Config.on_set_text(i, t) |a, i, t| a.set_text(i as usize, t.trim()));
        on!(Config.on_pick_profile(i) |a, i| a.pick_profile(i as usize));
        on!(Avatars.on_pick(n) |a, n| a.set_avatar(n));
        on!(Config.on_add_profile(n) |a, n| a.add_profile(n.trim()));
        on!(Config.on_edit_profile(i, what) |a, i, what| a.edit_profile(i as usize, what));
    }

    // ---- Navigation ----
    pub fn page(&self) -> Page { self.ui.global::<Ui>().get_page() }
    pub fn show(&self, page: Page) {
        let now = self.page();
        if now != page { self.st.borrow_mut().stack.push(now); self.ui.global::<Ui>().set_page(page) }
    }
    /// Removes the last screen from the stack if it is that one.
    pub fn drop_page(&self, page: Page) { let s = &mut self.st.borrow_mut().stack; if s.last() == Some(&page) { s.pop(); } }
    pub fn go(self: &Rc<Self>, page: Page) {
        self.ui.global::<Ui>().set_typing(false);
        let page = { let st = self.st.borrow(); if st.locked { Page::Profiles } else if st.kids && matches!(page, Page::Addons | Page::Settings | Page::Tv) { Page::Home } else { page } };
        self.st.borrow_mut().confirm = None;
        self.to_top(page);
        // The menu sections start a new navigation.
        self.st.borrow_mut().stack.clear();
        self.st.borrow_mut().trail.clear();
        match page {
            Page::Home => self.load_home(),
            Page::Library => self.load_library(),
            Page::Addons => self.show_addons(),
            Page::Tv => self.load_live(None),
            Page::Downloads => self.show_downloads(),
            Page::Settings => { self.show_settings(); self.fetch_plan() }
            Page::Profiles => self.show_profiles(),
            Page::Browse => self.start_browse(Browsing::default()),
            Page::Calendar => self.load_calendar(),
            _ => {}
        }
        self.ui.global::<Ui>().set_page(page);
    }
    pub fn touch(&self) -> bool { self.ui.global::<Ui>().get_touch() }
    /// Opens a section from "More": Back returns there.
    pub fn enter_section(self: &Rc<Self>, page: Page) {
        self.go(page);
        // On the computer it is reached from the library.
        if self.page() == page { self.st.borrow_mut().stack.push(if self.touch() { Page::More } else { Page::Library }) }
    }
    /// Tapping the section you are already in goes back to the top.
    fn to_top(&self, page: Page) {
        if self.page() != page { return }
        let c = self.ui.global::<Catalog>();
        match page {
            Page::Home => c.set_home_pos(0.0),
            Page::Search => c.set_search_pos(0.0),
            Page::Library => c.set_library_pos(0.0),
            Page::Tv => { let g = self.ui.global::<Live>(); g.set_pick(0); g.set_pos(0.0); g.set_reset(!g.get_reset()) }
            _ => {}
        }
    }
    pub fn back(self: &Rc<Self>) {
        let from = self.page();
        if from == Page::Player { self.close_player(); }
        let Some(to) = self.st.borrow_mut().stack.pop() else {
            if from == Page::Home { if self.touch() { crate::device::screen(crate::device::Screen::Leave) } else { self.ui.global::<Ui>().set_nav(true) } } else { self.go(Page::Home) }
            return;
        };
        match to {
            Page::Details => { if from == Page::Browse { self.restore_detail() } self.show_detail() }
            Page::Downloads => self.show_downloads(),
            Page::Home => self.load_home(),
            Page::Library => self.load_library(),
            Page::Calendar => self.refresh_posters(Page::Calendar),
            Page::Tv => self.load_live(None),
            _ => {}
        }
        self.ui.global::<Ui>().set_page(to);
    }
    pub fn show_controls(&self) {
        let ui = self.ui.global::<Ui>();
        if !ui.get_controls() { ui.set_controls(true) }
        // Subtitles move up while the controls are shown, so that they are not covered.
        let _ = self.player.set("sub-pos", &self.sub_place.get().min(82).to_string());
        self.hide.start(TimerMode::SingleShot, Duration::from_secs(3), || {
            let Some(a) = app() else { return };
            a.ui.global::<Ui>().set_controls(false);
            if !a.ui.global::<Playback>().get_paused() { let _ = a.player.set("sub-pos", &a.sub_place.get().to_string()); }
        });
    }

    // ---- Catalogues ----
    /// The default add-ons, if they have not been installed yet.
    pub fn put_defaults(self: &Rc<Self>) { self.first_run() }
    fn first_run(self: &Rc<Self>) {
        let http = self.addon.clone();
        let known: Vec<String> = self.st.borrow().addons.iter().map(|a| a.url.clone()).collect();
        // The default ones are installed only once: if the user removes them, they do not come back.
        let done: bool = self.store.setting(1, "defaults-installed").ok().flatten().unwrap_or(false);
        let urls: Vec<String> = if done { known } else { addon::DEFAULT_ADDONS.iter().map(|s| s.to_string()).chain(known).collect() };
        self.task(async move {
            futures_util::future::join_all(urls.into_iter().map(|u| { let h = http.clone(); async move { let m = h.manifest(&u).await; (u, m) } })).await
        }, move |a, found| {
            let failed = found.iter().any(|(_, m)| m.is_err());
            for (url, m) in found.iter().filter_map(|(u, m)| Some((u, m.as_ref().ok()?))) { let _ = a.store.save_addon(url, m); }
            if !done && !failed { let _ = a.store.set_setting(1, "defaults-installed", &true); }
            a.reload_addons();
            if a.page() == Page::Home { a.load_home() }
        });
        self.load_home();
    }
    pub fn reload_addons(&self) { if let Ok(v) = self.store.addons() { self.st.borrow_mut().addons = v } }

    fn catalog_title(&self, c: &AddonCatalog, addon: &str) -> String {
        let s = self.ui.global::<Str>();
        let kind = match c.kind.as_str() { "movie" => s.get_movies(), "series" => s.get_series(), "tv" | "channel" => "TV".into(), k => k.into() };
        if c.id == "m3u" { return addon.into() }
        if c.id == m3u::FILMS { return format!("{} · {addon}", s.get_films()) }
        // Those that give their own files do not use a title type.
        if c.kind == FILES { return format!("{} · {addon}", s.get_your_files()) }
        let name = match c.name.as_deref().unwrap_or(addon) { "Popular" => s.get_popular().to_string(), "Featured" => s.get_featured().to_string(), n => n.to_string() };
        format!("{name} · {kind}")
    }

    /// Home rows the user wants to see, in their order.
    pub fn feeds(&self, st: &State) -> Vec<Feed> { crate::discover::arrange(self.all_feeds(st), |f| &f.id, &st.settings.home_order, &st.settings.home_hidden).0 }
    pub fn all_feeds(&self, st: &State) -> Vec<Feed> {
        let t = self.ui.global::<Str>();
        let language = settings::region(&st.settings.language).1;
        let own = |id: &str, title: SharedString, key: String, from| Feed { id: id.into(), title: title.into(), key, from };
        let mut out = vec![
            own("going", t.get_continue_watching(), String::new(), Place::Going), own("news", t.get_new_episodes(), format!("news:{}", st.profile), Place::News),
            own("soon", t.get_soon(), String::new(), Place::Soon), own("foryou", t.get_foryou(), format!("gusta:{}:{language}", st.profile), Place::ForYou),
        ];
        // Two rows with a fixed place, so that they can be moved; what changes is the title they start from.
        for (i, s) in self.store.seen_lately(st.profile, 2).unwrap_or_default().into_iter().enumerate() { out.push(own(&format!("because{}", i + 1), t.invoke_because(s.name.as_str().into()), String::new(), Place::Because(s))) }
        // A whole list on the home screen gets in the way: as soon as there are favourites or recent ones, those are shown.
        let (kept, last) = (!self.home_channels(st, true).is_empty(), !self.home_channels(st, false).is_empty());
        if kept { out.insert(1, own("channels", t.get_favourite_channels(), String::new(), Place::Channels { kept: true })) }
        if last { out.insert(1 + usize::from(kept), own("channels-last", t.get_last_channels(), String::new(), Place::Channels { kept: false })) }
        let whole = !kept && !last;
        // The add-ons and lists the user adds go before what the app brings. Not Cinemeta: its catalogues are the ones below.
        let addons = |yours: bool| st.addons.iter().filter(move |a| a.enabled && !st.kids && !a.url.contains("cinemeta.strem.io") && addon::DEFAULT_ADDONS.contains(&a.url.as_str()) != yours).flat_map(|a| a.manifest.catalogs.iter().filter(|c| c.is_browsable() && (whole || !m3u::is_list(&a.url) || c.kind == FILES)).map(|c|
            Feed { id: crate::discover::addon_row(&a.url, &c.kind, &c.id), title: self.catalog_title(c, &a.manifest.name), key: format!("catalog:{}:{}:{}:{}", env!("CARGO_PKG_VERSION"), a.url, c.kind, c.id) + &if c.kind == FILES { format!("{language}:series3") } else { String::new() }, from: Place::Addon(a.url.clone(), c.kind.clone(), c.id.clone()) })).collect::<Vec<_>>();
        out.extend(addons(true));
        out.extend(self.picks(st, language));
        out.extend(addons(false));
        out
    }
    /// Rows of our own catalogue. The genres are the ones the profile watches most; the rest and the year change every day.
    fn picks(&self, st: &State, language: &str) -> Vec<Feed> {
        let t = self.ui.global::<Str>();
        let day = (time::now() / 86_400) as usize;
        let now = time::date(time::now()).0 as u32;
        let (kids, any) = (st.kids, Filter { kids: st.kids, ..Default::default() });
        let pick = |id: &str, title: SharedString, f: Filter| Feed { id: format!("pick:{id}"), title: title.into(), key: format!("pick:{language}:{f:?}"), from: Place::Pick(f) };
        let genre = |id: &str, g: &str| pick(id, catalog::genre(g, language).into(), Filter { genre: Some(g.into()), ..any.clone() });
        let mut out = vec![pick("new", t.get_releases(), Filter { years: Some((now - 1, now)), ..any.clone() }), pick("movies", t.get_popular_movies(), Filter { series: Some(false), ..any.clone() }), pick("series", t.get_popular_series(), Filter { series: Some(true), ..any.clone() })];
        if kids { out.extend([genre("g1", "Animation"), genre("g2", "Family")]); return out }
        const SOME: [&str; 12] = ["Comedy", "Sci-Fi", "Thriller", "Animation", "Crime", "Adventure", "Documentary", "Horror", "Romance", "Mystery", "Fantasy", "Action"];
        let mut genres: Vec<String> = self.store.cached(&format!("gustos:{}", st.profile)).ok().flatten().and_then(|c| serde_json::from_str(&c.0).ok()).unwrap_or_default();
        genres.truncate(2);
        for i in 0..SOME.len() { let g = SOME[(day + i * 5) % SOME.len()]; if !genres.iter().any(|x| x == g) { genres.push(g.into()) } }
        // From 1970 to five years ago, not in order.
        let year = 1970 + (day as u32 * 17) % (now - 1974);
        out.extend([genre("g1", &genres[0]), pick("best", t.get_best_rated(), Filter { score: Some(8), ..any.clone() }), genre("g2", &genres[1]), Feed { id: "sagas".into(), title: t.get_sagas().into(), key: format!("sagas:{language}"), from: Place::Sagas },
            pick("year", t.invoke_best_of(year.to_string().into()), Filter { years: Some((year, year)), score: Some(6), ..any.clone() }), genre("g3", &genres[2]), genre("g4", &genres[3])]);
        out
    }

    pub fn load_home(self: &Rc<Self>) {
        // It would not be seen behind the sign-in form, and on a TV with little memory the system closes others to make room,
        // such as the service that lets Fire TV type from a phone.
        if self.needs_account() { return }
        let (feeds, epoch) = {
            let mut st = self.st.borrow_mut();
            st.home_epoch += 1;
            let feeds = self.feeds(&st);
            let progress = self.store.continue_watching(st.profile, 20).unwrap_or_default();
            let mut old: Vec<Option<Row>> = std::mem::take(&mut st.home_slots);
            old.extend(std::mem::take(&mut st.home.rows).into_iter().map(Some));
            // Existing rows are reused so that their posters are not reloaded.
            let slots = feeds.iter().map(|f| old.iter_mut().find(|r| r.as_ref().is_some_and(|r| r.title == f.title)).and_then(Option::take));
            let slots = slots.collect::<Vec<_>>();
            st.home_slots = feeds.iter().zip(slots).map(|(f, old)| match f.from {
                Place::Going => Some(Row::new(&f.title, progress.iter().map(from_progress).map(|c| self.rated(c)).collect())),
                Place::Channels { kept } => Some({ let mut r = Row::new(&f.title, self.home_channels(&st, kept).into_iter().map(|i| Card { id: i.id, kind: i.kind, name: i.name, poster: i.poster, ..Default::default() }).collect()); r.more = true; r }),
                _ => old,
            }).collect();
            st.home_feeds = feeds.iter().map(|f| Known { id: f.id.clone(), title: f.title.clone(), own: matches!(f.from, Place::Pick(_)) }).collect();
            (feeds, st.home_epoch)
        };
        self.write_widget();
        self.ui.global::<Catalog>().set_loading(!feeds.is_empty() || self.st.borrow().addons.is_empty());
        // What there already was is shown at once; what is stored on disk, when it has been read.
        self.publish_home();
        let store = self.store.clone();
        let read = self.runtime.spawn_blocking(move || feeds.into_iter().map(|f| { let k = kept(&store, &f); (f, k) }).collect::<Vec<_>>());
        self.task(read, move |a, r| match r { Ok(v) => a.fill_rows(v, epoch), Err(e) => note!("home: {e}") });
    }
    fn fill_rows(self: &Rc<Self>, feeds: Vec<(Feed, Kept<Body>)>, epoch: u64) {
        if self.st.borrow().home_epoch != epoch { return }
        let global = self.ui.global::<Catalog>();
        let mut pending = 0;
        let mut picks: Vec<(usize, Feed, bool)> = Vec::new();
        let (mut because, mut foryou) = (Vec::new(), None);
        for (slot, (f, stored)) in feeds.into_iter().enumerate() {
            match f.from { Place::Going | Place::Channels { .. } => continue, Place::Soon => { self.load_soon(slot, epoch, f.title); continue } Place::Because(s) => { because.push((slot, f.title, s)); continue } _ => {} }
            let fresh = stored.as_ref().is_some_and(|(_, age)| *age < CATALOG_AGE);
            if matches!(f.from, Place::Sagas) { self.load_sagas(slot, epoch, f, stored.and_then(|(b, age)| if let Body::Sagas(v) = b { Some((v, age)) } else { None })); continue }
            if matches!(f.from, Place::ForYou) { let stored = stored.and_then(|(b, _)| if let Body::Similar(v) = b { Some(v) } else { None }); if fresh { self.load_foryou(slot, epoch, f, stored, true, vec![]) } else { foryou = Some(((slot, f), stored)) } continue }
            if let Place::News = f.from { self.load_news(slot, epoch, f, stored.filter(|_| fresh).and_then(|(b, _)| if let Body::Aired(v) = b { Some(v) } else { None })); continue }
            let shown = self.st.borrow().home.rows.iter().any(|r| r.title == f.title);
            if !shown && let Some((Body::Metas(m), _)) = &stored { self.fill_home(slot, m, &f) }
            if matches!(f.from, Place::Pick(_)) { picks.push((slot, f, fresh)); continue }
            if fresh { continue }
            let Place::Addon(url, kind, id) = &f.from else { continue };
            pending += 1;
            let (http, store, web) = (self.addon.clone(), self.store.clone(), self.http.clone());
            let (dress, language) = (self.holds_files(url, kind), settings::region(&self.st.borrow().settings.language).1);
            let (url, kind, id, key) = (url.clone(), kind.clone(), id.clone(), f.key.clone());
            self.task(async move {
                let mut m = http.catalog(&url, &kind, &id, &[]).await?;
                if dress { m = catalog::Catalog::new(&web, &store, language).dress(m).await }
                if !m.is_empty() { store.save_cache(&key, &serde_json::to_string(&m)?)?; }
                rate(&store, &mut m);
                Ok::<_, Error>(m)
            }, move |a, r| {
                if a.st.borrow().home_epoch != epoch { return }
                match r {
                    Ok(m) => { a.fill_home(slot, &m, &f); a.publish_home() }
                    Err(e) => { note!("catalogue: {e}"); if a.st.borrow().home.rows.is_empty() { a.say(a.ui.global::<Str>().get_offline()) } }
                }
                a.ui.global::<Catalog>().set_loading(false);
            });
        }
        // What "For you" already shows is not repeated: if it is being rebuilt, wait for the new one.
        if !because.is_empty() { if let Some((f, stored)) = foryou { self.load_foryou(f.0, epoch, f.1, stored, false, because) } else { self.load_because(because, epoch) } }
        else if let Some((f, stored)) = foryou { self.load_foryou(f.0, epoch, f.1, stored, false, vec![]) }
        // If one expires all are requested: that spreads the titles out and avoids the same ones in every row.
        if picks.iter().any(|p| !p.2) { pending += 1; self.load_picks(picks, epoch) }
        self.publish_home();
        self.name_home();
        if pending == 0 && !self.st.borrow().addons.is_empty() { global.set_loading(false) }
    }
    /// The catalogue is made of the user's files, with no poster or details.
    pub fn holds_files(&self, url: &str, kind: &str) -> bool { kind == FILES && self.st.borrow().addons.iter().any(|a| a.url == url && a.manifest.resources.iter().any(|r| matches!(r, addon::Resource::Name(n) | addon::Resource::Full { name: n, .. } if n == "stream"))) }
    fn load_picks(self: &Rc<Self>, picks: Vec<(usize, Feed, bool)>, epoch: u64) {
        let (http, store, language) = (self.http.clone(), self.store.clone(), settings::region(&self.st.borrow().settings.language).1);
        self.task(async move {
            use futures_util::StreamExt;
            let c = catalog::Catalog::new(&http, &store, language);
            let c = &c;
            let filters: Vec<Filter> = picks.iter().filter_map(|p| if let Place::Pick(f) = &p.1.from { Some(f.clone()) } else { None }).collect();
            let found: Vec<_> = futures_util::stream::iter(filters).map(|f| async move { c.browse(&f, None).await.map(|r| r.0) }).buffered(4).collect().await;
            let mut seen = std::collections::HashSet::new();
            let mut out = Vec::new();
            for ((slot, f, _), r) in picks.into_iter().zip(found) {
                let all = match r { Ok(v) => v, Err(e) => { note!("home: {e}"); continue } };
                let (mut row, again): (Vec<Meta>, Vec<Meta>) = all.into_iter().partition(|m| !seen.contains(&m.id));
                row.extend(again.into_iter().take(12usize.saturating_sub(row.len())));
                row.truncate(40);
                // Only those visible without scrolling the row count.
                seen.extend(row.iter().take(12).map(|m| m.id.clone()));
                if !row.is_empty() { store.save_cache(&f.key, &serde_json::to_string(&row)?)?; }
                rate(&store, &mut row);
                out.push((slot, row, f));
            }
            Ok::<_, Error>(out)
        }, move |a, r| {
            if a.st.borrow().home_epoch != epoch { return }
            match r {
                Ok(v) => {
                    if v.is_empty() && a.st.borrow().home.rows.is_empty() { a.say(a.ui.global::<Str>().get_offline()) }
                    for (slot, m, f) in &v { a.fill_home(*slot, m, f) }
                    a.publish_home();
                    a.name_home();
                }
                Err(e) => note!("home: {e}"),
            }
            a.ui.global::<Catalog>().set_loading(false);
        });
    }
    /// Puts the titles of our own catalogue in the user's language.
    fn name_home(self: &Rc<Self>) {
        let (ids, language) = {
            let st = self.st.borrow();
            (st.home.rows.iter().filter(|r| st.home_feeds.iter().any(|f| f.own && f.title == r.title)).flat_map(|r| r.cards.iter().map(|c| c.id.clone())).collect::<Vec<_>>(), settings::region(&st.settings.language).1)
        };
        if language == "en" || ids.is_empty() { return }
        let (http, store) = (self.http.clone(), self.store.clone());
        self.task(async move { catalog::Catalog::new(&http, &store, language).names(ids).await }, move |a, names| {
            if settings::region(&a.st.borrow().settings.language).1 != language { return }
            for r in &mut a.st.borrow_mut().home.rows { r.rename(&names) }
            a.choose_leads();
            a.ui.global::<Catalog>().set_hero_id("".into());
            a.load_hero();
        });
    }
    /// Episodes from the last three weeks that the profile has not watched yet, of the series it follows.
    fn load_news(self: &Rc<Self>, slot: usize, epoch: u64, f: Feed, stored: Option<Vec<Aired>>) {
        let profile = self.st.borrow().profile;
        let followed = self.store.followed(profile).unwrap_or_default();
        if followed.is_empty() { return }
        if let Some(v) = stored { self.fill_news(slot, profile, &followed, &v, &f.title); return }
        let (http, store) = (self.http.clone(), self.store.clone());
        let ids: Vec<String> = followed.iter().map(|i| i.id.clone()).collect();
        self.task(async move {
            let v = news::fetch(&http, &ids).await?;
            store.save_cache(&f.key, &serde_json::to_string(&v)?)?;
            Ok::<_, Error>((v, f))
        }, move |a, r| {
            if a.st.borrow().home_epoch != epoch { return }
            match r { Ok((v, f)) => { a.fill_news(slot, profile, &followed, &v, &f.title); a.publish_home() } Err(e) => note!("news: {e}") }
        });
    }
    fn fill_news(&self, slot: usize, profile: i64, followed: &[LibraryItem], aired: &[Aired], title: &str) {
        let new = news::recent(&self.store, profile, aired);
        let cards: Vec<Card> = new.iter().filter_map(|e| {
            // The stored title is in the user's language.
            let own = followed.iter().find(|i| i.id == e.series)?;
            Some(Card { id: e.series.clone(), kind: "series".into(), name: own.name.clone(), label: Some(format!("{}×{:02} · {}", e.season, e.episode, own.name)), poster: own.poster.clone().or(e.poster.clone()), ..Default::default() })
        }).collect();
        if !self.st.borrow().locked {
            let fresh = news::untold(&self.store, profile, &new);
            let names: Vec<&str> = cards.iter().filter(|c| fresh.iter().any(|e| e.series == c.id)).map(|c| c.name.as_str()).collect();
            if !names.is_empty() { self.say(format!("{}: {}", title, names.join(", ")).into()) }
        }
        if let Some(s) = self.st.borrow_mut().home_slots.get_mut(slot) { *s = Some(Row::new(title, cards)) }
    }
    /// `metas` must already carry their ratings: see `rate`.
    fn fill_home(&self, slot: usize, metas: &[Meta], f: &Feed) {
        let mut row = Row::new(&f.title, metas.iter().map(from_meta).collect());
        row.more = true;
        if let Some(s) = self.st.borrow_mut().home_slots.get_mut(slot) { *s = Some(row) }
    }
    pub fn publish_home(self: &Rc<Self>) {
        let g = self.ui.global::<Catalog>();
        let at = (g.get_home_row(), g.get_home_col());
        // Row at the very top, if the header is no longer visible.
        let top = self.views.borrow().get(&(Page::Home as i32)).filter(|_| self.touch() && g.get_home_pos() < -g.get_home_rail()).map(|v| v.0.max(0) as usize);
        let seen: Option<(String, usize)>;
        let moved = {
            let mut st = self.st.borrow_mut();
            let current = st.home.rows.get(at.0 as usize).map(|r| r.title.clone());
            let old = std::mem::take(&mut st.home_order);
            seen = top.and_then(|t| old.get(t).cloned().map(|n| (n, t)));
            // Rows go onto the shelf in order; the gaps keep waiting for their catalogue.
            let ready: Vec<Row> = st.home_slots.iter_mut().filter_map(|s| s.take_if(|r| !r.cards.is_empty())).collect();
            let old = std::mem::take(&mut st.home.rows);
            let mut all: Vec<Row> = old.into_iter().filter(|o| !ready.iter().any(|r| r.title == o.title)).collect();
            all.extend(ready);
            let order: Vec<String> = st.home_feeds.iter().map(|f| f.title.clone()).collect();
            all.retain(|r| order.contains(&r.title));
            all.sort_by_key(|r| order.iter().position(|t| *t == r.title));
            st.home.set(all);
            st.home_order = st.home.rows.iter().map(|r| r.title.clone()).collect();
            // If rows arrive above, the selection stays on the one the user was on.
            let last = st.home.rows.len().saturating_sub(1);
            if at == (0, 0) { 0 } else { current.and_then(|c| st.home.rows.iter().position(|r| r.title == c)).unwrap_or((at.0 as usize).min(last)) }
        };
        if moved as i32 != at.0 { g.set_home_row(moved as i32) }
        // With touch, what is being looked at does not move even if rows arrive above.
        if let Some((title, was)) = seen && let Some(now) = self.st.borrow().home.rows.iter().position(|r| r.title == title) && now != was {
            g.set_home_pos(g.get_home_pos() - (now as f32 - was as f32) * g.get_home_rail());
        }
        self.choose_leads();
        self.refresh_posters(Page::Home);
    }
    pub fn refresh_posters(self: &Rc<Self>, page: Page) {
        if self.touch() {
            let Some((top, rows, across)) = self.views.borrow().get(&(page as i32)).copied() else { return };
            if page == Page::Home { self.load_hero() }
            // Several catalogues may be missing at once: they are requested up to the last visible row.
            if page == Page::Browse { self.browse_seen(top + rows) }
            let missing = Self::shelf(&mut self.st.borrow_mut(), page).map(|s| s.look_near(top.max(0) as usize, across.max(1) as usize, rows.max(1) as usize)).unwrap_or_default();
            return self.fetch_posters(page, missing);
        }
        let c = self.ui.global::<Catalog>();
        let (row, col) = if page == Page::Home { (c.get_home_row(), c.get_home_col()) } else if page == Page::Browse { (self.ui.global::<Browse>().get_row(), 0) } else { (0, 0) };
        let visible = (self.ui.window().size().width as f32 / self.ui.window().scale_factor() / 182.0) as i32;
        self.load_posters(page, row, (col - 1).max(0), visible.max(4));
    }

    fn shelf(st: &mut State, page: Page) -> Option<&mut Shelf> {
        Some(match page { Page::Home => &mut st.home, Page::Search => &mut st.search, Page::Library => &mut st.library, Page::Browse => &mut st.browse, Page::Calendar => &mut st.calendar, _ => return None })
    }
    fn load_posters(self: &Rc<Self>, page: Page, row: i32, first: i32, visible: i32) {
        if page == Page::Home { self.load_hero() }
        if page == Page::Browse { self.browse_seen(row) }
        let window = self.ui.window();
        // On a TV's home only the chosen row and the title of the next one are visible.
        let tall = if crate::device::tv() && page == Page::Home { 1 } else { (window.size().height as f32 / window.scale_factor() / 300.0) as usize };
        let missing = Self::shelf(&mut self.st.borrow_mut(), page).map(|s| s.look_at(row.max(0) as usize, first.max(0) as usize, visible.max(1) as usize, tall.max(1))).unwrap_or_default();
        self.fetch_posters(page, missing);
    }
    fn fetch_posters(self: &Rc<Self>, page: Page, missing: Vec<(u64, usize, String)>) {
        let k = self.ui.window().scale_factor().clamp(1.0, 2.0);
        // On a TV, exactly the size of the card.
        let wide = if crate::device::tv() { self.ui.global::<Theme>().get_card_w() } else { 164.0 };
        let (w, h) = ((wide * k).ceil() as u32, (wide * k * 1.5).ceil() as u32);
        for (token, col, url) in missing {
            let images = self.images.clone();
            self.task(async move { tokio::time::timeout(images::TIMEOUT, images.load(&url, w, h)).await },
                move |a, r| if let (Ok(Ok(b)), Some(s)) = (r, Self::shelf(&mut a.st.borrow_mut(), page)) { s.set_image(token, col, Image::from_rgb8(b)) });
        }
    }

    /// Chooses the covers among what the profile likes, new releases and popular titles. The one on show does not change.
    fn choose_leads(self: &Rc<Self>) {
        {
            let st = self.st.borrow();
            let feeds = &st.home_feeds;
            let rows: Vec<&Row> = ["foryou", "pick:new", "pick:movies", "pick:series"].iter().filter_map(|id| { let t = &feeds.iter().find(|f| f.id == *id)?.title; st.home.rows.iter().find(|r| r.title == *t) }).collect();
            // Different ones every six hours.
            let seed = (time::now() / (6 * 3600)) as usize;
            let mut cards: Vec<Card> = Vec::new();
            for i in 0..8 { for r in &rows {
                let n = r.cards.len().min(12);
                if n > 0 && let c = &r.cards[(seed + i * 5) % n] && c.background.is_some() && cards.len() < LEADS && !cards.iter().any(|x| x.id == c.id) { cards.push(c.clone()) }
            } }
            let l = &mut *self.leads.borrow_mut();
            let now = l.cards.get(l.at).map(|c| c.id.clone());
            l.at = 0;
            if let Some(now) = now { match cards.iter().position(|c| c.id == now) {
                Some(i) => l.at = i,
                // It is still in the row it came from: another one has just arrived ahead of it.
                None => if let Some(c) = rows.iter().flat_map(|r| &r.cards).find(|c| c.id == now) { cards.insert(0, c.clone()); cards.truncate(LEADS) },
            } }
            l.cards = cards;
            let g = self.ui.global::<Catalog>();
            g.set_lead_count(l.cards.len() as i32);
            g.set_lead_at(l.at as i32);
        }
        if !self.turning.running() { self.turning.start(TimerMode::Repeated, LEAD_TIME, || if let Some(a) = app() { a.next_lead() }) }
    }
    /// It only changes if it is being looked at.
    fn next_lead(self: &Rc<Self>) {
        let (ui, g) = (self.ui.global::<Ui>(), self.ui.global::<Catalog>());
        let hidden = self.page() != Page::Home || ui.get_nav() || self.st.borrow().locked || self.ui.global::<CardMenu>().get_open() || self.ui.global::<Welcome>().get_open();
        if hidden || if self.touch() { g.get_home_pos() < -200.0 } else { !g.get_lead() } { return }
        // The clock goes on in the background: without this it would keep downloading covers nobody sees.
        if self.ui.window().is_minimized() || cfg!(target_os = "android") && !crate::device::watched() { return }
        self.turn_lead(1);
    }
    fn turn_lead(self: &Rc<Self>, by: i32) {
        {
            let l = &mut *self.leads.borrow_mut();
            if !l.cards.is_empty() { l.at = (l.at as i32 + by).rem_euclid(l.cards.len() as i32) as usize }
            self.ui.global::<Catalog>().set_lead_at(l.at as i32);
        }
        // One moved to by hand stays for its full time.
        if by != 0 && self.turning.running() { self.turning.restart() }
        self.load_hero();
    }
    /// What the header shows: the current cover or the chosen poster.
    fn hero_card(&self) -> Option<Card> {
        let g = self.ui.global::<Catalog>();
        let l = self.leads.borrow();
        if self.touch() || g.get_lead() { l.cards.get(l.at).cloned().or_else(|| self.st.borrow().home.card(0, 0).cloned()) } else { self.st.borrow().home.card(g.get_home_row(), g.get_home_col()).cloned() }
    }
    fn open_hero(self: &Rc<Self>) { if let Some(c) = self.hero_card() { self.open_item(c) } }

    /// Home header: the text changes at once and the image when the selection stops.
    fn load_hero(self: &Rc<Self>) {
        let g = self.ui.global::<Catalog>();
        let Some(card) = self.hero_card() else { return };
        if g.get_hero_id() == card.id.as_str() { return }
        g.set_hero_id(card.id.as_str().into());
        g.set_hero_title(card.name.as_str().into());
        g.set_hero_year(card.year.as_str().into());
        g.set_hero_rating(card.rating.as_str().into());
        g.set_hero_text(self.told(&card).unwrap_or_default().into());
        let (tv, turn) = (crate::device::tv(), self.images.next_turn());
        self.hero.start(TimerMode::SingleShot, Duration::from_millis(if tv { 110 } else { 240 }), move || {
            let Some(a) = app() else { return };
            a.tell_hero(&card);
            let Some(url) = backdrop(&card.background, &card.poster) else {
                let g = a.ui.global::<Catalog>();
                g.set_hero(Image::default());
                g.set_hero_shown(card.id.as_str().into());
                return;
            };
            let (images, id, shade, (w, h)) = (a.images.clone(), card.id.clone(), a.shade(), a.wide());
            a.ui.global::<Catalog>().set_shaded(shade.is_some());
            a.task(async move { match shade { Some(s) => images.cover(&url, s).await, None => images.load(&url, w, h).await } }, move |a, r| {
                let g = a.ui.global::<Catalog>();
                if g.get_hero_id() != id.as_str() { return }
                if let Ok(b) = r { g.set_hero(Image::from_rgb8(b)); g.set_hero_shown(id.as_str().into()) }
                if shade.is_some() { let (images, near) = (a.images.clone(), a.near_covers()); a.runtime.spawn(async move { images.prepare(near, turn).await }); }
            });
        });
    }
    /// On a TV, the cover is shaded once instead of on every frame. Only for the usual shape of screen, which is the one it is cut to.
    fn shade(&self) -> Option<images::Shade> {
        let (w, t) = (self.ui.window(), self.ui.global::<Theme>());
        let (size, menu) = (w.size(), t.get_menu_shade());
        if !crate::device::tv() || menu <= 0.0 || size.height == 0 || (size.width as f32 / size.height as f32 - 16.0 / 9.0).abs() > 0.02 { return None }
        let c = t.get_bg();
        Some(images::Shade { to: [c.red(), c.green(), c.blue()], menu: menu * w.scale_factor() / size.height as f32 })
    }
    /// Size for an image that fills the screen: the window's on computers, where a small one looks blurry on a large monitor.
    fn wide(&self) -> (u32, u32) {
        let s = self.ui.window().size();
        if self.touch() || crate::device::tv() { images::WIDE } else { (s.width.clamp(images::WIDE.0, 2560), s.height.clamp(images::WIDE.1, 1440)) }
    }
    /// Covers one step away with the remote.
    fn near_covers(&self) -> Vec<String> {
        let (g, st, l) = (self.ui.global::<Catalog>(), self.st.borrow(), self.leads.borrow());
        let (row, col) = (g.get_home_row(), g.get_home_col());
        let next: Vec<Option<&Card>> = if g.get_lead() { vec![l.cards.get((l.at + 1) % l.cards.len().max(1)), st.home.card(0, 0)] } else { vec![st.home.card(row, col + 1), st.home.card(row + 1, col), st.home.card(row, col + 2)] };
        next.into_iter().flatten().filter_map(|c| backdrop(&c.background, &c.poster)).collect()
    }

    /// Synopsis of a card that can be shown now. Nothing if it must first be looked up in the user's language.
    pub fn told(&self, card: &Card) -> Option<String> {
        let language = settings::region(&self.st.borrow().settings.language).1;
        let id = card.twin.as_ref().map_or(&card.id, |t| &t.1);
        if card.local || language == "en" || !id.starts_with("tt") { return Some(card.description.clone()).filter(|d| !d.is_empty()) }
        let l = catalog::Catalog::new(&self.http, &self.store, language).known(id)?;
        Some(if l.overview.is_empty() { card.description.clone() } else { l.overview }).filter(|d| !d.is_empty())
    }
    /// Looks up a card's synopsis: translated, the one it already had or the details add-on's.
    pub fn describe(self: &Rc<Self>, card: &Card, then: impl FnOnce(&Rc<App>, String) + Send + 'static) {
        let source = self.st.borrow().addons.iter().find(|x| x.enabled && x.manifest.provides("meta", &card.kind, &card.id)).map(|x| x.url.clone());
        let (client, http, store, card, language) = (self.addon.clone(), self.http.clone(), self.store.clone(), card.clone(), settings::region(&self.st.borrow().settings.language).1);
        self.task(async move {
            if !card.local && language != "en" && let Ok(l) = catalog::Catalog::new(&http, &store, language).localized(card.twin.as_ref().map_or(&card.id, |t| &t.1)).await && !l.overview.is_empty() { return l.overview }
            if !card.description.is_empty() { return card.description }
            match source { Some(u) => client.meta(&u, &card.kind, &card.id).await.ok().and_then(|m| m.description).unwrap_or_default(), None => String::new() }
        }, then);
    }
    fn tell_hero(self: &Rc<Self>, card: &Card) {
        if self.told(card).is_some() { return }
        let id = card.id.clone();
        self.describe(card, move |a, text| { let g = a.ui.global::<Catalog>(); if g.get_hero_id() == id.as_str() { g.set_hero_text(text.into()) } });
    }
    pub fn images(&self) -> Arc<Images> { self.images.clone() }
    pub fn find(self: &Rc<Self>, q: SharedString) {
        let epoch = { let mut st = self.st.borrow_mut(); st.search_epoch += 1; st.search_epoch };
        let g = self.ui.global::<Catalog>();
        g.set_query(q.clone());
        let q = q.trim().to_string();
        if q.chars().count() < 2 { self.st.borrow_mut().search.set(vec![]); g.set_loading(false); return }
        g.set_loading(true);
        // Waits for typing to stop.
        self.typing.start(TimerMode::SingleShot, Duration::from_millis(280), move || {
            let Some(a) = app() else { return };
            a.search_more(epoch, &q);
            if a.st.borrow().kids {
                let (http, store, language, q) = (a.http.clone(), a.store.clone(), settings::region(&a.st.borrow().settings.language).1, q.clone());
                a.task(async move { catalog::Catalog::new(&http, &store, language).search_kids(&q).await.map_err(|e| note!("kids: {e}")).unwrap_or_default() }, move |a, m| {
                    if a.st.borrow().search_epoch != epoch { return }
                    let t = a.ui.global::<Str>();
                    let rows = [("movie", t.get_movies()), ("series", t.get_series())].map(|(k, name)| Row::new(&name, m.iter().filter(|m| m.kind == k).map(from_meta).collect()));
                    a.place_search(epoch, 2, rows.into());
                    a.ui.global::<Catalog>().set_loading(false);
                });
                return;
            }
            let wanted: Vec<(String, String, AddonCatalog)> = a.st.borrow().addons.iter().filter(|x| x.enabled)
                .flat_map(|x| x.manifest.catalogs.iter().filter(|c| c.supports("search")).map(|c| (x.url.clone(), a.catalog_title(c, &x.manifest.name), c.clone()))).collect();
            let mut wanted = wanted;
            wanted.sort_by_key(|w| !m3u::is_list(&w.0));
            let http = a.addon.clone();
            let q = q.clone();
            a.task(async move {
                futures_util::future::join_all(wanted.into_iter().map(|(u, t, c)| { let (h, q) = (http.clone(), q.clone());
                    async move { (t, h.catalog(&u, &c.kind, &c.id, &[("search", &q)]).await.unwrap_or_default()) } })).await
            }, move |a, found| {
                if a.st.borrow().search_epoch != epoch { return }
                // The same title may arrive through several catalogues.
                let mut seen = std::collections::HashSet::new();
                let rows = found.into_iter().map(|(t, m)| Row::new(&t, m.iter().filter(|m| seen.insert(m.id.clone())).map(from_meta).collect())).collect();
                a.place_search(epoch, 2, rows);
                a.ui.global::<Catalog>().set_loading(false);
            });
        });
    }

    /// With the rating from the last time its details were opened.
    pub fn rated(&self, mut c: Card) -> Card { if c.rating.is_empty() { c.rating = self.store.rating(&c.id) } c }
    pub fn load_library(self: &Rc<Self>) {
        let s = self.ui.global::<Str>();
        {
            let mut st = self.st.borrow_mut();
            let saved = self.store.library(st.profile).unwrap_or_default();
            let card = |i: &LibraryItem, list| self.rated(Card { id: i.id.clone(), kind: i.kind.clone(), name: i.name.clone(), poster: i.poster.clone(), list, ..Default::default() });
            let of = |fits: fn(&str) -> bool| saved.iter().filter(|i| fits(&i.kind)).map(|i| card(i, None)).collect::<Vec<_>>();
            let going = self.store.continue_watching(st.profile, 40).unwrap_or_default();
            let history = self.store.history(st.profile, 200).unwrap_or_default();
            let mut rows = vec![Row::new(&s.get_continue_watching(), going.iter().map(from_progress).map(|c| self.rated(c)).collect())];
            for l in self.store.lists(st.profile, "").unwrap_or_default() {
                rows.push(Row::new(&l.name, self.store.list_items(st.profile, l.id).unwrap_or_default().iter().map(|i| card(i, Some(l.id))).collect()));
            }
            rows.extend([
                Row::new(&s.get_movies(), of(|k| !matches!(k, "series" | "tv" | "channel"))), Row::new(&s.get_series(), of(|k| k == "series")), Row::new("TV", of(|k| matches!(k, "tv" | "channel"))),
                Row::new(&s.get_history(), history.iter().map(from_progress).map(|c| self.rated(c)).collect()),
            ]);
            st.library.set(rows);
        }
        self.refresh_posters(Page::Library);
    }
    /// Delete in the library: removes what was saved, from its list if it is in one, or its progress if it is "Continue watching" or "History".
    fn remove_card(self: &Rc<Self>, row: i32, col: i32) {
        let (profile, card) = { let st = self.st.borrow(); (st.profile, st.library.card(row, col).cloned()) };
        let Some(c) = card else { return };
        if c.video.is_some() { let _ = self.store.forget_progress(profile, &c.id); }
        else {
            let item = LibraryItem { id: c.id, kind: c.kind, name: c.name, poster: c.poster };
            let _ = match c.list { Some(l) => self.store.toggle_list(profile, l, &item), None => self.store.toggle_library(profile, &item).map(drop) };
        }
        self.load_library();
    }

    // ---- Lists ----
    /// Opens the lists panel: to save the open title or to manage them.
    fn open_lists(&self, manage: bool) {
        let g = self.ui.global::<Lists>();
        g.set_manage(manage);
        self.show_lists();
        g.set_open(true);
    }
    fn current_item(&self) -> Option<LibraryItem> {
        let st = self.st.borrow();
        st.open.as_ref().map(|o| &o.meta).map(|m| LibraryItem { id: m.id.clone(), kind: m.kind.clone(), name: m.name.clone(), poster: m.poster.clone() })
    }
    fn show_lists(&self) {
        let g = self.ui.global::<Lists>();
        let profile = self.st.borrow().profile;
        let item = if g.get_manage() { None } else { self.current_item() };
        let id = item.as_ref().map_or("", |i| &i.id);
        let mut rows = Vec::new();
        if item.is_some() {
            let count = self.store.library(profile).map_or(0, |l| l.len());
            rows.push(ListRow { id: 0, name: self.ui.global::<Str>().get_library(), count: count as i32, has: self.store.in_library(profile, id).unwrap_or(false) });
        }
        rows.extend(self.store.lists(profile, id).unwrap_or_default().into_iter().map(|l| ListRow { id: l.id as i32, name: l.name.into(), count: l.count as i32, has: l.has }));
        g.set_rows(model(rows));
    }
    /// After any change: the panel and what is underneath.
    fn lists_changed(self: &Rc<Self>) {
        self.show_lists();
        match self.page() { Page::Library => self.load_library(), Page::Details => self.show_detail(), _ => {} }
    }
    fn toggle_list(self: &Rc<Self>, id: i32) {
        let Some(item) = self.current_item() else { return };
        let profile = self.st.borrow().profile;
        let r = if id == 0 { self.store.toggle_library(profile, &item).map(drop) } else { self.store.toggle_list(profile, id.into(), &item) };
        if let Err(e) = r { self.say(e.to_string().into()) }
        self.lists_changed();
    }
    fn create_list(self: &Rc<Self>, name: &str) {
        let name: String = name.trim().chars().take(40).collect();
        if name.is_empty() { return }
        let profile = self.st.borrow().profile;
        match self.store.add_list(profile, &name) {
            // Created from a title's details, the title goes straight in.
            Ok(id) => if !self.ui.global::<Lists>().get_manage() && let Some(i) = self.current_item() { let _ = self.store.toggle_list(profile, id, &i); },
            Err(e) => self.say(e.to_string().into()),
        }
        self.lists_changed();
    }
    fn rename_list(self: &Rc<Self>, id: i32, name: &str) {
        let name: String = name.trim().chars().take(40).collect();
        if !name.is_empty() { let _ = self.store.rename_list(self.st.borrow().profile, id.into(), &name); }
        self.lists_changed();
    }
    fn remove_list(self: &Rc<Self>, id: i32) {
        let _ = self.store.remove_list(self.st.borrow().profile, id.into());
        self.lists_changed();
    }

    // ---- Details ----
    fn open_card(self: &Rc<Self>, page: Page, row: i32, col: i32) {
        let Some(c) = Self::shelf(&mut self.st.borrow_mut(), page).and_then(|s| s.card(row, col).cloned()) else { return };
        self.open_item(c);
    }
    pub fn open_item(self: &Rc<Self>, c: Card) {
        if c.kind == crate::sagas::KIND { self.open_saga(&c.id); return }
        // A channel has no details to look at.
        if m3u::is_list(&c.id) && c.kind != FILES { self.open_channel(Meta { id: c.id, kind: c.kind, name: c.name, poster: c.poster, ..Default::default() }); return }
        let group = catalog::Catalog::group(&self.store, &c.id);
        if c.local {
            // What was saved earlier with the poster or title in English is brought up to date.
            let profile = self.st.borrow().profile;
            let _ = self.store.update_item(profile, &LibraryItem { id: c.id.clone(), kind: c.kind.clone(), name: c.name.clone(), poster: c.poster.clone() });
        }
        let epoch = {
            let mut st = self.st.borrow_mut();
            st.detail_epoch += 1;
            st.resume_at = None;
            st.open = Some(Open { meta: Meta { file: c.file.clone(), twin: c.twin.clone().or_else(|| group.as_ref().map(|g| g.work.clone())), id: c.id.clone(), kind: c.kind.clone(), name: c.name.clone(), poster: c.poster.clone(), background: c.background.clone(), description: Some(c.description.clone()).filter(|d| !d.is_empty()), release_info: Some(c.year.clone()).filter(|y| !y.is_empty()), imdb_rating: Some(c.rating.clone()).filter(|r| !r.is_empty()), ..Default::default() }, ..Default::default() });
            st.detail_epoch
        };
        let d = self.ui.global::<Details>();
        d.set_loading(true);
        d.set_item(Detail::default());
        d.set_cast(model(vec![]));
        self.show_detail();
        self.show(Page::Details);

        let urls: Vec<String> = self.st.borrow().addons.iter().filter(|a| a.enabled && a.manifest.provides("meta", &c.kind, &c.id)).map(|a| a.url.clone()).collect();
        let http = self.addon.clone();
        // The episodes of a series in several files are gathered here.
        let group = group.map(|g| {
            let st = self.st.borrow();
            let from = |kind: &str, id: &str| st.addons.iter().filter(|a| a.enabled && a.manifest.provides("meta", kind, id)).map(|a| a.url.clone()).collect::<Vec<_>>();
            let parts: Vec<_> = g.parts.into_iter().map(|p| (from(&c.kind, &p.id), p)).collect();
            (parts, from(&g.work.0, &g.work.1), g.work)
        });
        self.task(async move {
            if let Some((parts, about, work)) = group { let videos = joined(&http, &c.kind, parts, &about, &work).await; return (Some(Meta { id: c.id.clone(), kind: c.kind.clone(), name: c.name.clone(), videos, ..Default::default() }), c) }
            for u in &urls { if let Ok(m) = http.meta(u, &c.kind, &c.id).await { return (Some(m), c) } }
            (None, c)
        }, move |a, (meta, card)| {
            if a.st.borrow().detail_epoch != epoch { return }
            {
                let mut st = a.st.borrow_mut();
                let profile = st.profile;
                let Some(o) = &mut st.open else { return };
                if let Some(mut m) = meta {
                    if m.kind.is_empty() { m.kind = o.meta.kind.clone() }
                    // The card's is the one the user has seen, often in their language.
                    m.twin = o.meta.twin.take();
                    m.file = o.meta.file.take();
                    m.poster = o.meta.poster.take().or(m.poster);
                    m.background = m.background.or(o.meta.background.take());
                    m.imdb_rating = m.imdb_rating.or(o.meta.imdb_rating.take());
                    m.release_info = m.release_info.or(o.meta.release_info.take());
                    o.meta = m;
                }
                // The card's title is the one the user has seen; the synopsis, only if it comes in their language.
                if !card.name.is_empty() { o.meta.name = card.name.clone() }
                if card.local && !card.description.is_empty() { o.meta.description = Some(card.description.clone()) }
                o.meta.videos.sort_by_key(|v| (v.season.unwrap_or(0) == 0, v.season, v.episode));
                o.season = default_episode(&a.store, profile, &o.meta).and_then(|i| o.meta.videos[i].season).unwrap_or(1);
            }
            a.ui.global::<Details>().set_loading(false);
            a.show_detail();
            a.complete_detail(epoch, !card.local || card.description.is_empty());
            a.play_wish();
            let url = a.st.borrow().open.as_ref().and_then(|o| backdrop(&o.meta.background, &o.meta.poster));
            if let Some(url) = url {
                let (images, (w, h)) = (a.images.clone(), a.wide());
                a.task(async move { if crate::device::tv() { images.small(&url).await } else { images.load(&url, w, h).await } }, move |a, r| {
                    let Ok(b) = r else { return };
                    if a.st.borrow().detail_epoch != epoch { return }
                    let d = a.ui.global::<Details>();
                    let mut i = d.get_item();
                    i.image = Image::from_rgb8(b);
                    d.set_item(i);
                });
            }
        });
    }
    pub fn voice_language(&self) -> &'static str {
        let l = &self.st.borrow().settings.language;
        settings::LANGUAGES.iter().find(|x| x.0 == l).map_or("en-US", |x| x.2)
    }
    pub fn show_detail(&self) {
        let d = self.ui.global::<Details>();
        let s = self.ui.global::<Str>();
        {
            let st = self.st.borrow();
            let Some(o) = &st.open else { return };
            let m = &o.meta;
            let text = |t: &Option<String>| SharedString::from(t.as_deref().unwrap_or(""));
            let next = default_episode(&self.store, st.profile, m);
            let video = next.map_or(m.id.clone(), |i| m.videos[i].id.clone());
            let started = self.store.progress(st.profile, &video).ok().flatten().is_some_and(|p| !p.watched && p.position > 30.0);
            let mut resume = if started { s.get_resume() } else { s.get_play() }.to_string();
            if let Some(v) = next.map(|i| &m.videos[i]).filter(|_| !single(m)) { resume += &format!("  {}×{:02}", v.season.unwrap_or(1), v.episode.unwrap_or(1)) }
            d.set_item(Detail {
                title: m.name.as_str().into(), year: text(&m.release_info), rating: text(&m.imdb_rating), runtime: text(&m.runtime),
                genres: m.genres.iter().take(3).map(|g| catalog::genre(g, settings::region(&st.settings.language).1)).collect::<Vec<_>>().join(" · ").into(), cast: m.cast.iter().take(6).cloned().collect::<Vec<_>>().join(", ").into(),
                description: text(&m.description), image: d.get_item().image, in_library: self.store.in_library(st.profile, &m.id).unwrap_or(false) || self.store.lists(st.profile, &m.id).is_ok_and(|l| l.iter().any(|l| l.has)),
                series: !m.videos.is_empty() && m.kind != "movie" && !single(m), resume: resume.into(),
            });
            let mut seasons: Vec<i32> = m.videos.iter().map(|v| v.season.unwrap_or(0) as i32).collect();
            seasons.dedup();
            if single(m) { seasons.clear() }
            d.set_seasons(model(seasons));
        }
        self.show_episodes();
    }
    fn show_episodes(&self) {
        let mut st = self.st.borrow_mut();
        let profile = st.profile;
        let Some(o) = &mut st.open else { return };
        let alone = single(&o.meta);
        let stills = self.stills.borrow();
        o.shown = (0..o.meta.videos.len()).filter(|i| !alone && o.meta.videos[*i].season.unwrap_or(0) == o.season).collect();
        let rows = o.shown.iter().map(|i| {
            let v = &o.meta.videos[*i];
            let p = self.store.progress(profile, &v.id).ok().flatten();
            let n = v.episode.unwrap_or(*i as u32 + 1);
            Episode {
                id: v.id.as_str().into(), image: v.thumbnail.as_ref().and_then(|u| stills.get(u)).cloned().unwrap_or_default(), number: n as i32, title: v.title.clone().unwrap_or_else(|| n.to_string()).into(), overview: v.overview.clone().unwrap_or_default().into(),
                date: v.released.as_deref().and_then(|d| d.get(..10)).unwrap_or("").into(), watched: p.as_ref().is_some_and(|p| p.watched),
                progress: p.filter(|p| !p.watched && p.duration > 0.0).map_or(0.0, |p| (p.position / p.duration) as f32),
            }
        }).collect();
        let d = self.ui.global::<Details>();
        d.set_season(o.season as i32);
        d.set_episodes(model(rows));
        drop(st);
        self.show_extras();
    }
    /// The picture of an episode that has just come into view. The add-on or the catalogue gives it, as with posters.
    fn load_still(self: &Rc<Self>, row: i32) {
        let address = move |a: &App| { let st = a.st.borrow(); let o = st.open.as_ref()?; o.meta.videos.get(*o.shown.get(row as usize)?)?.thumbnail.clone().filter(|u| u.starts_with("http")) };
        let Some(url) = address(self) else { return };
        {
            let mut all = self.stills.borrow_mut();
            if all.contains_key(&url) { return }
            if all.len() >= STILLS { all.clear() }
        }
        let images = self.images.clone();
        let k = self.ui.window().scale_factor().clamp(1.0, 2.0);
        self.task(async move { let r = tokio::time::timeout(images::TIMEOUT, images.load(&url, (124.0 * k) as u32, (70.0 * k) as u32)).await; (url, r) }, move |a, (url, r)| {
            let image = match r { Ok(Ok(b)) => Image::from_rgb8(b), Ok(Err(Error::Status(_) | Error::Data(_))) => Image::default(), _ => return };
            a.stills.borrow_mut().insert(url.clone(), image.clone());
            // Another season or title may be open by now.
            if address(a).as_ref() != Some(&url) { return }
            let rows = a.ui.global::<Details>().get_episodes();
            if let Some(mut e) = rows.row_data(row as usize) { e.image = image; rows.set_row_data(row as usize, e) }
        });
    }
    fn play_default(self: &Rc<Self>, auto: bool) {
        let i = self.default_index();
        self.watch(i, auto);
    }
    fn default_index(&self) -> Option<usize> { let st = self.st.borrow(); default_episode(&self.store, st.profile, &st.open.as_ref()?.meta) }
    /// A film, or the episode that is next.
    pub fn download_default(self: &Rc<Self>) { let i = self.default_index(); self.open_downloads(i) }
    fn play_episode(self: &Rc<Self>, i: i32) {
        let v = self.st.borrow().open.as_ref().and_then(|o| o.shown.get(i as usize).copied());
        let auto = self.st.borrow().settings.auto_source;
        if v.is_some() { self.watch(v, auto) }
    }

    // ---- Add-ons and plugins ----
    pub fn show_addons(&self) {
        let st = self.st.borrow();
        let rows = st.addons.iter().map(|a| AddonRow { name: a.manifest.name.as_str().into(), detail: a.manifest.description.clone().unwrap_or_default().replace('\n', " ").into(), enabled: a.enabled, plugin: false })
            .chain(st.plugins.iter().map(|p| AddonRow { name: p.manifest.name.as_str().into(), detail: p.manifest.scrapers.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ").into(), enabled: p.enabled, plugin: true }));
        self.ui.global::<Config>().set_addons(model(rows.collect()));
    }
    pub fn save_plugins(&self) { let _ = self.store.set_setting(1, "plugins", &self.st.borrow().plugins); }
    pub fn add_addon(self: &Rc<Self>, url: &str) {
        if m3u::looks_like(url) { self.add_list(url); return }
        let c = self.ui.global::<Config>();
        let s = self.ui.global::<Str>();
        let typed = url.to_string();
        let Ok(url) = addon::normalize_url(url) else { self.say(s.get_addon_bad()); return };
        c.set_busy(true);
        let client = self.http.clone();
        let u = url.clone();
        self.task(async move {
            let r = client.get(&u).send().await?;
            if !r.status().is_success() { return Err(Error::Status(r.status().as_u16())) }
            let v: serde_json::Value = serde_json::from_slice(&http::read_limited(r, 4 << 20).await?)?;
            // A plugin repository is recognised by its list of "scrapers".
            if v["scrapers"].is_array() { Ok((None, Some(serde_json::from_value::<plugin::Manifest>(v)?))) } else { Ok((Some(serde_json::from_value::<addon::Manifest>(v)?), None)) }
        }, move |a, r| {
            a.ui.global::<Config>().set_busy(false);
            let s = a.ui.global::<Str>();
            match r {
                Ok((Some(m), _)) => { let _ = a.store.save_addon(&url, &m); a.reload_addons() }
                Ok((_, Some(manifest))) => {
                    { let mut st = a.st.borrow_mut(); st.plugins.retain(|p| p.url != url); st.plugins.push(PluginRepo { url, manifest, enabled: true }) }
                    a.save_plugins();
                }
                // Many lists cannot be recognised by their address.
                _ => { a.add_list(&typed); return }
            }
            a.say(s.get_addon_added());
            a.show_addons();
            a.show_market();
        });
    }
    /// M3U list from an address.
    fn add_list(self: &Rc<Self>, typed: &str) {
        self.ui.global::<Config>().set_busy(true);
        self.ui.global::<Live>().set_busy(true);
        let (client, http, typed) = (self.addon.clone(), self.http.clone(), typed.to_string());
        self.task(async move { client.lists.add(&http, &typed).await }, |a, r| a.keep_list(r));
    }
    pub fn keep_list(self: &Rc<Self>, r: Result<(String, addon::Manifest), Error>) {
        self.ui.global::<Config>().set_busy(false);
        self.ui.global::<Live>().set_busy(false);
        let s = self.ui.global::<Str>();
        match r {
            Ok((url, mut m)) => {
                // Two lists from the same server would have the same name.
                let taken: Vec<String> = self.st.borrow().addons.iter().filter(|a| a.url != url).map(|a| a.manifest.name.clone()).collect();
                let name = m.name.clone();
                let mut n = 1;
                while taken.contains(&m.name) { n += 1; m.name = format!("{name} {n}"); }
                // Every list goes through here: a limit per plan, if there ever is one, belongs at this point.
                let _ = self.store.save_addon(&url, &m);
                self.reload_addons();
                self.say(s.get_addon_added());
                self.show_addons();
                if self.page() == Page::Tv { self.load_live(Some(&url)) }
            }
            Err(e) => { note!("list: {e}"); self.say(s.get_addon_bad()) }
        }
    }
    fn toggle_addon(&self, i: usize) {
        {
            let mut st = self.st.borrow_mut();
            let n = st.addons.len();
            if i < n { let a = &mut st.addons[i]; a.enabled = !a.enabled; let _ = self.store.enable_addon(&a.url, a.enabled); }
            else if let Some(p) = st.plugins.get_mut(i - n) { p.enabled = !p.enabled }
        }
        self.save_plugins();
        self.show_addons();
    }
    pub fn remove_addon(&self, i: usize) {
        {
            let mut st = self.st.borrow_mut();
            let n = st.addons.len();
            if i < n { let a = st.addons.remove(i); let _ = self.store.remove_addon(&a.url); if m3u::is_list(&a.url) { self.addon.lists.forget(&a.url) } } else if i - n < st.plugins.len() { st.plugins.remove(i - n); }
        }
        self.save_plugins();
        self.show_addons();
    }

    // ---- Profiles ----
    /// Loads the settings of the active profile.
    pub fn load_profile(self: &Rc<Self>) {
        let profile = self.st.borrow().profile;
        let kids = self.store.profiles().is_ok_and(|p| p.iter().any(|p| p.id == profile && p.kids));
        self.ui.global::<Ui>().set_kids(kids);
        {
            let mut st = self.st.borrow_mut();
            st.kids = kids;
            // Nothing the previous profile was watching passes to this one.
            st.home_epoch += 1;
            st.search_epoch += 1;
            st.home_slots.clear();
            st.home.set(vec![]);
            st.search.set(vec![]);
        }
        self.ui.global::<Catalog>().set_query("".into());
        self.st.borrow_mut().settings = self.settings_of(profile);
        self.apply_settings();
        let c = self.ui.global::<Catalog>();
        c.set_home_row(0);
        c.set_home_col(0);
        c.set_lead(true);
        c.set_lead_count(0);
        c.set_hero(Image::default());
        c.set_hero_id("".into());
        c.set_hero_title("".into());
        c.set_hero_text("".into());
        c.set_hero_year("".into());
        c.set_hero_rating("".into());
        *self.leads.borrow_mut() = Leads::default();
    }

    // ---- Settings ----
    /// A newly created profile starts with the first one's languages.
    fn settings_of(&self, profile: i64) -> Settings {
        let saved = |p| self.store.setting::<Settings>(p, "settings").ok().flatten();
        saved(profile).unwrap_or_else(|| match saved(1).or_else(|| self.store.main().setting(1, "settings").ok().flatten()) {
            Some(m) => Settings { language: m.language, audio: m.audio, audio2: m.audio2, subtitles: m.subtitles, subtitles2: m.subtitles2, ..Default::default() },
            None => Settings::default(),
        })
    }
    pub fn save_settings(&self) { let st = self.st.borrow(); let _ = self.store.set_setting(st.profile, "settings", &st.settings); }
    /// Settings changed from another device.
    pub fn reload_settings(&self) {
        let profile = self.st.borrow().profile;
        self.st.borrow_mut().settings = self.settings_of(profile);
        self.apply_settings();
    }
    pub fn apply_settings(&self) {
        let s = self.st.borrow().settings.clone();
        // The original text is in English: it needs no translation.
        let _ = slint::select_bundled_translation(if s.language == "en" { "" } else { &s.language });
        self.ui.global::<Theme>().set_oled(s.oled);
        self.ui.global::<Theme>().set_contrast(s.contrast);
        // The cover carries the background colour inside.
        if self.ui.global::<Catalog>().get_shaded() { self.ui.global::<Catalog>().set_hero_id("".into()) }
        self.apply_zoom();
        self.ui.global::<Playback>().set_volume(s.volume);
        self.apply_look(&s.look());
        self.apply_night();
        for (k, v) in [("volume", s.volume.to_string()), ("sub-border-style", if s.subtitle_box { "opaque-box" } else { "outline-and-shadow" }.into()), ("sub-back-color", if s.subtitle_box { "#B0000000" } else { "#00000000" }.into())] {
            if let Err(e) = self.player.set(k, &v) { note!("{k}: {e}") }
        }
    }
    pub fn apply_look(&self, l: &settings::Look) {
        let of = |all: &[(&str, &str); 4], code: &str| all.iter().find(|f| f.0 == code).unwrap_or(&all[0]).1.to_string();
        self.sub_place.set(l.place);
        for (k, v) in [("sub-scale", format!("{:.2}", l.scale as f32 / 100.0)), ("sub-color", l.color.clone()), ("sub-font", of(&settings::FONTS, &l.font)), ("sub-outline-size", of(&settings::BORDERS, &l.border)), ("sub-pos", l.place.to_string())] {
            // That was its name before mpv 0.39, which is what many Linux systems ship.
            if k == "sub-outline-size" && self.player.set("sub-border-size", &v).is_ok() { continue }
            if let Err(e) = self.player.set(k, &v) { note!("{k}: {e}") }
        }
    }
    /// On Android the system does it: its mpv has no sound filters.
    pub fn apply_night(&self) {
        let on = self.st.borrow().settings.night;
        if cfg!(target_os = "android") { crate::device::night(on); return }
        // Raises voices, brings quiet and loud closer and sets a ceiling.
        let filter = "lavfi=[equalizer=f=2600:t=q:w=0.9:g=3,acompressor=threshold=0.05:ratio=6:attack=10:release=300:makeup=4:knee=6,alimiter=limit=0.7:level=0]";
        if let Err(e) = self.player.set("af", if on { filter } else { "" }) { note!("night mode: {e}") }
    }
    /// Enlarges the whole interface. The screen's scale may change when moved to another monitor: it is checked on every draw.
    pub fn apply_zoom(&self) {
        let w = self.ui.window();
        let (applied, base) = self.zoom.get();
        let now = w.scale_factor();
        let base = if (now - applied * base).abs() < 0.001 { base } else { now };
        let zoom = self.st.borrow().settings.zoom.clamp(100, *settings::zooms().last().unwrap_or(&100)) as f32 / 100.0;
        self.ui.global::<Ui>().set_zoom(zoom);
        let zoom = zoom * self.tv_fit(base);
        self.zoom.set((zoom, base));
        if (now - base * zoom).abs() < 0.001 { return }
        let size = w.size();
        w.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: base * zoom });
        w.dispatch_event(slint::platform::WindowEvent::Resized { size: size.to_logical(base * zoom) });
    }
    /// TVs claim to be 540 points high, and the desktop screens are designed for more.
    fn tv_fit(&self, base: f32) -> f32 {
        let tall = self.ui.window().size().height as f32 / base;
        if cfg!(target_os = "android") && !crate::device::touch() && tall > 100.0 { (tall / TV_TALL).min(1.0) } else { 1.0 }
    }
    /// False if the system has changed the scale on its own, or the size on a TV.
    pub fn zoom_held(&self) -> bool {
        let ((z, b), user) = (self.zoom.get(), self.ui.global::<Ui>().get_zoom());
        (self.ui.window().scale_factor() - z * b).abs() < 0.001 && (z - user * self.tv_fit(b)).abs() < 0.001
    }
    pub fn lang_name(&self, l: Lang) -> SharedString {
        let s = self.ui.global::<Str>();
        match l {
            Lang::Castellano => s.get_castellano(), Lang::Latino => s.get_latino(), Lang::EspanolSinConfirmar => s.get_spanish_unknown(), Lang::English => s.get_english(),
            Lang::Portuguese => s.get_portuguese(), Lang::Brazilian => s.get_brazilian(), Lang::French => s.get_french(), Lang::Italian => s.get_italian(),
            Lang::German => s.get_german(), Lang::Japanese => s.get_japanese(), l => l.name().into(),
        }
    }
    pub fn resolution_name(r: lumbra_core::release::Resolution) -> &'static str {
        use lumbra_core::release::Resolution::*;
        match r { Unknown => "—", Sd => "SD", P720 => "720p", P1080 => "1080p", P1440 => "1440p", P2160 => "4K" }
    }
    pub fn color_name(&self, c: &str) -> SharedString {
        let t = self.ui.global::<Str>();
        match settings::COLORS.iter().position(|x| *x == c) { Some(1) => t.get_yellow(), Some(2) => t.get_blue(), Some(3) => t.get_grey(), _ => t.get_white() }
    }
    pub fn font_name(&self, code: &str) -> SharedString {
        let t = self.ui.global::<Str>();
        match code { "serif" => t.get_font_serif(), "mono" => t.get_font_mono(), "hand" => t.get_font_hand(), _ => t.get_font_normal() }
    }
    pub fn border_name(&self, code: &str) -> SharedString {
        let t = self.ui.global::<Str>();
        match code { "thin" => t.get_border_thin(), "thick" => t.get_border_thick(), "none" => t.get_border_none(), _ => t.get_font_normal() }
    }
    pub fn show_settings(&self) {
        self.show_user();
        let t = self.ui.global::<Str>();
        let s = self.st.borrow().settings.clone();
        let yes = |b: bool| if b { t.get_yes() } else { t.get_no() };
        let lang = |l: Option<Lang>, none: SharedString| l.map_or(none, |l| self.lang_name(l));
        let mut keys = Vec::new();
        let mut rows = Vec::new();
        let mut add = |k: Key, label: SharedString, help: SharedString, value: SharedString, kind: i32| {
            // They depend on programs or windows that do not exist on Android.
            // The voice engine is for Windows, and without an installer nothing can notify with Lumbra closed.
            if !cfg!(any(windows, target_os = "android")) && matches!(k, Key::Voice | Key::Notices) { return }
            if cfg!(target_os = "android") && matches!(k, Key::Folder | Key::Voice | Key::External | Key::Backup | Key::Restore) { return }
            keys.push(k);
            rows.push(SettingRow { label, help, value, kind, secret: matches!(k, Key::Debrid(_) | Key::Deepl | Key::TraktSecret) });
        };
        let no = SharedString::default;
        let (confirm, newer, code, progress, profile) = { let st = self.st.borrow(); (st.confirm, st.update.as_ref().map(|u| u.version.clone()), st.trakt_code.clone(), st.voice_progress, st.profile) };
        let ask = |k: Key, v: SharedString| if confirm == Some(k) { t.get_sure() } else { v };
        let state = |n: &str| if settings::secret(n).is_some() { t.get_saved() } else { t.get_not_set() };
        add(Key::Group, t.get_group_general(), no(), no(), 2);
        add(Key::Language, t.get_set_language(), no(), settings::LANGUAGES.iter().find(|l| l.0 == s.language).map_or("", |l| l.1).into(), 0);
        add(Key::Oled, t.get_set_oled(), no(), yes(s.oled), 0);
        add(Key::Zoom, t.get_set_zoom(), no(), format!("{} %", s.zoom).into(), 0);
        add(Key::Contrast, t.get_set_contrast(), no(), yes(s.contrast), 0);
        add(Key::Rows, t.get_set_rows(), t.get_set_rows_help(), no(), 3);
        add(Key::Update, t.get_set_update(), no(), newer.map_or(env!("CARGO_PKG_VERSION").into(), |v| format!("{} → {v}", env!("CARGO_PKG_VERSION")).into()), 3);
        add(Key::Notices, t.get_set_notices(), t.get_set_notices_help(), yes(crate::notices::enabled(self.store.main())), 0);
        add(Key::Folder, t.get_set_folder(), self.download_folder().into(), no(), 3);
        if cfg!(target_os = "android") { add(Key::Wifi, t.get_set_wifi(), no(), yes(self.device_flag(crate::offline::WIFI)), 0) }
        add(Key::Clean, t.get_set_clean(), t.get_set_clean_help(), yes(self.device_flag(crate::offline::CLEAN)), 0);
        add(Key::Guide, t.get_set_guide(), no(), no(), 3);
        add(Key::Report, t.get_set_report(), t.get_set_report_help(), no(), 3);
        add(Key::Legal, t.get_set_legal(), no(), no(), 3);
        if settings::DONATE.is_some() { add(Key::Donate, t.get_donate(), t.get_donate_help(), no(), 3) }
        if crate::cloud::server().is_some() {
            add(Key::Room, t.get_room(), t.get_room_help(), no(), 3);
            add(Key::Group, t.get_group_account(), no(), no(), 2);
            if self.has_account() {
                add(Key::Account, t.get_set_sync(), self.store.account().email.into(), self.account_status(), 3);
                if let Some(p) = self.plan_status() { add(Key::Plan, t.get_plan(), t.get_plan_help().replace("{}", crate::cloud::SITE).into(), p, 3) }
                add(Key::Password, t.get_set_password(), no(), no(), 3);
                add(Key::Logout, t.get_set_logout(), t.get_set_logout_help(), ask(Key::Logout, no()), 3);
                add(Key::Delete, t.get_set_delete(), t.get_set_delete_help(), no(), 3);
            } else { add(Key::Account, t.get_set_account(), t.get_set_account_help(), no(), 3) }
        }
        add(Key::Group, t.get_group_sources(), no(), no(), 2);
        add(Key::AutoSource, t.get_set_auto(), t.get_set_auto_help(), yes(s.auto_source), 0);
        add(Key::Audio, t.get_set_audio(), no(), lang(s.audio, t.get_any()), 0);
        add(Key::Audio2, t.get_set_audio2(), no(), lang(s.audio2, t.get_none()), 0);
        add(Key::Only, t.get_set_only(), t.get_set_only_help(), yes(s.sources.only_preferred), 0);
        add(Key::MaxResolution, t.get_set_max(), no(), Self::resolution_name(s.sources.max_resolution).into(), 0);
        add(Key::MaxSize, t.get_set_size(), no(), s.sources.max_size.map_or(t.get_any(), |b| format!("{} GB", b >> 30).into()), 0);
        add(Key::Cached, t.get_set_cached(), no(), yes(s.sources.only_cached), 0);
        add(Key::Cam, t.get_set_cam(), no(), yes(s.sources.allow_cam), 0);
        // Only useful to those who watch things in Spanish.
        let spanish = [s.audio, s.audio2].iter().any(|l| matches!(l, Some(Lang::Castellano | Lang::Latino)));
        if spanish || progress.is_some() { add(Key::Voice, t.get_set_voice(), t.get_set_voice_help(), ask(Key::Voice, progress.map_or(if voice::installed(&crate::account::voice_dir()) { t.get_installed() } else { t.get_no() }, |p| format!("{p} %").into())), 3) }
        add(Key::Group, t.get_group_player(), no(), no(), 2);
        add(Key::Subtitles, t.get_set_subs(), t.get_set_subs_help(), lang(s.subtitles, t.get_none()), 0);
        add(Key::Subtitles2, t.get_set_subs2(), t.get_set_subs2_help(), lang(s.subtitles2, t.get_none()), 0);
        add(Key::SubtitleSize, t.get_set_sub_size(), no(), format!("{} %", s.subtitle_scale).into(), 0);
        add(Key::SubtitleBox, t.get_set_sub_box(), no(), yes(s.subtitle_box), 0);
        add(Key::SubtitleColor, t.get_set_sub_color(), no(), self.color_name(&s.subtitle_color), 0);
        add(Key::SubtitleFont, t.get_sub_font(), no(), self.font_name(&s.subtitle_font), 0);
        add(Key::SubtitleBorder, t.get_sub_border(), no(), self.border_name(&s.subtitle_border), 0);
        add(Key::SubtitlePlace, t.get_sub_place(), no(), format!("{} %", 100 - s.subtitle_place).into(), 0);
        add(Key::Night, t.get_night(), t.get_night_help(), yes(s.night), 0);
        if cfg!(any(windows, target_os = "android")) { add(Key::Rate, t.get_set_rate(), if cfg!(target_os = "android") { t.get_set_rate_help() } else { t.get_set_rate_full() }, yes(s.match_rate), 0) }
        add(Key::Skip, t.get_set_skip(), t.get_set_skip_help(), match s.skip { settings::Skip::Off => t.get_no(), settings::Skip::Ask => t.get_skip_ask(), settings::Skip::Auto => t.get_skip_auto() }, 0);
        add(Key::AutoNext, t.get_set_next(), no(), yes(s.auto_next), 0);
        add(Key::External, t.get_set_external(), t.get_set_external_help(), if s.external_player.is_empty() { t.get_no() } else { s.external_player.as_str().into() }, 1);
        add(Key::Group, t.get_group_debrid(), no(), no(), 2);
        for d in Service::ALL { add(Key::Debrid(d), d.name().into(), t.get_set_key_help(), state(settings::secret_name(d)), 1) }
        add(Key::Group, t.get_group_other(), no(), no(), 2);
        add(Key::Deepl, t.get_set_deepl(), t.get_set_deepl_help(), state("deepl"), 1);
        add(Key::Import, t.get_set_import(), t.get_set_import_help(), no(), 3);
        add(Key::Group, "Trakt".into(), no(), no(), 2);
        add(Key::TraktId, t.get_set_trakt_id(), t.get_set_trakt_help(), state("trakt-id"), 1);
        add(Key::TraktSecret, t.get_set_trakt_secret(), no(), state("trakt-secret"), 1);
        add(Key::Trakt, t.get_set_trakt(), t.get_set_trakt_use(), ask(Key::Trakt, code.map_or(if settings::secret(&crate::account::token_name(profile)).is_some() { t.get_connected() } else { t.get_connect() }, Into::into)), 3);
        add(Key::Group, t.get_group_devices(), no(), no(), 2);
        if !self.touch() {
            add(Key::Obey, t.get_set_obey(), t.get_set_obey_help(), no(), 3);
            let n = self.remotes();
            if n > 0 { add(Key::Disown, t.get_set_disown(), no(), ask(Key::Disown, n.to_string().into()), 3) }
        }
        add(Key::Command, t.get_set_command(), t.get_set_command_help(), no(), 3);
        add(Key::Group, t.get_group_backup(), no(), no(), 2);
        add(Key::Give, t.get_set_give(), t.get_set_give_help(), no(), 3);
        add(Key::Take, t.get_set_take(), t.get_set_take_help(), no(), 3);
        add(Key::Backup, t.get_set_backup(), t.get_set_backup_help(), no(), 3);
        add(Key::Restore, t.get_set_restore(), t.get_set_restore_help(), ask(Key::Restore, no()), 3);
        self.st.borrow_mut().keys = keys;
        self.ui.global::<Config>().set_settings(model(rows));
    }
    /// Name of the value of a setting with several options.
    fn setting_value(&self, k: Key, s: &Settings) -> SharedString {
        let t = self.ui.global::<Str>();
        let lang = |l: Option<Lang>, none: SharedString| l.map_or(none, |l| self.lang_name(l));
        match k {
            Key::Language => settings::LANGUAGES.iter().find(|l| l.0 == s.language).map_or("", |l| l.1).into(),
            Key::Audio => lang(s.audio, t.get_any()),
            Key::Audio2 => lang(s.audio2, t.get_none()),
            Key::Subtitles => lang(s.subtitles, t.get_none()),
            Key::Subtitles2 => lang(s.subtitles2, t.get_none()),
            Key::MaxResolution => Self::resolution_name(s.sources.max_resolution).into(),
            Key::MaxSize => s.sources.max_size.map_or(t.get_any(), |b| format!("{} GB", b >> 30).into()),
            Key::SubtitleSize => format!("{} %", s.subtitle_scale).into(),
            Key::Zoom => format!("{} %", s.zoom).into(),
            Key::SubtitleColor => self.color_name(&s.subtitle_color),
            Key::SubtitleFont => self.font_name(&s.subtitle_font),
            Key::SubtitleBorder => self.border_name(&s.subtitle_border),
            Key::SubtitlePlace => format!("{} %", 100 - s.subtitle_place).into(),
            Key::Skip => match s.skip { settings::Skip::Off => t.get_no(), settings::Skip::Ask => t.get_skip_ask(), settings::Skip::Auto => t.get_skip_auto() },
            _ => SharedString::default(),
        }
    }
    /// All the options of a setting, from the first until it repeats.
    fn setting_options(&self, k: Key) -> Vec<(SharedString, Settings)> {
        let mut s = self.st.borrow().settings.clone();
        let mut all: Vec<(SharedString, Settings)> = Vec::new();
        turn(k, &mut s, settings::FIRST);
        loop {
            let name = self.setting_value(k, &s);
            if name.is_empty() || all.iter().any(|a| a.0 == name) { return all }
            all.push((name, s.clone()));
            turn(k, &mut s, 1);
        }
    }
    /// With touch it is chosen from a list; what is just yes or no changes when tapped.
    fn show_options(self: &Rc<Self>, i: usize) {
        let Some(key) = self.st.borrow().keys.get(i).copied() else { return };
        let all = self.setting_options(key);
        if all.is_empty() { self.change_setting(i, 1); return }
        let now = self.setting_value(key, &self.st.borrow().settings);
        let at = all.iter().position(|a| a.0 == now);
        self.st.borrow_mut().choosing = Some(key);
        let g = self.ui.global::<Browse>();
        g.set_options(model(all.into_iter().map(|a| a.0).collect()));
        g.set_current(at.map_or(-1, |i| i as i32));
        g.set_open(true);
    }
    pub fn choose_setting(self: &Rc<Self>, key: Key, i: usize) {
        if let Some((_, s)) = self.setting_options(key).into_iter().nth(i) { self.st.borrow_mut().settings = s }
        self.save_settings();
        self.apply_settings();
        self.show_settings();
    }

    // ---- Menu of a poster ----
    fn hold_card(&self, page: Page, row: i32, col: i32) {
        let (card, image) = {
            let mut st = self.st.borrow_mut();
            let Some(s) = Self::shelf(&mut st, page) else { return };
            // A saga cannot be saved or marked.
            let Some(c) = s.card(row, col).cloned().filter(|c| c.kind != crate::sagas::KIND) else { return };
            (c, s.image(row, col))
        };
        let profile = self.st.borrow().profile;
        let t = self.ui.global::<Str>();
        let act = |id: &str, name, active| Action { id: id.into(), name, active };
        let mut v = vec![act("open", t.get_open_card(), false)];
        // The whole film, or the next episode if the series is being followed.
        if card.kind == "movie" {
            let seen = self.store.progress(profile, &card.id).ok().flatten().is_some_and(|p| p.watched);
            v.push(act("seen", if seen { t.get_unmark() } else { t.get_mark_watched() }, seen));
        } else if card.video.is_some() { v.push(act("seen", t.get_episode_seen(), false)) }
        if card.file.is_some() { v.push(act("fix", t.get_not_this(), false)) }
        let kept = self.store.in_library(profile, &card.id).unwrap_or(false);
        v.push(act("keep", if kept { t.get_unkeep() } else { t.get_keep() }, kept));
        if card.id.starts_with("tt") {
            let vote = self.store.vote(profile, &card.id);
            v.push(act("like", t.get_like(), vote == Some(true)));
            v.push(act("dislike", t.get_dislike(), vote == Some(false)));
        }
        if card.list.is_some() { v.push(act("unlist", t.get_unlist(), true)) }
        if card.video.is_some() { v.push(act("forget", t.get_forget(), true)) }
        let g = self.ui.global::<CardMenu>();
        g.set_title(card.name.as_str().into());
        g.set_image(image);
        g.set_actions(model(v));
        self.st.borrow_mut().held = Some((page, card));
        g.set_open(true);
    }
    fn pick_card(self: &Rc<Self>, id: &str) {
        self.ui.global::<CardMenu>().set_open(false);
        if id == "bell" { self.answer_bell(); return }
        if id == "close" { return }
        let Some((page, c)) = self.st.borrow_mut().held.take() else { return };
        if id == "open" { self.open_item(c); return }
        if id == "fix" { self.open_fix(&c); return }
        if matches!(id, "like" | "dislike") { self.set_vote(&c.id, &c.kind, &c.name, id == "like"); if page == Page::Home { self.load_home() } return }
        let profile = self.st.borrow().profile;
        let item = LibraryItem { id: c.id.clone(), kind: c.kind.clone(), name: c.name.clone(), poster: c.poster.clone() };
        let r = match id {
            "seen" => {
                let video = if c.kind == "movie" { c.id.clone() } else { c.video.clone().unwrap_or_default() };
                let seen = self.store.progress(profile, &video).ok().flatten().is_some_and(|p| p.watched);
                self.store.mark_watched(profile, &[Progress { video, meta: c.id, kind: c.kind, name: c.name, poster: c.poster, position: 0.0, duration: 0.0, watched: !seen }], !seen)
            }
            "keep" => self.store.toggle_library(profile, &item).map(drop),
            "unlist" => c.list.map_or(Ok(()), |l| self.store.toggle_list(profile, l, &item)),
            _ => self.store.forget_progress(profile, &c.id),
        };
        if let Err(e) = r { self.say(e.to_string().into()) }
        match page { Page::Home => self.load_home(), Page::Library => self.load_library(), _ => {} }
        if id == "seen" { self.sync_trakt(false) }
    }
    fn change_setting(self: &Rc<Self>, i: usize, by: i32) {
        let Some(key) = self.st.borrow().keys.get(i).copied() else { return };
        if matches!(key, Key::Folder | Key::Legal | Key::Donate | Key::Rows | Key::Update | Key::Voice | Key::Backup | Key::Restore | Key::Give | Key::Take | Key::Obey | Key::Disown | Key::Command | Key::Import | Key::Guide | Key::Report | Key::Trakt | Key::Account | Key::Password | Key::Logout | Key::Delete | Key::Wifi | Key::Clean | Key::Notices | Key::Room) { self.action(key); return }
        self.st.borrow_mut().confirm = None;
        if !turn(key, &mut self.st.borrow_mut().settings, by) { return }
        self.save_settings();
        self.apply_settings();
        self.show_settings();
    }
    fn set_text(self: &Rc<Self>, i: usize, text: &str) {
        let Some(key) = self.st.borrow().keys.get(i).copied() else { return };
        let text = text.to_string();
        match key {
            Key::External => { self.st.borrow_mut().settings.external_player = text.trim_matches('"').into(); self.save_settings(); self.show_settings() }
            Key::TraktId | Key::TraktSecret => {
                if !self.save_secret(if key == Key::TraktId { "trakt-id" } else { "trakt-secret" }, &text) { self.say(self.ui.global::<Str>().get_key_unsaved()) }
                self.show_settings();
            }
            Key::Deepl => { if !self.save_secret("deepl", &text) { self.say(self.ui.global::<Str>().get_key_unsaved()) } self.show_settings() }
            Key::Debrid(d) if text.is_empty() => { self.save_secret(settings::secret_name(d), ""); self.show_settings() }
            Key::Debrid(d) => {
                // The key is only stored if the service accepts it.
                let (client, k) = (self.http.clone(), text.clone());
                self.task(async move { debrid::Client::new(client, d, &k).check_key().await }, move |a, r| {
                    let s = a.ui.global::<Str>();
                    a.say(match r {
                        Ok(()) => if a.save_secret(settings::secret_name(d), &text) { s.get_key_ok() } else { s.get_key_unsaved() },
                        Err(Error::Unauthorized) => s.get_key_bad(),
                        Err(e) => e.to_string().into(),
                    });
                    a.show_settings();
                });
            }
            _ => {}
        }
    }
}

/// Moves a setting to its next or previous option. False if it is not one with options.
fn turn(key: Key, s: &mut Settings, by: i32) -> bool {
    let codes = settings::LANGUAGES.map(|l| l.0.to_string());
    match key {
        Key::Language => s.language = cycle(&codes, &s.language, by),
        Key::Oled => s.oled = !s.oled,
        Key::Contrast => s.contrast = !s.contrast,
        Key::Zoom => s.zoom = cycle(settings::zooms(), &s.zoom, by),
        Key::Audio => s.audio = cycle(&settings::audio(&s.language), &s.audio, by),
        Key::Audio2 => s.audio2 = cycle(&settings::audio(&s.language), &s.audio2, by),
        Key::Only => s.sources.only_preferred = !s.sources.only_preferred,
        Key::MaxResolution => s.sources.max_resolution = cycle(&settings::RESOLUTIONS, &s.sources.max_resolution, by),
        Key::MaxSize => s.sources.max_size = cycle(&settings::SIZES, &s.sources.max_size, by),
        Key::Cached => s.sources.only_cached = !s.sources.only_cached,
        Key::Cam => s.sources.allow_cam = !s.sources.allow_cam,
        Key::Subtitles => s.subtitles = cycle(&settings::audio(&s.language), &s.subtitles, by),
        Key::Subtitles2 => s.subtitles2 = cycle(&settings::audio(&s.language), &s.subtitles2, by),
        Key::Rate => s.match_rate = !s.match_rate,
        Key::SubtitleSize => s.subtitle_scale = cycle(&[60, 80, 100, 120, 140, 170, 200], &s.subtitle_scale, by),
        Key::SubtitleBox => s.subtitle_box = !s.subtitle_box,
        Key::SubtitleFont => s.subtitle_font = cycle(&settings::FONTS.map(|f| f.0.to_string()), &s.subtitle_font, by),
        Key::SubtitleBorder => s.subtitle_border = cycle(&settings::BORDERS.map(|f| f.0.to_string()), &s.subtitle_border, by),
        Key::SubtitlePlace => s.subtitle_place = cycle(&settings::PLACES, &s.subtitle_place, by),
        Key::Night => s.night = !s.night,
        Key::AutoNext => s.auto_next = !s.auto_next,
        Key::AutoSource => s.auto_source = !s.auto_source,
        Key::SubtitleColor => s.subtitle_color = cycle(&settings::COLORS.map(String::from), &s.subtitle_color, by),
        Key::Skip => s.skip = cycle(&[settings::Skip::Off, settings::Skip::Ask, settings::Skip::Auto], &s.skip, by),
        _ => return false,
    }
    true
}

/// Large background image. A channel's logo is no good: it would look huge and blurry.
fn backdrop(background: &Option<String>, poster: &Option<String>) -> Option<String> { background.clone().or_else(|| poster.clone().filter(|p| !p.ends_with(m3u::LOGO))) }
/// Type and id of the title: its own or, in one of the user's files, the one it contains.
pub fn work(m: &Meta) -> (String, String) { m.twin.clone().unwrap_or_else(|| (m.kind.clone(), m.id.clone())) }
/// A single file of the user's: it has a video, but no episodes to choose from.
pub fn single(m: &Meta) -> bool { m.twin.is_some() && m.videos.len() == 1 }
pub fn from_meta(m: &Meta) -> Card {
    Card { twin: m.twin.clone(), file: m.file.clone(), id: m.id.clone(), kind: m.kind.clone(), name: m.name.clone(), year: m.release_info.clone().unwrap_or_default(), poster: m.poster.clone(), background: m.background.clone(), description: m.description.clone().unwrap_or_default(), rating: m.imdb_rating.clone().unwrap_or_default(), ..Default::default() }
}
/// Videos of all the files of a series. Those no longer there are skipped.
async fn joined(http: &addon::Client, kind: &str, parts: Vec<(Vec<String>, lumbra_core::files::Part)>, about: &[String], work: &(String, String)) -> Vec<addon::Video> {
    use futures_util::StreamExt;
    let known = async { for u in about { if let Ok(m) = http.meta(u, &work.0, &work.1).await { return m.videos } } vec![] };
    let found = futures_util::stream::iter(parts).map(|(urls, p)| async move {
        // An add-on without details uses the file's id as the video's.
        if urls.is_empty() { let v = addon::Video { id: p.id.clone(), ..Default::default() }; return Some((p, vec![v])) }
        for u in &urls { if let Ok(m) = http.meta(u, kind, &p.id).await { let v = if m.videos.is_empty() { vec![addon::Video { id: p.id.clone(), ..Default::default() }] } else { m.videos }; return Some((p, v)) } }
        None
    }).buffered(6).filter_map(|x| async { x }).collect::<Vec<_>>();
    let (known, found) = tokio::join!(known, found);
    lumbra_core::files::episodes(found, &known)
}
pub fn from_progress(p: &Progress) -> Card {
    let done = if p.watched || p.duration <= 0.0 { 0.0 } else { (p.position / p.duration) as f32 };
    Card { id: p.meta.clone(), kind: p.kind.clone(), name: p.name.clone(), poster: p.poster.clone(), progress: done, video: Some(p.video.clone()), ..Default::default() }
}

/// Next episode: the one half watched, the one after the last watched or the first.
pub fn default_episode(store: &Store, profile: i64, m: &Meta) -> Option<usize> {
    if m.videos.is_empty() || m.kind == "movie" { return None }
    let done = |i: &usize| store.progress(profile, &m.videos[*i].id).ok().flatten();
    let last = (0..m.videos.len()).rev().find(|i| done(i).is_some());
    Some(match last {
        Some(i) if done(&i).is_some_and(|p| p.watched) && i + 1 < m.videos.len() => i + 1,
        Some(i) => i,
        None => m.videos.iter().position(|v| v.season.unwrap_or(0) > 0).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_folders_keep_their_files() {
        let dir = std::env::temp_dir().join(format!("lumbra-nombres-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("voz/motor/Release")).unwrap();
        std::fs::write(dir.join("voz/motor/Release/whisper-cli.exe"), "x").unwrap();
        std::fs::write(dir.join("voz/modelo.bin"), "x").unwrap();
        english_names(&dir);
        english_names(&dir);
        assert!(dir.join("voice/engine/Release/whisper-cli.exe").is_file() && dir.join("voice/model.bin").is_file() && !dir.join("voz").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn next_episode() {
        let s = Store::in_memory().unwrap();
        let v = |id: &str, season| addon::Video { id: id.into(), season: Some(season), ..Default::default() };
        let m = Meta { id: "a".into(), kind: "series".into(), videos: vec![v("a1", 1), v("a2", 1), v("a3", 2), v("s", 0)], ..Default::default() };
        let mark = |id: &str, position| s.save_progress(1, &Progress { video: id.into(), meta: "a".into(), kind: "series".into(), name: "".into(), poster: None, position, duration: 100.0, watched: false }).unwrap();
        assert_eq!(default_episode(&s, 1, &m), Some(0));
        mark("a1", 99.0);
        assert_eq!(default_episode(&s, 1, &m), Some(1));
        mark("a2", 40.0);
        assert_eq!(default_episode(&s, 1, &m), Some(1));
        mark("a2", 100.0);
        assert_eq!(default_episode(&s, 1, &m), Some(2));
        assert_eq!(default_episode(&s, 2, &m), Some(0));
        assert_eq!(default_episode(&s, 1, &Meta { kind: "movie".into(), ..Default::default() }), None);
    }
}
