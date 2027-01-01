//! Shows real data from the public services: cargo run -p lumbra-core --example explore
//! The catalogue is tested with `cargo test -p lumbra-core --lib catalog -- --ignored --nocapture`.
use lumbra_core::{http, news, skip};
#[tokio::main]
async fn main() {
    let c = http::client().unwrap();
    println!("{:?}", news::fetch(&c, &["tt11198330".into(), "tt9288030".into()]).await.map(|v| v.into_iter().take(3).collect::<Vec<_>>()));
    println!("{:?}", skip::fetch(&c, "tt0944947", Some(1399), 1, 1, 3600.0).await);
}
