//! Tests single plugins: `cargo run -p lumbra-core --example plugin -- [--red] file.js...`
//! Without `--red` they cannot make any request: it only checks that they load and start.
use lumbra_core::{http, plugin};

#[tokio::main]
async fn main() {
    let (flags, files): (Vec<_>, Vec<_>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let limits = plugin::Limits { requests: if flags.iter().any(|f| f == "--red") { 80 } else { 0 }, time: std::time::Duration::from_secs(20), ..Default::default() };
    let client = http::sandboxed_client().expect("client");
    let query = plugin::Query { tmdb_id: "10378".into(), series: false, season: None, episode: None };
    for f in files {
        let code = std::fs::read_to_string(&f).expect("file");
        let t = std::time::Instant::now();
        let out = match plugin::run(&client, &code, &query, limits).await { Ok(s) => format!("ok, {} sources", s.len()), Err(e) => format!("FAILED: {e}") };
        println!("{f}: {out} ({} ms)", t.elapsed().as_millis());
    }
}
