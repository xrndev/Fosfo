//! Tests the variant recognition: cargo run --example voice -- <folder> <wav>...
use lumbra_core::{http, voice};
#[tokio::main]
async fn main() {
    let mut a = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(a.next().expect("folder"));
    if !voice::installed(&dir) { voice::install(&http::client().unwrap(), &dir, |_| {}).await.unwrap() }
    for f in a {
        let t = std::time::Instant::now();
        let text = voice::transcribe(&dir, f.as_ref()).await.unwrap();
        println!("{f}: {:?} in {:?}\n{}", voice::classify(&text), t.elapsed(), text.trim());
    }
}
