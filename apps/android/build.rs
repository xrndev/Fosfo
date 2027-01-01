fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // A missing function should show up when building, not when opening the app.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|o| o == "android") { println!("cargo:rustc-link-arg-cdylib=-Wl,--no-undefined") }
}
