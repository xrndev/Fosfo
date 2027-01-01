//! Notices of new episodes with Lumbra closed. On Android its own service requests them.
use lumbra_core::{http, news, store::Store};
use std::path::Path;
use crate::bells::Due;

/// On unless told otherwise: yes on phones, no on computers.
pub const FLAG: &str = "avisos";
pub fn enabled(store: &Store) -> bool { store.setting(1, FLAG).ok().flatten().unwrap_or(cfg!(target_os = "android")) }

/// Title and detail of each episode not yet announced. To be called without the app open.
pub fn pending(dir: &Path) -> Vec<(String, String)> {
    let get = || -> lumbra_core::Result<Vec<(String, String)>> {
        let store = Store::open(&dir.join("lumbra.db"))?;
        if !enabled(&store) { return Ok(vec![]) }
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| lumbra_core::Error::Storage(e.to_string()))?;
        let client = http::client()?;
        let mut all = rt.block_on(news::unseen(&store, &client))?;
        for p in crate::people::files(dir).iter().skip(1) { all.extend(rt.block_on(news::unseen(&Store::open(p)?, &client))?); }
        Ok(all)
    };
    get().unwrap_or_else(|e| { note!("reminders: {e}"); vec![] })
}

/// In tests, another name: the user's notifications are not touched.
#[cfg(all(windows, not(feature = "script")))]
const ID: &str = concat!("app.", env!("BRAND_ID"));
#[cfg(all(windows, feature = "script"))]
const ID: &str = concat!("app.", env!("BRAND_ID"), ".pruebas");
#[cfg(windows)]
const TASK: &str = concat!(env!("BRAND_NAME"), " avisos");
#[cfg(windows)]
fn quiet(program: &str, args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW.
    std::process::Command::new(program).args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}
/// Without this registration Windows does not show a program's notifications.
#[cfg(windows)]
fn register() -> bool { quiet("reg", &["add", &format!(r"HKCU\Software\Classes\AppUserModelId\{ID}"), "/v", "DisplayName", "/d", crate::BRAND, "/f"]) }
/// Windows task of the user's own that checks every six hours.
#[cfg(windows)]
pub fn schedule(on: bool) -> bool {
    if !on { return quiet("schtasks", &["/Delete", "/TN", TASK, "/F"]) }
    let Ok(exe) = std::env::current_exe() else { return false };
    register() && quiet("schtasks", &["/Create", "/TN", TASK, "/SC", "HOURLY", "/MO", "6", "/TR", &format!("\"{}\" --avisos", exe.display()), "/F"])
}
#[cfg(windows)]
pub fn show() {
    use tauri_winrt_notification::Toast;
    for (title, detail) in pending(&crate::app::data_dir()) {
        if let Err(e) = Toast::new(ID).title(&title).text1(&detail).show() { note!("notice: {e}") }
    }
    // Windows picks up the notification shortly after it is requested.
    std::thread::sleep(std::time::Duration::from_secs(1));
}
#[cfg(not(windows))]
pub fn schedule(_on: bool) -> bool { false }
#[cfg(not(windows))]
pub fn show() {}

/// Leaves the programme reminders in Windows, replacing any there were. The system gives them even if the app is closed.
#[cfg(windows)]
pub fn plan(all: &[Due]) {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::DateTime;
    use windows::UI::Notifications::{ScheduledToastNotification, ToastNotificationManager};
    let put = || -> windows::core::Result<()> {
        let n = ToastNotificationManager::CreateToastNotifierWithId(&ID.into())?;
        // Anyone who has never used reminders has nothing recorded and Windows answers with an error.
        if let Ok(old) = n.GetScheduledToastNotifications() { for t in old { n.RemoveFromSchedule(&t)? } }
        for d in all {
            let xml = XmlDocument::new()?;
            xml.LoadXml(&toast(&d.title, &d.text).into())?;
            // Windows counts in tenths of a microsecond since 1601.
            n.AddToSchedule(&ScheduledToastNotification::CreateScheduledToastNotification(&xml, DateTime { UniversalTime: (d.at + 11_644_473_600) * 10_000_000 })?)?;
        }
        Ok(())
    };
    if !all.is_empty() && !register() { note!("notices: Windows does not allow registering them") }
    if let Err(e) = put() && !all.is_empty() { note!("reminders: {e}") }
}
#[cfg(windows)]
fn toast(title: &str, text: &str) -> String {
    let safe = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;");
    format!("<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>", safe(title), safe(text))
}
#[cfg(target_os = "android")]
pub fn plan(all: &[Due]) {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    crate::device::bells(&all.iter().map(|d| format!("{}\t{}\t{}\t{}", d.at * 1000, clean(&d.title), clean(&d.text), d.line)).collect::<Vec<_>>().join("\n"));
}
#[cfg(not(any(windows, target_os = "android")))]
pub fn plan(_all: &[Due]) {}
