//! Rooms for watching something at the same time from different places. They only live in memory and everything arrives encrypted:
//! the server does not know what is watched or by whom, it only hands out the latest state.
use crate::{App, Fail, Ip, accounts, bearer, plans};
use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

const MAX_ROOMS: usize = 5_000;
const MAX_PEOPLE: usize = 12;
const MAX_BODY: usize = 8 << 10;
const MAX_NAME: usize = 400;
/// Less than the app waits for an answer.
const WAIT: Duration = Duration::from_secs(20);
/// Whoever does not ask within this time is gone.
const GONE: Duration = Duration::from_secs(50);

struct Person { name: String, seen: Instant }
struct Room { stamp: u64, version: u64, body: String, at: Instant, people: HashMap<String, Person>, bell: Arc<Notify> }
impl Room {
    fn changed(&mut self) { self.stamp += 1; self.bell.notify_waiters() }
    fn sweep(&mut self) { let n = self.people.len(); self.people.retain(|_, p| p.seen.elapsed() < GONE); if self.people.len() != n { self.changed() } }
}
#[derive(Default)]
pub struct Rooms(Mutex<HashMap<String, Room>>);
impl Rooms {
    fn all(&self) -> std::sync::MutexGuard<'_, HashMap<String, Room>> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn prune(&self) { self.all().retain(|_, r| { r.sweep(); !r.people.is_empty() }) }
}

#[derive(Deserialize)]
pub struct Ask {
    room: String, who: String, #[serde(default)] name: String,
    /// Stamp of the last thing the asker has: if there is nothing newer, it waits.
    #[serde(default)] seen: u64,
    #[serde(default)] body: Option<String>,
    #[serde(default)] create: bool, #[serde(default)] leave: bool,
}
#[derive(Serialize)]
pub struct Reply { stamp: u64, version: u64, body: String, /** Milliseconds since it was sent. */ age: u64, people: Vec<String> }

fn is_id(s: &str, n: usize) -> bool { s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit()) }

pub async fn room(State(app): State<App>, Ip(ip): Ip, h: HeaderMap, Json(q): Json<Ask>) -> Result<Json<Reply>, Fail> {
    if !is_id(&q.room, 64) || !is_id(&q.who, 32) || q.name.len() > MAX_NAME || q.body.as_ref().is_some_and(|b| b.len() > MAX_BODY) { return Err(Fail::Bad("datos")) }
    if !app.limits.allow(format!("sala:{ip}"), 300, Duration::from_secs(60)) { return Err(Fail::Busy) }
    // Creating a room is for Plus; joining, for anyone. Who created it is not recorded.
    if q.create && app.plans.on {
        let token = bearer(&h).filter(|t| !t.is_empty()).ok_or(Fail::Plan("plan"))?.to_string();
        app.db.run(move |c| { let id = accounts::account(c, &token)?; if plans::level(c, id)? == plans::Level::Free { Err(Fail::Plan("plan")) } else { Ok(()) } }).await?;
    }
    let end = Instant::now() + WAIT;
    let acts = q.body.is_some() || q.create || q.leave;
    let (mut body, mut first) = (q.body, true);
    loop {
        let bell = {
            let mut all = app.rooms.all();
            if q.create && first && !all.contains_key(&q.room) {
                if all.len() >= MAX_ROOMS { return Err(Fail::Full) }
                all.insert(q.room.clone(), Room { stamp: 0, version: 0, body: String::new(), at: Instant::now(), people: HashMap::new(), bell: Arc::default() });
            }
            let Some(r) = all.get_mut(&q.room) else {
                // Trying codes at random is expensive.
                if !app.limits.allow(format!("sala-mala:{ip}"), 20, Duration::from_secs(600)) { return Err(Fail::Busy) }
                return Err(Fail::Bad("sala"));
            };
            r.sweep();
            if q.leave {
                r.people.remove(&q.who);
                r.changed();
                let empty = r.people.is_empty();
                if empty { all.remove(&q.room); }
                return Ok(Json(Reply { stamp: 0, version: 0, body: String::new(), age: 0, people: vec![] }));
            }
            if let Some(p) = r.people.get_mut(&q.who) { p.seen = Instant::now() }
            else if r.people.len() >= MAX_PEOPLE { return Err(Fail::Full) }
            else { r.people.insert(q.who.clone(), Person { name: q.name.clone(), seen: Instant::now() }); r.changed() }
            if let Some(b) = body.take() { r.body = b; r.at = Instant::now(); r.version += 1; r.changed() }
            first = false;
            if acts || r.stamp != q.seen || Instant::now() >= end {
                let mut people: Vec<_> = r.people.iter().collect();
                people.sort_by_key(|p| p.0);
                return Ok(Json(Reply { stamp: r.stamp, version: r.version, body: r.body.clone(), age: r.at.elapsed().as_millis() as u64, people: people.into_iter().map(|p| p.1.name.clone()).collect() }));
            }
            // Requested before releasing the list: that way a signal arriving right now is not lost.
            r.bell.clone().notified_owned()
        };
        let _ = tokio::time::timeout_at(end.into(), bell).await;
    }
}
