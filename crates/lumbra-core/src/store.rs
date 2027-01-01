//! Local data in SQLite: settings, add-ons, plugins, library, progress and cache.
use crate::Result;
use rusqlite::{Connection, OptionalExtension, params, types::ValueRef};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// Changes to the database, in order. Published ones are not touched: each new change is added at the end.
/// From the fifth one on, `sync` records what has changed and when; `sync_quiet` with a row stops it from being recorded.
const MIGRATIONS: [&str; 8] = ["
CREATE TABLE profile(id INTEGER PRIMARY KEY, name TEXT NOT NULL, color INTEGER NOT NULL DEFAULT 0);
INSERT INTO profile(id, name) VALUES (1, '');
CREATE TABLE setting(profile INTEGER NOT NULL REFERENCES profile ON DELETE CASCADE, key TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY(profile, key)) WITHOUT ROWID;
CREATE TABLE addon(url TEXT PRIMARY KEY, manifest TEXT NOT NULL, position INTEGER NOT NULL, enabled INTEGER NOT NULL DEFAULT 1);
CREATE TABLE library(profile INTEGER NOT NULL REFERENCES profile ON DELETE CASCADE, id TEXT NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL, poster TEXT, added INTEGER NOT NULL, PRIMARY KEY(profile, id)) WITHOUT ROWID;
CREATE TABLE progress(profile INTEGER NOT NULL REFERENCES profile ON DELETE CASCADE, video TEXT NOT NULL, meta TEXT NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL, poster TEXT,
  position REAL NOT NULL, duration REAL NOT NULL, watched INTEGER NOT NULL, updated INTEGER NOT NULL, PRIMARY KEY(profile, video)) WITHOUT ROWID;
CREATE INDEX progress_recent ON progress(profile, updated DESC);
CREATE TABLE cache(key TEXT PRIMARY KEY, body TEXT NOT NULL, stored INTEGER NOT NULL) WITHOUT ROWID;", "
CREATE TABLE list(id INTEGER PRIMARY KEY, profile INTEGER NOT NULL REFERENCES profile ON DELETE CASCADE, name TEXT NOT NULL);
CREATE INDEX list_profile ON list(profile);
CREATE TABLE list_item(list INTEGER NOT NULL REFERENCES list ON DELETE CASCADE, id TEXT NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL, poster TEXT, added INTEGER NOT NULL, PRIMARY KEY(list, id)) WITHOUT ROWID;", "
ALTER TABLE profile ADD COLUMN pin TEXT;
ALTER TABLE profile ADD COLUMN kids INTEGER NOT NULL DEFAULT 0;", "
CREATE TABLE offline(id INTEGER PRIMARY KEY, profile INTEGER NOT NULL REFERENCES profile ON DELETE CASCADE, video TEXT NOT NULL, title TEXT NOT NULL, poster TEXT, wanted TEXT NOT NULL,
  url TEXT NOT NULL, headers TEXT NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL DEFAULT 0, ready INTEGER NOT NULL DEFAULT 0, UNIQUE(profile, video));", "
ALTER TABLE profile ADD COLUMN uid TEXT;
UPDATE profile SET uid = CASE id WHEN 1 THEN 'main' ELSE lower(hex(randomblob(8))) END;
ALTER TABLE list ADD COLUMN uid TEXT;
UPDATE list SET uid = lower(hex(randomblob(8)));
CREATE TABLE sync(kind TEXT NOT NULL, key TEXT NOT NULL, updated INTEGER NOT NULL, deleted INTEGER NOT NULL, dirty INTEGER NOT NULL, PRIMARY KEY(kind, key)) WITHOUT ROWID;
CREATE INDEX sync_dirty ON sync(dirty) WHERE dirty = 1;
CREATE TABLE sync_quiet(x INTEGER);
CREATE TRIGGER sync_library_add AFTER INSERT ON library BEGIN
  INSERT INTO sync SELECT 'library', p.uid || '/' || NEW.id, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile p WHERE p.id = NEW.profile AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_library_change AFTER UPDATE ON library BEGIN
  INSERT INTO sync SELECT 'library', p.uid || '/' || NEW.id, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile p WHERE p.id = NEW.profile AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_library_remove AFTER DELETE ON library BEGIN
  INSERT INTO sync SELECT 'library', p.uid || '/' || OLD.id, CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 FROM profile p WHERE p.id = OLD.profile AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_progress_add AFTER INSERT ON progress BEGIN
  INSERT INTO sync SELECT 'progress', p.uid || '/' || NEW.video, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile p WHERE p.id = NEW.profile AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_progress_change AFTER UPDATE ON progress BEGIN
  INSERT INTO sync SELECT 'progress', p.uid || '/' || NEW.video, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile p WHERE p.id = NEW.profile AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_progress_remove AFTER DELETE ON progress BEGIN
  INSERT INTO sync SELECT 'progress', p.uid || '/' || OLD.video, CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 FROM profile p WHERE p.id = OLD.profile AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_list_item_add AFTER INSERT ON list_item BEGIN
  INSERT INTO sync SELECT 'list_item', l.uid || '/' || NEW.id, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM list l WHERE l.id = NEW.list AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_list_item_change AFTER UPDATE ON list_item BEGIN
  INSERT INTO sync SELECT 'list_item', l.uid || '/' || NEW.id, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM list l WHERE l.id = NEW.list AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_list_item_remove AFTER DELETE ON list_item BEGIN
  INSERT INTO sync SELECT 'list_item', l.uid || '/' || OLD.id, CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 FROM list l WHERE l.id = OLD.list AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_addon_add AFTER INSERT ON addon BEGIN
  INSERT INTO sync SELECT 'addon', NEW.url, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1  WHERE NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_addon_change AFTER UPDATE ON addon BEGIN
  INSERT INTO sync SELECT 'addon', NEW.url, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1  WHERE NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_addon_remove AFTER DELETE ON addon BEGIN
  INSERT INTO sync SELECT 'addon', OLD.url, CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1  WHERE NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_setting_add AFTER INSERT ON setting BEGIN
  INSERT INTO sync SELECT 'setting', p.uid || '/' || NEW.key, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile p WHERE p.id = NEW.profile AND (NEW.key IN ('settings', 'learned-spanish', 'marked-spanish') OR NEW.key LIKE 'tracks:%') AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
  INSERT INTO sync SELECT 'addon', 'plugins', CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 WHERE NEW.key = 'plugins' AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_setting_change AFTER UPDATE ON setting BEGIN
  INSERT INTO sync SELECT 'setting', p.uid || '/' || NEW.key, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile p WHERE p.id = NEW.profile AND (NEW.key IN ('settings', 'learned-spanish', 'marked-spanish') OR NEW.key LIKE 'tracks:%') AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
  INSERT INTO sync SELECT 'addon', 'plugins', CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 WHERE NEW.key = 'plugins' AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_setting_remove AFTER DELETE ON setting BEGIN
  INSERT INTO sync SELECT 'setting', p.uid || '/' || OLD.key, CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 FROM profile p WHERE p.id = OLD.profile AND (OLD.key IN ('settings', 'learned-spanish', 'marked-spanish') OR OLD.key LIKE 'tracks:%') AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
  INSERT INTO sync SELECT 'addon', 'plugins', CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 WHERE OLD.key = 'plugins' AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_profile_add AFTER INSERT ON profile BEGIN
  UPDATE profile SET uid = CASE NEW.id WHEN 1 THEN 'main' ELSE lower(hex(randomblob(8))) END WHERE id = NEW.id AND uid IS NULL;
  INSERT INTO sync SELECT 'profile', uid, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile WHERE id = NEW.id AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_profile_change AFTER UPDATE ON profile BEGIN
  INSERT INTO sync SELECT 'profile', NEW.uid, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 WHERE NEW.uid IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_profile_remove AFTER DELETE ON profile BEGIN
  INSERT INTO sync SELECT 'profile', OLD.uid, CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 WHERE OLD.uid IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_list_add AFTER INSERT ON list BEGIN
  UPDATE list SET uid = lower(hex(randomblob(8))) WHERE id = NEW.id AND uid IS NULL;
  INSERT INTO sync SELECT 'list', uid, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM list WHERE id = NEW.id AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_list_change AFTER UPDATE ON list BEGIN
  INSERT INTO sync SELECT 'list', NEW.uid, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 WHERE NEW.uid IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
CREATE TRIGGER sync_list_remove AFTER DELETE ON list BEGIN
  INSERT INTO sync SELECT 'list', OLD.uid, CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 WHERE OLD.uid IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;", "
ALTER TABLE offline ADD COLUMN paused INTEGER NOT NULL DEFAULT 0;
ALTER TABLE offline ADD COLUMN error TEXT;
ALTER TABLE offline ADD COLUMN done INTEGER NOT NULL DEFAULT 0;
ALTER TABLE offline ADD COLUMN total INTEGER NOT NULL DEFAULT 0;
ALTER TABLE offline ADD COLUMN speed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE offline ADD COLUMN beat INTEGER NOT NULL DEFAULT 0;", "
DROP TRIGGER sync_setting_add;
CREATE TRIGGER sync_setting_add AFTER INSERT ON setting BEGIN
  INSERT INTO sync SELECT 'setting', p.uid || '/' || NEW.key, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile p WHERE p.id = NEW.profile AND (NEW.key IN ('settings', 'learned-spanish', 'marked-spanish') OR NEW.key LIKE 'tracks:%' OR NEW.key LIKE 'vote:%') AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
  INSERT INTO sync SELECT 'addon', 'plugins', CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 WHERE NEW.key = 'plugins' AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
DROP TRIGGER sync_setting_change;
CREATE TRIGGER sync_setting_change AFTER UPDATE ON setting BEGIN
  INSERT INTO sync SELECT 'setting', p.uid || '/' || NEW.key, CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 FROM profile p WHERE p.id = NEW.profile AND (NEW.key IN ('settings', 'learned-spanish', 'marked-spanish') OR NEW.key LIKE 'tracks:%' OR NEW.key LIKE 'vote:%') AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
  INSERT INTO sync SELECT 'addon', 'plugins', CAST(unixepoch('subsec') * 1000 AS INTEGER), 0, 1 WHERE NEW.key = 'plugins' AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;
DROP TRIGGER sync_setting_remove;
CREATE TRIGGER sync_setting_remove AFTER DELETE ON setting BEGIN
  INSERT INTO sync SELECT 'setting', p.uid || '/' || OLD.key, CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 FROM profile p WHERE p.id = OLD.profile AND (OLD.key IN ('settings', 'learned-spanish', 'marked-spanish') OR OLD.key LIKE 'tracks:%' OR OLD.key LIKE 'vote:%') AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
  INSERT INTO sync SELECT 'addon', 'plugins', CAST(unixepoch('subsec') * 1000 AS INTEGER), 1, 1 WHERE OLD.key = 'plugins' AND NOT EXISTS(SELECT 1 FROM sync_quiet) ON CONFLICT(kind, key) DO UPDATE SET updated = excluded.updated, deleted = excluded.deleted, dirty = 1;
END;", "
ALTER TABLE profile ADD COLUMN avatar INTEGER NOT NULL DEFAULT 0;"];

/// Tables of the backup, without the downloads, which are files on this device. Those that others need go first.
const TABLES: [&str; 7] = ["profile", "setting", "addon", "library", "progress", "list", "list_item"];

fn hash_pin(salt: &str, pin: &str) -> String {
    let mut h = format!("{salt}{pin}").into_bytes();
    for _ in 0..20_000 { h = Sha256::digest(&h).to_vec() }
    format!("{salt}:{}", crate::download::hex(&h))
}

/// From here on it counts as watched (end credits).
const WATCHED_AT: f64 = 0.92;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile { pub id: i64, pub name: String, pub color: i64, pub kids: bool, pub locked: bool, /** Position in the list of pictures; zero shows the initial. */ #[serde(default)] pub avatar: i64 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryItem { pub id: String, pub kind: String, pub name: String, pub poster: Option<String> }

/// Whether or not a profile liked something.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vote { pub kind: String, pub name: String, pub like: bool }

/// List created by the user. `has` says whether it contains the title being looked up.
#[derive(Debug, Clone, PartialEq)]
pub struct List { pub id: i64, pub name: String, pub count: u32, pub has: bool }

#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub video: String, pub meta: String, pub kind: String, pub name: String, pub poster: Option<String>,
    pub position: f64, pub duration: f64, pub watched: bool,
}

/// Video downloaded or to be downloaded. `wanted` belongs to the app: what is needed to play it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Offline { pub id: i64, pub profile: i64, pub video: String, pub title: String, pub poster: Option<String>, pub wanted: String, pub url: String, pub headers: Vec<(String, String)>, pub path: String, pub size: u64, pub ready: bool,
    pub paused: bool, pub error: Option<String>, pub done: u64, pub total: u64,
    /// Bytes per second; negative if waiting for wifi.
    pub speed: i64,
    /// Last signal from whoever is downloading it, in milliseconds.
    pub beat: i64 }
impl Offline {
    pub fn pending(&self) -> bool { !self.ready && !self.paused && self.error.is_none() }
    /// Someone is downloading it right now.
    pub fn active(&self) -> bool { self.pending() && now() - self.beat < 5000 }
}

#[derive(Debug, Clone)]
pub struct StoredAddon { pub url: String, pub manifest: crate::addon::Manifest, pub enabled: bool }

pub struct Store(Mutex<Connection>);

pub(crate) fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }

impl Store {
    pub fn open(path: &Path) -> Result<Self> { Self::prepare(Connection::open(path)?) }
    pub fn in_memory() -> Result<Self> { Self::prepare(Connection::open_in_memory()?) }

    fn prepare(mut c: Connection) -> Result<Self> {
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=3000;")?;
        let version = c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?.max(0) as usize;
        if version > MIGRATIONS.len() {
            return Err(crate::Error::Storage("the data is from a newer version of Lumbra".into()));
        }
        // Each step is a transaction: if it fails, the data stays as it was.
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = c.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(Self(Mutex::new(c)))
    }
    /// Releases the file so that it can be deleted. Whatever is still using it finds an empty database.
    pub fn close(&self) -> Result<()> { *self.db() = Connection::open_in_memory()?; Ok(()) }
    /// Opens it again after `close`.
    pub fn reopen(&self, path: &Path) -> Result<()> { let new = Self::open(path)?.0.into_inner().unwrap_or_else(|e| e.into_inner()); *self.db() = new; Ok(()) }
    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }

    pub fn profiles(&self) -> Result<Vec<Profile>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id, name, color, kids, pin IS NOT NULL, avatar FROM profile ORDER BY id")?;
        Ok(q.query_map([], |r| Ok(Profile { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, kids: r.get(3)?, locked: r.get(4)?, avatar: r.get(5)? }))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn add_profile(&self, name: &str, color: i64) -> Result<i64> {
        let db = self.db();
        db.execute("INSERT INTO profile(name, color) VALUES (?, ?)", params![name, color])?;
        Ok(db.last_insert_rowid())
    }
    pub fn set_avatar(&self, id: i64, avatar: i64) -> Result<()> { self.db().execute("UPDATE profile SET avatar = ? WHERE id = ?", params![avatar, id])?; Ok(()) }
    pub fn set_kids(&self, id: i64, kids: bool) -> Result<()> {
        self.db().execute("UPDATE profile SET kids = ? WHERE id = ? AND id <> 1", params![kids, id])?;
        Ok(())
    }
    /// The PIN prevents slips and prying; it does not encrypt the data. Empty removes it.
    pub fn set_pin(&self, id: i64, pin: &str) -> Result<()> {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).map_err(|e| crate::Error::Storage(e.to_string()))?;
        let stored = (!pin.is_empty()).then(|| hash_pin(&crate::download::hex(&salt), pin));
        self.db().execute("UPDATE profile SET pin = ? WHERE id = ?", params![stored, id])?;
        Ok(())
    }
    /// A profile without a PIN accepts any.
    pub fn check_pin(&self, id: i64, pin: &str) -> Result<bool> {
        let stored: Option<String> = self.db().query_row("SELECT pin FROM profile WHERE id = ?", [id], |r| r.get(0))?;
        Ok(stored.is_none_or(|s| s.split_once(':').is_some_and(|(salt, _)| hash_pin(salt, pin) == s)))
    }
    /// Profile 1 is the main one and is not deleted.
    pub fn remove_profile(&self, id: i64) -> Result<bool> {
        Ok(self.db().execute("DELETE FROM profile WHERE id = ? AND id <> 1", [id])? > 0)
    }

    /// An unreadable setting is the same as not having it.
    pub fn setting<T: DeserializeOwned>(&self, profile: i64, key: &str) -> Result<Option<T>> {
        let raw: Option<String> = self.db().query_row("SELECT value FROM setting WHERE profile = ? AND key = ?", params![profile, key], |r| r.get(0)).optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }
    pub fn set_setting<T: Serialize>(&self, profile: i64, key: &str, value: &T) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO setting VALUES (?, ?, ?)", params![profile, key, serde_json::to_string(value)?])?;
        Ok(())
    }

    // ---- Votes ----
    /// True if they like it, false if not, and nothing if they have not said.
    pub fn vote(&self, profile: i64, id: &str) -> Option<bool> { self.setting::<Vote>(profile, &format!("vote:{id}")).ok().flatten().map(|v| v.like) }
    pub fn set_vote(&self, profile: i64, id: &str, vote: Option<Vote>) -> Result<()> {
        let key = format!("vote:{id}");
        match vote { Some(v) => self.set_setting(profile, &key, &v), None => { self.db().execute("DELETE FROM setting WHERE profile = ? AND key = ?", params![profile, key])?; Ok(()) } }
    }
    pub fn votes(&self, profile: i64) -> Result<Vec<(String, Vote)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT substr(key, 6), value FROM setting WHERE profile = ? AND key LIKE 'vote:%'")?;
        let rows = q.query_map([profile], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().filter_map(|(id, v)| Some((id, serde_json::from_str(&v).ok()?))).collect())
    }

    pub fn addons(&self) -> Result<Vec<StoredAddon>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT url, manifest, enabled FROM addon ORDER BY position")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().filter_map(|(url, m, enabled)| Some(StoredAddon { url, manifest: serde_json::from_str(&m).ok()?, enabled })).collect())
    }
    /// Adds the add-on at the end or updates its manifest.
    pub fn save_addon(&self, url: &str, manifest: &crate::addon::Manifest) -> Result<()> {
        self.db().execute("INSERT INTO addon(url, manifest, position) VALUES (?1, ?2, (SELECT COALESCE(MAX(position), 0) + 1 FROM addon))
            ON CONFLICT(url) DO UPDATE SET manifest = ?2", params![url, serde_json::to_string(manifest)?])?;
        Ok(())
    }
    pub fn enable_addon(&self, url: &str, enabled: bool) -> Result<()> {
        self.db().execute("UPDATE addon SET enabled = ? WHERE url = ?", params![enabled, url])?;
        Ok(())
    }
    pub fn remove_addon(&self, url: &str) -> Result<()> {
        self.db().execute("DELETE FROM addon WHERE url = ?", [url])?;
        Ok(())
    }

    pub fn library(&self, profile: i64) -> Result<Vec<LibraryItem>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id, kind, name, poster FROM library WHERE profile = ? ORDER BY added DESC")?;
        Ok(q.query_map([profile], |r| Ok(LibraryItem { id: r.get(0)?, kind: r.get(1)?, name: r.get(2)?, poster: r.get(3)? }))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn in_library(&self, profile: i64, id: &str) -> Result<bool> {
        Ok(self.db().query_row("SELECT EXISTS(SELECT 1 FROM library WHERE profile = ? AND id = ?)", params![profile, id], |r| r.get(0))?)
    }
    /// Adds or removes, and returns whether it ended up saved.
    pub fn toggle_library(&self, profile: i64, i: &LibraryItem) -> Result<bool> {
        let db = self.db();
        if db.execute("DELETE FROM library WHERE profile = ? AND id = ?", params![profile, i.id])? > 0 { return Ok(false) }
        db.execute("INSERT INTO library VALUES (?, ?, ?, ?, ?, ?)", params![profile, i.id, i.kind, i.name, i.poster, now()])?;
        Ok(true)
    }

    // All list queries include the profile: someone else's id does nothing.
    pub fn lists(&self, profile: i64, item: &str) -> Result<Vec<List>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id, name, (SELECT COUNT(*) FROM list_item WHERE list = l.id), EXISTS(SELECT 1 FROM list_item WHERE list = l.id AND id = ?2) FROM list l WHERE profile = ?1 ORDER BY id")?;
        Ok(q.query_map(params![profile, item], |r| Ok(List { id: r.get(0)?, name: r.get(1)?, count: r.get(2)?, has: r.get(3)? }))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn list_items(&self, profile: i64, list: i64) -> Result<Vec<LibraryItem>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT i.id, i.kind, i.name, i.poster FROM list_item i JOIN list l ON l.id = i.list WHERE l.profile = ? AND l.id = ? ORDER BY i.added DESC")?;
        Ok(q.query_map([profile, list], |r| Ok(LibraryItem { id: r.get(0)?, kind: r.get(1)?, name: r.get(2)?, poster: r.get(3)? }))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn add_list(&self, profile: i64, name: &str) -> Result<i64> {
        let db = self.db();
        db.execute("INSERT INTO list(profile, name) VALUES (?, ?)", params![profile, name])?;
        Ok(db.last_insert_rowid())
    }
    pub fn rename_list(&self, profile: i64, list: i64, name: &str) -> Result<()> {
        self.db().execute("UPDATE list SET name = ? WHERE profile = ? AND id = ?", params![name, profile, list])?;
        Ok(())
    }
    pub fn remove_list(&self, profile: i64, list: i64) -> Result<()> {
        self.db().execute("DELETE FROM list WHERE profile = ? AND id = ?", [profile, list])?;
        Ok(())
    }
    /// Adds to or removes from a list.
    pub fn toggle_list(&self, profile: i64, list: i64, i: &LibraryItem) -> Result<()> {
        let db = self.db();
        if db.execute("DELETE FROM list_item WHERE id = ?3 AND list = (SELECT id FROM list WHERE profile = ?1 AND id = ?2)", params![profile, list, i.id])? > 0 { return Ok(()) }
        db.execute("INSERT INTO list_item SELECT id, ?3, ?4, ?5, ?6, ?7 FROM list WHERE profile = ?1 AND id = ?2", params![profile, list, i.id, i.kind, i.name, i.poster, now()])?;
        Ok(())
    }

    /// Changes the title and poster of a title wherever the profile has it saved.
    pub fn update_item(&self, profile: i64, i: &LibraryItem) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for (table, own) in [("library", "id = ?1 AND profile = ?4"), ("list_item", "id = ?1 AND list IN (SELECT id FROM list WHERE profile = ?4)"), ("progress", "meta = ?1 AND profile = ?4")] {
            tx.execute(&format!("UPDATE {table} SET name = ?2, poster = coalesce(?3, poster) WHERE {own}"), params![i.id, i.name, i.poster, profile])?;
        }
        Ok(tx.commit()?)
    }

    /// Marks or unmarks several videos as watched at once.
    pub fn mark_watched(&self, profile: i64, items: &[Progress], watched: bool) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for p in items {
            if watched {
                tx.execute("INSERT INTO progress VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 1, 1, ?7) ON CONFLICT(profile, video) DO UPDATE SET watched = 1, updated = ?7 WHERE watched = 0",
                    params![profile, p.video, p.meta, p.kind, p.name, p.poster, now()])?;
            } else { tx.execute("DELETE FROM progress WHERE profile = ? AND video = ?", params![profile, p.video])?; }
        }
        Ok(tx.commit()?)
    }

    // ---- Downloads ----
    /// Those of one profile, or all.
    pub fn offline(&self, profile: Option<i64>) -> Result<Vec<Offline>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id, profile, video, title, poster, wanted, url, headers, path, size, ready, paused, error, done, total, speed, beat FROM offline WHERE ?1 IS NULL OR profile = ?1 ORDER BY id")?;
        Ok(q.query_map([profile], |r| Ok(Offline { id: r.get(0)?, profile: r.get(1)?, video: r.get(2)?, title: r.get(3)?, poster: r.get(4)?, wanted: r.get(5)?, url: r.get(6)?, headers: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(), path: r.get(8)?, size: r.get::<_, i64>(9)? as u64, ready: r.get(10)?,
            paused: r.get(11)?, error: r.get(12)?, done: r.get::<_, i64>(13)? as u64, total: r.get::<_, i64>(14)? as u64, speed: r.get(15)?, beat: r.get(16)? }))?.collect::<rusqlite::Result<_>>()?)
    }
    /// Adds a download, or changes its address if it was already there and has not finished.
    pub fn add_offline(&self, o: &Offline) -> Result<()> {
        self.db().execute("INSERT INTO offline(profile, video, title, poster, wanted, url, headers, path) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(profile, video) DO UPDATE SET url = ?6, headers = ?7, path = ?8, paused = 0, error = NULL WHERE ready = 0", params![o.profile, o.video, o.title, o.poster, o.wanted, o.url, serde_json::to_string(&o.headers)?, o.path])?;
        Ok(())
    }
    /// Records the progress and returns the download as it is now, if it has not been removed.
    pub fn beat_offline(&self, id: i64, done: u64, total: u64, speed: i64) -> Result<Option<Offline>> {
        self.db().execute("UPDATE offline SET done = ?, total = ?, speed = ?, beat = ? WHERE id = ?", params![done as i64, total as i64, speed, now(), id])?;
        Ok(self.offline(None)?.into_iter().find(|o| o.id == id))
    }
    pub fn pause_offline(&self, id: i64, paused: bool) -> Result<()> { self.db().execute("UPDATE offline SET paused = ?, error = NULL, beat = 0 WHERE id = ?", params![paused, id])?; Ok(()) }
    pub fn fail_offline(&self, id: i64, error: &str) -> Result<()> { self.db().execute("UPDATE offline SET error = ?, beat = 0 WHERE id = ?", params![error, id])?; Ok(()) }
    /// On finishing the address is forgotten, since it may contain keys. False if it was removed in the meantime.
    pub fn finish_offline(&self, id: i64, size: u64) -> Result<bool> {
        Ok(self.db().execute("UPDATE offline SET ready = 1, size = ?, url = '', headers = '[]' WHERE id = ?", params![size as i64, id])? > 0)
    }
    /// Someone else signs in on this device: nothing of the previous person stays, nor counts as deleted by them. `keep` are the device's own settings.
    pub fn clear_person(&self, keep: &[&str]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("INSERT INTO sync_quiet VALUES (1)", [])?;
        tx.execute("DELETE FROM setting WHERE profile <> 1 OR key NOT IN (SELECT value FROM json_each(?))", [serde_json::to_string(keep)?])?;
        tx.execute_batch("DELETE FROM offline; DELETE FROM library; DELETE FROM progress; DELETE FROM list_item; DELETE FROM list; DELETE FROM addon; DELETE FROM cache; DELETE FROM profile WHERE id <> 1;
            UPDATE profile SET name = '', color = 0, pin = NULL, kids = 0, avatar = 0;
            DELETE FROM sync; DELETE FROM sync_quiet;")?;
        Ok(tx.commit()?)
    }
    pub fn remove_offline(&self, id: i64) -> Result<()> { self.db().execute("DELETE FROM offline WHERE id = ?", [id])?; Ok(()) }

    pub fn save_progress(&self, profile: i64, p: &Progress) -> Result<()> {
        let watched = p.watched || p.duration > 0.0 && p.position / p.duration >= WATCHED_AT;
        self.db().execute("INSERT OR REPLACE INTO progress VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![profile, p.video, p.meta, p.kind, p.name, p.poster, p.position, p.duration, watched, now()])?;
        Ok(())
    }
    pub fn progress(&self, profile: i64, video: &str) -> Result<Option<Progress>> {
        Ok(self.db().query_row("SELECT video, meta, kind, name, poster, position, duration, watched FROM progress WHERE profile = ? AND video = ?", params![profile, video], row)
            .optional()?)
    }
    /// What the profile has finished after `since`, with its moment, in milliseconds.
    pub fn watched_since(&self, profile: i64, since: i64) -> Result<Vec<(Progress, i64)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT video, meta, kind, name, poster, position, duration, watched, updated FROM progress WHERE profile = ? AND watched = 1 AND updated > ? ORDER BY updated")?;
        Ok(q.query_map([profile, since], |r| Ok((row(r)?, r.get(8)?)))?.collect::<rusqlite::Result<_>>()?)
    }
    /// Marks as watched what arrives from elsewhere, unless there is something more recent here.
    pub fn import_watched(&self, profile: i64, items: &[(Progress, i64)]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for (p, at) in items {
            tx.execute("INSERT INTO progress VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9)
                ON CONFLICT(profile, video) DO UPDATE SET watched = 1, updated = excluded.updated WHERE progress.watched = 0 AND progress.updated < excluded.updated",
                params![profile, p.video, p.meta, p.kind, p.name, p.poster, p.position, p.duration, at])?;
        }
        Ok(tx.commit()?)
    }
    /// Series saved, in lists or started, once each.
    pub fn followed(&self, profile: i64) -> Result<Vec<LibraryItem>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id, name, poster FROM (SELECT id, name, poster FROM library WHERE profile = ?1 AND kind = 'series' UNION ALL SELECT i.id, i.name, i.poster FROM list_item i JOIN list l ON l.id = i.list WHERE l.profile = ?1 AND i.kind = 'series'
            UNION ALL SELECT meta, name, poster FROM progress WHERE profile = ?1 AND kind = 'series') GROUP BY id")?;
        Ok(q.query_map([profile], |r| Ok(LibraryItem { id: r.get(0)?, kind: "series".into(), name: r.get(1)?, poster: r.get(2)? }))?.collect::<rusqlite::Result<_>>()?)
    }

    /// The last things watched whole or for a good while, and not said to be disliked.
    pub fn seen_lately(&self, profile: i64, count: usize) -> Result<Vec<LibraryItem>> {
        let all = {
            let db = self.db();
            let mut q = db.prepare_cached("SELECT meta, kind, name, poster, MAX(updated) AS at FROM progress WHERE profile = ? AND meta LIKE 'tt%' AND (watched OR position > 1200) GROUP BY meta ORDER BY at DESC LIMIT 12")?;
            q.query_map([profile], |r| Ok(LibraryItem { id: r.get(0)?, kind: r.get(1)?, name: r.get(2)?, poster: r.get(3)? }))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(all.into_iter().filter(|i| self.vote(profile, &i.id) != Some(false)).take(count).collect())
    }
    /// Everything that says something about the profile's tastes: watched, started and saved, each title once.
    pub fn seeds(&self, profile: i64) -> Result<Vec<crate::taste::Seed>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id, kind, name, MAX(at), MAX(seen), MAX(started) FROM (
              SELECT meta AS id, kind, name, updated AS at, watched OR position > 1200 AS seen, 1 AS started FROM progress WHERE profile = ?1
              UNION ALL SELECT id, kind, name, added, 0, 0 FROM library WHERE profile = ?1
              UNION ALL SELECT i.id, i.kind, i.name, i.added, 0, 0 FROM list_item i JOIN list l ON l.id = i.list WHERE l.profile = ?1) GROUP BY id")?;
        let now = now();
        let seeds = q.query_map([profile], |r| Ok(crate::taste::Seed { id: r.get(0)?, kind: r.get(1)?, name: r.get(2)?, weight: crate::taste::weigh(r.get(3)?, r.get(4)?, r.get(5)?, now) }))?.collect::<rusqlite::Result<_>>()?;
        drop(q);
        drop(db);
        Ok(crate::taste::with_votes(seeds, self.votes(profile)?))
    }
    /// Titles the profile has started or watched.
    pub fn started(&self, profile: i64) -> Result<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT DISTINCT meta FROM progress WHERE profile = ?")?;
        Ok(q.query_map([profile], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
    /// What was watched or started between two moments, in milliseconds.
    pub fn touched(&self, profile: i64, from: i64, to: i64) -> Result<Vec<(Progress, i64)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT video, meta, kind, name, poster, position, duration, watched, updated FROM progress WHERE profile = ? AND updated >= ? AND updated < ?")?;
        Ok(q.query_map([profile, from, to], |r| Ok((row(r)?, r.get(8)?)))?.collect::<rusqlite::Result<_>>()?)
    }
    /// Seconds to add to universal time to get local time.
    pub fn offset(&self) -> i64 { self.db().query_row("SELECT strftime('%s', 'now', 'localtime') - strftime('%s', 'now')", [], |r| r.get(0)).unwrap_or(0) }

    // ---- Backup ----
    /// Everything except the cache. Debrid keys are not in the database, but an add-on's address may contain one.
    pub fn export(&self) -> Result<Value> {
        let db = self.db();
        let mut out = json!({ "lumbra": 1, "schema": MIGRATIONS.len() });
        for table in TABLES {
            // This device's account does not belong to whoever receives the copy.
            let mut q = db.prepare(&format!("SELECT * FROM {table}{}", if table == "setting" { " WHERE key <> 'sync'" } else { "" }))?;
            let names: Vec<String> = q.column_names().map(Into::into).collect();
            let rows = q.query_map([], |r| {
                let mut o = serde_json::Map::new();
                for (i, n) in names.iter().enumerate() {
                    o.insert(n.clone(), match r.get_ref(i)? { ValueRef::Integer(v) => v.into(), ValueRef::Real(v) => v.into(), ValueRef::Text(t) => String::from_utf8_lossy(t).into(), _ => Value::Null });
                }
                Ok(Value::Object(o))
            })?.collect::<rusqlite::Result<Vec<_>>>()?;
            out[table] = rows.into();
        }
        Ok(out)
    }
    /// Replaces all the data with that of the copy. If something fails, nothing changes.
    pub fn import(&self, copy: &Value) -> Result<()> {
        let bad = |t: &str| crate::Error::Data(t.into());
        if copy["lumbra"] != 1 { return Err(bad("not a Lumbra backup")) }
        if copy["schema"].as_u64().is_none_or(|s| s > MIGRATIONS.len() as u64) { return Err(bad("the backup is from a newer version")) }
        if !copy["profile"].as_array().is_some_and(|p| p.iter().any(|p| p["id"] == 1)) { return Err(bad("the backup is incomplete")) }
        let kept = self.offline(None)?;
        let mut db = self.db();
        let tx = db.transaction()?;
        let account: Option<String> = tx.query_row("SELECT value FROM setting WHERE profile = 1 AND key = 'sync'", [], |r| r.get(0)).optional()?;
        for table in TABLES.iter().rev() { tx.execute(&format!("DELETE FROM {table}"), [])?; }
        for table in TABLES {
            let known: Vec<String> = tx.prepare(&format!("SELECT * FROM {table} LIMIT 0"))?.column_names().map(Into::into).collect();
            for r in copy[table].as_array().into_iter().flatten() {
                let Some(r) = r.as_object() else { return Err(bad("the backup is damaged")) };
                let mut r = r.clone();
                // The external player is a program on that other device: what a file says is not run.
                if table == "setting" && r.get("key").is_some_and(|k| k == "settings") && let Some(mut s) = r["value"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()) {
                    if let Some(o) = s.as_object_mut() { o.remove("external_player"); }
                    r.insert("value".into(), s.to_string().into());
                }
                // Only columns of this version: the file's names never reach the query.
                let used: Vec<&String> = known.iter().filter(|k| r.contains_key(*k)).collect();
                let marks = vec!["?"; used.len()].join(", ");
                let values = used.iter().map(|k| match &r[*k] {
                    Value::Null => rusqlite::types::Value::Null, Value::Bool(b) => i64::from(*b).into(),
                    Value::Number(n) => n.as_i64().map_or_else(|| n.as_f64().unwrap_or(0.0).into(), Into::into),
                    Value::String(s) => s.clone().into(), v => v.to_string().into(),
                });
                tx.execute(&format!("INSERT INTO {table}({}) VALUES ({marks})", used.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")), rusqlite::params_from_iter(values))?;
            }
        }
        tx.execute("DELETE FROM setting WHERE key = 'sync'", [])?;
        if let Some(a) = account { tx.execute("INSERT INTO setting VALUES (1, 'sync', ?)", [a])?; }
        // Downloaded videos are still on disk: if their profile no longer exists, they go to the main one.
        for o in kept {
            tx.execute("INSERT OR IGNORE INTO offline(id, profile, video, title, poster, wanted, url, headers, path, size, ready, paused, error) SELECT ?1, COALESCE((SELECT id FROM profile WHERE id = ?2), 1), ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13",
                params![o.id, o.profile, o.video, o.title, o.poster, o.wanted, o.url, serde_json::to_string(&o.headers)?, o.path, o.size as i64, o.ready, o.paused, o.error])?;
        }
        Ok(tx.commit()?)
    }
    /// Full copy of the database in another file.
    pub fn snapshot(&self, path: &Path) -> Result<()> {
        let _ = std::fs::remove_file(path);
        self.db().execute("VACUUM INTO ?", [path.to_string_lossy()])?;
        Ok(())
    }

    /// The last of each title, without what is finished or barely started.
    pub fn continue_watching(&self, profile: i64, limit: u32) -> Result<Vec<Progress>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT video, meta, kind, name, poster, position, duration, watched FROM progress p
            WHERE profile = ?1 AND watched = 0 AND position > 30
              AND updated = (SELECT MAX(updated) FROM progress WHERE profile = ?1 AND meta = p.meta)
            ORDER BY updated DESC LIMIT ?2")?;
        Ok(q.query_map(params![profile, limit], row)?.collect::<rusqlite::Result<_>>()?)
    }
    /// Everything the profile has started or watched, one entry per title and the most recent first.
    pub fn history(&self, profile: i64, limit: u32) -> Result<Vec<Progress>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT video, meta, kind, name, poster, position, duration, watched FROM progress p
            WHERE profile = ?1 AND updated = (SELECT MAX(updated) FROM progress WHERE profile = ?1 AND meta = p.meta)
            GROUP BY meta ORDER BY updated DESC LIMIT ?2")?;
        Ok(q.query_map(params![profile, limit], row)?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn forget_progress(&self, profile: i64, meta: &str) -> Result<()> {
        self.db().execute("DELETE FROM progress WHERE profile = ? AND meta = ?", params![profile, meta])?;
        Ok(())
    }

    /// Stored body and its age in seconds.
    pub fn cached(&self, key: &str) -> Result<Option<(String, i64)>> {
        Ok(self.db().query_row("SELECT body, stored FROM cache WHERE key = ?", [key], |r| Ok((r.get(0)?, (now() - r.get::<_, i64>(1)?) / 1000))).optional()?)
    }
    /// Everything stored whose key starts like this.
    pub fn cached_from(&self, start: &str) -> Result<Vec<(String, String)>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT key, body FROM cache WHERE substr(key, 1, length(?1)) = ?1")?;
        let all = q.query_map([start], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(all)
    }
    /// Last known IMDb rating of a title; empty if unknown.
    pub fn rating(&self, id: &str) -> String { self.cached(&format!("rating:{id}")).ok().flatten().map(|r| r.0).unwrap_or_default() }
    pub fn forget_cache(&self, start: &str) -> Result<()> { self.db().execute("DELETE FROM cache WHERE substr(key, 1, length(?1)) = ?1", [start])?; Ok(()) }
    pub fn save_cache(&self, key: &str, body: &str) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO cache VALUES (?, ?, ?)", params![key, body, now()])?;
        Ok(())
    }
    /// `max`: bytes. Beyond that, the oldest goes even if it is still valid.
    pub fn prune_cache(&self, max_age_days: i64, max: i64) -> Result<()> {
        let old = |days: i64| now() - days * 86_400_000;
        // Details last longer: the recommendations and the year's genres come from them.
        self.db().execute("DELETE FROM cache WHERE stored < ? AND (key NOT LIKE 'details:%' AND key NOT LIKE 'rating:%' OR stored < ?)", [old(max_age_days), old(max_age_days * 6)])?;
        self.db().execute("DELETE FROM cache WHERE key IN (SELECT key FROM (SELECT key, SUM(octet_length(body)) OVER (ORDER BY stored DESC, key) AS total FROM cache) WHERE total > ?)", [max])?;
        Ok(())
    }
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Progress> {
    Ok(Progress { video: r.get(0)?, meta: r.get(1)?, kind: r.get(2)?, name: r.get(3)?, poster: r.get(4)?, position: r.get(5)?, duration: r.get(6)?, watched: r.get(7)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(video: &str, meta: &str, position: f64) -> Progress {
        Progress { video: video.into(), meta: meta.into(), kind: "series".into(), name: "X".into(), poster: None, position, duration: 1000.0, watched: false }
    }

    #[test]
    fn continue_watching_uses_latest_episode() {
        let s = Store::in_memory().unwrap();
        for p in [at("a:1", "a", 500.0), at("b", "b", 5.0), at("c", "c", 950.0), at("a:2", "a", 200.0)] {
            s.save_progress(1, &p).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        assert_eq!(s.continue_watching(1, 9).unwrap().iter().map(|p| p.video.as_str()).collect::<Vec<_>>(), ["a:2"]);
        assert!(s.progress(1, "c").unwrap().unwrap().watched);
        s.forget_progress(1, "a").unwrap();
        assert!(s.continue_watching(1, 9).unwrap().is_empty());
    }

    #[test]
    fn marks_and_downloads() {
        let s = Store::in_memory().unwrap();
        s.save_progress(1, &at("a:1", "a", 400.0)).unwrap();
        s.mark_watched(1, &[at("a:1", "a", 0.0), at("a:2", "a", 0.0)], true).unwrap();
        assert!(["a:1", "a:2"].iter().all(|v| s.progress(1, v).unwrap().unwrap().watched));
        s.mark_watched(1, &[at("a:1", "a", 0.0)], false).unwrap();
        assert_eq!((s.progress(1, "a:1").unwrap(), s.history(1, 9).unwrap().len()), (None, 1));

        let ana = s.add_profile("Ana", 1).unwrap();
        let o = Offline { profile: ana, video: "a:1".into(), url: "https://x".into(), path: "p".into(), headers: vec![("a".into(), "b".into())], ..Default::default() };
        s.add_offline(&o).unwrap();
        s.add_offline(&Offline { url: "https://y".into(), ..o.clone() }).unwrap();
        let all = s.offline(None).unwrap();
        assert_eq!((all.len(), all[0].url.as_str(), all[0].headers.len(), s.offline(Some(1)).unwrap().len()), (1, "https://y", 1, 0));
        s.finish_offline(all[0].id, 7).unwrap();
        s.add_offline(&o).unwrap();
        let done = s.offline(Some(ana)).unwrap().remove(0);
        assert_eq!((done.ready, done.size, done.url.as_str()), (true, 7, ""));
        assert!(s.export().unwrap()["offline"].is_null());
        s.remove_profile(ana).unwrap();
        assert!(s.offline(None).unwrap().is_empty());
    }

    #[test]
    fn lists() {
        let s = Store::in_memory().unwrap();
        let ana = s.add_profile("Ana", 2).unwrap();
        let item = LibraryItem { id: "tt1".into(), kind: "movie".into(), name: "X".into(), poster: None };
        let l = s.add_list(1, "Terror").unwrap();
        s.toggle_list(1, l, &item).unwrap();
        assert_eq!(s.lists(1, "tt1").unwrap(), [List { id: l, name: "Terror".into(), count: 1, has: true }]);
        // Another profile cannot see or change it.
        s.toggle_list(ana, l, &item).unwrap();
        s.rename_list(ana, l, "mal").unwrap();
        s.remove_list(ana, l).unwrap();
        assert!(s.lists(ana, "tt1").unwrap().is_empty() && s.list_items(ana, l).unwrap().is_empty());
        s.rename_list(1, l, "Miedo").unwrap();
        assert_eq!(s.lists(1, "").unwrap()[0].name, "Miedo");
        assert_eq!(s.list_items(1, l).unwrap(), std::slice::from_ref(&item));
        s.update_item(ana, &LibraryItem { name: "Otro".into(), ..item.clone() }).unwrap();
        assert_eq!(s.list_items(1, l).unwrap()[0].name, "X");
        s.update_item(1, &LibraryItem { name: "Equis".into(), poster: Some("p".into()), ..item.clone() }).unwrap();
        s.update_item(1, &LibraryItem { name: "Equis".into(), ..item.clone() }).unwrap();
        assert_eq!(s.list_items(1, l).unwrap()[0], LibraryItem { name: "Equis".into(), poster: Some("p".into()), ..item.clone() });
        s.toggle_list(1, l, &item).unwrap();
        assert!(s.list_items(1, l).unwrap().is_empty());
        s.toggle_list(1, l, &item).unwrap();
        s.remove_list(1, l).unwrap();
        assert!(s.lists(1, "").unwrap().is_empty());
    }

    #[test]
    fn pins_and_kids() {
        let s = Store::in_memory().unwrap();
        let ana = s.add_profile("Ana", 1).unwrap();
        assert!(s.check_pin(ana, "").unwrap());
        s.set_pin(ana, "1234").unwrap();
        s.set_kids(ana, true).unwrap();
        s.set_kids(1, true).unwrap();
        assert_eq!((s.check_pin(ana, "1234").unwrap(), s.check_pin(ana, "0000").unwrap(), s.check_pin(ana, "").unwrap()), (true, false, false));
        let p = s.profiles().unwrap();
        // The main one is never a kids profile: someone has to be able to change the settings.
        assert_eq!((p[0].kids, p[0].locked, p[1].kids, p[1].locked), (false, false, true, true));
        s.set_pin(ana, "").unwrap();
        assert!(!s.profiles().unwrap()[1].locked);
    }

    #[test]
    fn backup_round_trip() {
        let a = Store::in_memory().unwrap();
        let ana = a.add_profile("Ana", 2).unwrap();
        a.set_pin(ana, "1").unwrap();
        a.set_setting(ana, "settings", &json!({ "oled": true, "external_player": "C:/malo.exe" })).unwrap();
        a.save_progress(ana, &at("tt1:1:1", "tt1", 500.0)).unwrap();
        let l = a.add_list(ana, "Terror").unwrap();
        a.toggle_list(ana, l, &LibraryItem { id: "tt9".into(), kind: "movie".into(), name: "Ñ".into(), poster: None }).unwrap();
        let copy: Value = serde_json::from_str(&a.export().unwrap().to_string()).unwrap();
        let b = Store::in_memory().unwrap();
        b.add_profile("Se borra", 0).unwrap();
        let extra = b.add_profile("Otro", 0).unwrap();
        b.add_offline(&Offline { profile: extra, video: "v".into(), ..Default::default() }).unwrap();
        b.import(&copy).unwrap();
        assert_eq!(b.offline(None).unwrap()[0].profile, 1);
        assert_eq!(b.profiles().unwrap(), a.profiles().unwrap());
        assert_eq!((b.progress(ana, "tt1:1:1").unwrap(), b.list_items(ana, l).unwrap()), (a.progress(ana, "tt1:1:1").unwrap(), a.list_items(ana, l).unwrap()));
        assert_eq!(b.setting::<Value>(ana, "settings").unwrap().unwrap(), json!({ "oled": true }));
        assert!(b.check_pin(ana, "1").unwrap() && !b.check_pin(ana, "2").unwrap());
        // A bad copy does not touch what is there.
        let mut bad = copy.clone();
        bad["list_item"][0]["list"] = json!(999);
        assert!(b.import(&bad).is_err() && b.import(&json!({})).is_err());
        assert_eq!(b.lists(ana, "").unwrap().len(), 1);
    }

    #[test]
    fn watched_elsewhere() {
        let s = Store::in_memory().unwrap();
        s.save_progress(1, &at("a", "a", 400.0)).unwrap();
        let far = now() + 60_000;
        s.import_watched(1, &[(at("a", "a", 1.0), 5), (at("b", "b", 1.0), 5)]).unwrap();
        assert!(!s.progress(1, "a").unwrap().unwrap().watched && s.progress(1, "b").unwrap().unwrap().watched);
        s.import_watched(1, &[(at("a", "a", 1.0), far)]).unwrap();
        assert!(s.progress(1, "a").unwrap().unwrap().watched);
        assert_eq!(s.watched_since(1, 5).unwrap().iter().map(|w| w.0.video.as_str()).collect::<Vec<_>>(), ["a"]);
        s.toggle_library(1, &LibraryItem { id: "b".into(), kind: "series".into(), name: "X".into(), poster: None }).unwrap();
        assert_eq!(s.followed(1).unwrap().iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    /// Data created by version 0.1.0.
    #[test]
    fn upgrades_first_version() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(MIGRATIONS[0]).unwrap();
        c.execute_batch("PRAGMA user_version = 1; INSERT INTO library VALUES (1, 'tt1', 'movie', 'X', NULL, 5);").unwrap();
        let s = Store::prepare(c).unwrap();
        assert_eq!(s.library(1).unwrap().len(), 1);
        s.add_list(1, "a").unwrap();
    }

    #[test]
    fn profiles_are_isolated() {
        let s = Store::in_memory().unwrap();
        let p = s.add_profile("Ana", 2).unwrap();
        let item = LibraryItem { id: "tt1".into(), kind: "movie".into(), name: "X".into(), poster: None };
        assert!(s.toggle_library(p, &item).unwrap());
        assert!(s.in_library(p, "tt1").unwrap() && !s.in_library(1, "tt1").unwrap());
        s.save_progress(p, &at("a:1", "a", 990.0)).unwrap();
        s.save_progress(1, &at("b", "b", 100.0)).unwrap();
        let names = |id| s.history(id, 9).unwrap().into_iter().map(|h| h.meta).collect::<Vec<_>>();
        assert_eq!((names(p), names(1)), (vec!["a".to_string()], vec!["b".to_string()]));
        s.set_setting(p, "k", &5).unwrap();
        assert!(s.remove_profile(p).unwrap() && !s.remove_profile(1).unwrap());
        assert_eq!((s.library(p).unwrap().len() + s.history(p, 9).unwrap().len(), s.setting::<i32>(p, "k").unwrap()), (0, None));
    }

    #[test]
    fn data_survives_reopening_and_newer_data_is_not_touched() {
        let path = std::env::temp_dir().join(format!("lumbra-prueba-{}.db", std::process::id()));
        Store::open(&path).unwrap().save_progress(1, &at("a", "a", 100.0)).unwrap();
        assert_eq!(Store::open(&path).unwrap().history(1, 9).unwrap().len(), 1);
        Connection::open(&path).unwrap().pragma_update(None, "user_version", 999).unwrap();
        assert!(Store::open(&path).is_err());
        for ext in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{ext}", path.display())); }
    }

    #[test]
    fn toggle_and_cache() {
        let s = Store::in_memory().unwrap();
        let item = LibraryItem { id: "tt1".into(), kind: "movie".into(), name: "X".into(), poster: Some("p".into()) };
        assert!(s.toggle_library(1, &item).unwrap());
        assert_eq!(s.library(1).unwrap(), std::slice::from_ref(&item));
        assert!(!s.toggle_library(1, &item).unwrap());
        s.save_cache("k", "v").unwrap();
        assert_eq!(s.cached("k").unwrap(), Some(("v".into(), 0)));
    }
    #[test]
    fn cache_has_a_limit() {
        let s = Store::in_memory().unwrap();
        for (k, ago) in [("old", 3000), ("mid", 2000), ("new", 1000)] {
            s.save_cache(k, &"ñ".repeat(50)).unwrap();
            s.db().execute("UPDATE cache SET stored = stored - ? WHERE key = ?", params![ago, k]).unwrap();
        }
        s.prune_cache(30, 300).unwrap();
        assert!(s.cached("old").unwrap().is_some());
        s.prune_cache(30, 250).unwrap();
        assert!(s.cached("old").unwrap().is_none() && s.cached("mid").unwrap().is_some() && s.cached("new").unwrap().is_some());
    }
}
