//! System dialogs for choosing files. Android has none yet and their settings are not shown.
use std::path::PathBuf;

#[cfg(not(target_os = "android"))]
mod ask {
    use super::PathBuf;
    pub fn save(name: &str) -> Option<PathBuf> { rfd::FileDialog::new().add_filter(crate::BRAND, &["json"]).set_file_name(name).save_file() }
    pub fn open() -> Option<PathBuf> { rfd::FileDialog::new().add_filter(crate::BRAND, &["json"]).pick_file() }
    /// IMDb or Letterboxd export, or an M3U list.
    pub fn table() -> Option<PathBuf> { rfd::FileDialog::new().add_filter("CSV, ZIP, M3U", &["csv", "zip", "m3u", "m3u8"]).pick_file() }
    pub fn folder() -> Option<PathBuf> { rfd::FileDialog::new().pick_folder() }
}
#[cfg(target_os = "android")]
mod ask {
    use super::PathBuf;
    pub fn save(_: &str) -> Option<PathBuf> { None }
    pub fn open() -> Option<PathBuf> { None }
    pub fn folder() -> Option<PathBuf> { None }
}
pub use ask::{folder, open, save};
#[cfg(not(target_os = "android"))]
pub use ask::table;
