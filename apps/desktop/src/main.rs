#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Lumbra for desktop.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let first = std::env::args().nth(1);
    // Called by the scheduled task, without a window.
    if first.as_deref() == Some("--avisos") { lumbra_desktop::notices::show(); return Ok(()) }
    lumbra_desktop::run(first)
}
