//! Watching the same thing at the same time from different places. Each one uses their own sources; only what is playing, its position and whether it is paused are shared.
//!
//! The room's name and the key that encrypts everything come from the code, so the server only sees unreadable text.
use crate::{Error, Result, sync, transfer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

/// What is playing: just enough to open it on another device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Show { pub id: String, pub kind: String, pub name: String, pub poster: Option<String>, pub video: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shared { pub show: Show, pub paused: bool, pub position: f64, /** Who made the last change. */ pub by: String }
impl Shared {
    /// Where it should be by now.
    pub fn expected(&self, age: Duration) -> f64 { self.position + if self.paused { 0.0 } else { age.as_secs_f64() } }
}
#[derive(Debug, Clone, Default)]
pub struct News { pub stamp: u64, pub version: u64, pub shared: Option<Shared>, pub age: Duration, pub people: Vec<String> }
#[derive(Deserialize)]
struct Reply { stamp: u64, version: u64, body: String, age: u64, people: Vec<String> }

#[derive(Clone)]
pub struct Room { client: sync::Client, /** Account token: only needed to create the room. */ token: String, id: String, key: [u8; 32], who: String, name: String }

/// New code, of 60 bits.
pub fn code() -> Result<String> { transfer::random_code() }

impl Room {
    /// It takes long on purpose to derive the key: outside the interface thread. `Service("sala")`: there is none with that code. `Service("plan")`: creating it needs Plus.
    pub async fn enter(client: sync::Client, code: &str, name: &str, create: Option<String>) -> Result<(Self, News)> {
        let code = transfer::clean(code).ok_or(Error::Service("sala".into()))?;
        let keys = tokio::task::spawn_blocking(move || sync::keys("sala", &code)).await.map_err(|e| Error::Storage(e.to_string()))?;
        let mut who = [0; 16];
        getrandom::fill(&mut who).map_err(|e| Error::Storage(e.to_string()))?;
        let (create, token) = (create.is_some(), create.unwrap_or_default());
        let mut room = Self { client, token, id: keys.auth, key: keys.cipher, who: sync::hex(&who), name: name.chars().take(40).collect() };
        // Except when creating it, asking without a stamp answers at once: on joining there is always something new.
        let news = room.ask(json!({ "create": create })).await?;
        // The rest has no name.
        room.token.clear();
        Ok((room, news))
    }
    async fn ask(&self, mut q: Value) -> Result<News> {
        q["room"] = self.id.as_str().into();
        q["who"] = self.who.as_str().into();
        q["name"] = sync::seal(&self.key, "nombre", &self.name)?.into();
        let r: Reply = serde_json::from_slice(&self.client.ask("/v1/room", &self.token, q).await?)?;
        Ok(News {
            stamp: r.stamp, version: r.version, age: Duration::from_millis(r.age),
            shared: sync::open(&self.key, "estado", &r.body).and_then(|s| serde_json::from_str(&s).ok()),
            people: r.people.iter().filter_map(|n| sync::open(&self.key, "nombre", n)).collect(),
        })
    }
    /// What changes after `seen`; if nothing changes, it takes about twenty seconds.
    pub async fn wait(&self, seen: u64) -> Result<News> { self.ask(json!({ "seen": seen })).await }
    pub async fn send(&self, s: &Shared) -> Result<News> { self.ask(json!({ "body": sync::seal(&self.key, "estado", &serde_json::to_string(s)?)? })).await }
    pub async fn leave(&self) -> Result<()> { self.ask(json!({ "leave": true })).await.map(drop) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_the_clock() {
        let s = Shared { position: 100.0, ..Default::default() };
        assert_eq!((s.expected(Duration::from_secs(5)), Shared { paused: true, ..s }.expected(Duration::from_secs(5))), (105.0, 100.0));
        let c = code().unwrap();
        assert_eq!((c.len(), transfer::clean(&c.to_lowercase())), (14, Some(c.replace('-', ""))));
        assert!(transfer::clean("ABC").is_none());
    }
}
