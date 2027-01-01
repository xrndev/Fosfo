//! M3U lists: each one behaves like an add-on with a single catalogue, and its groups are the genres.
//! The user always provides the list; only network addresses are valid.
use crate::addon::{Hints, Manifest, Meta, ProxyHeaders, Stream, Video};
use crate::files;
use crate::{Error, Result, http};
use serde_json::json;
use sha2::{Digest, Sha256};
use crate::guide::{self, Guide};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// In front of the address in the add-on list.
pub const MARK: &str = "m3u:";
/// One opened from a file: only this device's copy exists.
const FILE: &str = "file:";
/// After a logo's address, so as not to crop it as if it were a poster.
pub const LOGO: &str = "#logo";
const KIND: &str = "tv";
const MAX_BODY: usize = 64 << 20;
const MAX_GUIDE: usize = 150 << 20;
const MAX_LINKS: usize = 200_000;
/// Type and catalogue of the films and series: like the user's files, they are recognised by their name.
pub const FILES: &str = "other";
pub const FILMS: &str = "m3u-films";
const PAGE: usize = 100;
const AGE: Duration = Duration::from_secs(12 * 3600);

pub fn is_list(url: &str) -> bool { url.starts_with(MARK) }
/// It is a series from a list, with all its episodes. The other ids only contain hexadecimal digits.
pub fn is_series(id: &str) -> bool { is_list(id) && id.rsplit(':').next().is_some_and(|i| i.starts_with('s')) }
/// What was pasted looks like a list and not an add-on.
pub fn looks_like(typed: &str) -> bool {
    let t = typed.trim().to_lowercase();
    let (path, query) = t.split_once('?').unwrap_or((&t, ""));
    path.ends_with(".m3u") || path.ends_with(".m3u8") || path.ends_with("/get.php") || !path.ends_with("manifest.json") && query.contains("m3u")
}
/// A broadcast has no end: its position is not stored and it is not downloaded.
pub fn is_live(kind: &str, url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or("").to_lowercase();
    matches!(kind, KIND | "channel") && ![".mp4", ".mkv", ".avi", ".mov", ".m4v", ".webm", ".mpg", ".mp3"].iter().any(|e| path.ends_with(e)) && !path.contains("/movie/") && !path.contains("/series/")
}

#[derive(Debug, Clone, PartialEq)]
struct Link { url: String, headers: HashMap<String, String> }
#[derive(Debug, Clone)]
pub struct Channel { pub id: String, pub name: String, plain: String, logo: Option<String>, pub group: String, /** Its key in the guide. */ pub tvg: String, links: Vec<Link>, /** It is a film or an episode, and not a broadcast. */ film: bool }
/// A film, or a series with the positions of its episodes.
#[derive(Debug)]
struct Film { id: String, name: String, plain: String, group: String, parts: Vec<usize> }
#[derive(Debug, Default)]
pub struct List { pub channels: Vec<Channel>, /** Those of the channels. */ pub groups: Vec<String>, at: HashMap<String, usize>,
    films: Vec<Film>, film_groups: Vec<String>, film_at: HashMap<String, usize>,
    /// Address of its programme guide.
    guide: Option<String> }

fn hash(s: &str, n: usize) -> String { Sha256::digest(s.as_bytes()).iter().take(n).map(|b| format!("{b:02x}")).collect() }
fn plain(s: &str) -> String { s.chars().map(crate::lang::fold).collect() }
fn web(s: &str) -> bool { s.starts_with("http://") || s.starts_with("https://") }

/// Data and name of a line `#EXTINF:-1 key="value",Name`. The name goes after the first comma outside quotes.
fn info(line: &str) -> (HashMap<String, String>, &str) {
    let mut quoted = false;
    let cut = line.char_indices().find(|(_, c)| { if *c == '"' { quoted = !quoted } *c == ',' && !quoted }).map(|(i, _)| i);
    // Unclosed quotes would swallow the name.
    let (data, name) = match cut.or_else(|| line.rfind(',')) { Some(i) => (&line[..i], &line[i + 1..]), None => (line, "") };
    let mut found = HashMap::new();
    let mut rest = data;
    while let Some(i) = rest.find("=\"") {
        let key = rest[..i].rsplit([' ', '\t', '"', ':']).next().unwrap_or("").to_lowercase();
        let value = &rest[i + 2..];
        let end = value.find('"').unwrap_or(value.len());
        found.insert(key, value[..end].trim().to_string());
        rest = value.get(end + 1..).unwrap_or("");
    }
    (found, name.trim())
}
fn header(name: &str) -> Option<&'static str> {
    match name.trim().to_lowercase().trim_start_matches("http-") { "user-agent" => Some("User-Agent"), "referrer" | "referer" => Some("Referer"), "origin" => Some("Origin"), "cookie" => Some("Cookie"), _ => None }
}

impl List {
    /// `source`: its address, to complete those that come cut short and so that each list has its own channels.
    pub fn parse(text: &str, source: &str) -> Result<Self> {
        let text = text.trim_start_matches('\u{feff}').trim_start();
        if !text.get(..7).is_some_and(|t| t.eq_ignore_ascii_case("#EXTM3U")) { return Err(Error::Data("not an M3U list".into())) }
        let (own, base) = (prefix(source), reqwest::Url::parse(source).ok().filter(|u| web(u.as_str())));
        let mut list = Self::default();
        // It is a single broadcast, not a list: its lines are pieces of video.
        if text.contains("#EXT-X-TARGETDURATION") || text.contains("#EXT-X-STREAM-INF") {
            if base.is_none() { return Err(Error::Data("not an M3U list".into())) }
            list.add(&own, title(source), None, String::new(), String::new(), Link { url: source.into(), headers: HashMap::new() });
            return Ok(list);
        }
        // The guide goes on the first line; if there are several, the first is valid.
        let first = info(text.lines().next().unwrap_or("")).0;
        list.guide = ["x-tvg-url", "url-tvg", "tvg-url"].iter().find_map(|k| first.get(*k)?.split(',').map(str::trim).find(|u| web(u)).map(Into::into)).or_else(|| panel(source));
        let (mut data, mut name, mut group, mut headers) = (HashMap::new(), "", None, HashMap::new());
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(l) = line.strip_prefix("#EXTINF:") { (data, name) = info(l); continue }
            if let Some(g) = line.strip_prefix("#EXTGRP:") { group = Some(g.trim().to_string()); continue }
            if let Some(o) = line.strip_prefix("#EXTVLCOPT:") { if let Some((k, v)) = o.split_once('=') && let Some(k) = header(k) { headers.insert(k.to_string(), v.trim().to_string()); } continue }
            if line.starts_with('#') { continue }
            let (mut data, name, group, mut headers) = (std::mem::take(&mut data), std::mem::take(&mut name), group.take(), std::mem::take(&mut headers));
            // Kodi puts the headers after the address: url|User-Agent=x&Referer=y
            let (url, extra) = line.split_once('|').unwrap_or((line, ""));
            for (k, v) in extra.split('&').filter_map(|p| p.split_once('=')) { if let Some(k) = header(k) { headers.insert(k.into(), v.trim().into()); } }
            if let Some(v) = data.remove("http-user-agent").filter(|v| !v.is_empty()) { headers.insert("User-Agent".into(), v); }
            let url = if web(url) { url.to_string() } else if let Some(u) = base.as_ref().filter(|_| !url.contains("://")).and_then(|b| b.join(url).ok()).filter(|u| web(u.as_str())) { u.into() } else { continue };
            let name = if name.is_empty() { data.remove("tvg-name").filter(|n| !n.is_empty()).unwrap_or_else(|| title(&url)) } else { name.to_string() };
            // A channel may be in several groups: the first counts.
            let group = group.or_else(|| data.remove("group-title")).unwrap_or_default().split(';').next().unwrap_or("").trim().to_string();
            let tvg = data.remove("tvg-id").unwrap_or_default();
            list.add(&own, name, data.remove("tvg-logo").filter(|l| web(l)), group, tvg, Link { url, headers });
            if list.at.len() >= MAX_LINKS { break }
        }
        if list.channels.is_empty() { return Err(Error::Data("the list is empty".into())) }
        list.sort_out(&own);
        Ok(list)
    }
    /// Sets the films aside and gathers the episodes of each series.
    fn sort_out(&mut self, own: &str) {
        for (i, c) in self.channels.iter().enumerate() {
            let groups = if c.film { &mut self.film_groups } else { &mut self.groups };
            // Those in a group usually come one after another.
            if !c.group.is_empty() && groups.last() != Some(&c.group) && !groups.contains(&c.group) { groups.push(c.group.clone()) }
            if !c.film { continue }
            let named = files::parse(&c.name).filter(|n| n.series && n.episode.is_some());
            let (id, name) = match named {
                Some(n) => (format!("{own}s{}", hash(&format!("{}:{}", files::plain(&n.title), n.year.unwrap_or(0)), 8)), match n.year { Some(y) => format!("{} ({y})", n.title), None => n.title }),
                None => (c.id.clone(), c.name.clone()),
            };
            if let Some(f) = self.film_at.get(&id) { self.films[*f].parts.push(i); continue }
            self.film_at.insert(id.clone(), self.films.len());
            self.films.push(Film { id, plain: plain(&name), name, group: c.group.clone(), parts: vec![i] });
        }
    }
    /// The same name in the same group is another address for the same channel.
    fn add(&mut self, own: &str, name: String, logo: Option<String>, group: String, tvg: String, link: Link) {
        // The address does not count: it usually contains a key that changes, and the saved ones would be lost.
        let id = format!("{own}{}", hash(&format!("{group}\n{name}"), 8));
        if let Some(c) = self.at.get(&id).map(|i| &mut self.channels[*i]) { if !c.links.contains(&link) { c.links.push(link) } c.logo = c.logo.take().or(logo); return }
        self.at.insert(id.clone(), self.channels.len());
        let film = !is_live(KIND, &link.url);
        self.channels.push(Channel { id, plain: plain(&name), name, logo, group, tvg, links: vec![link], film });
    }
    pub fn has_films(&self) -> bool { !self.films.is_empty() }
    fn has_live(&self) -> bool { self.films.is_empty() || self.channels.iter().any(|c| !c.film) }
    /// How it is stored among the add-ons. `url`: with `MARK` in front or without it.
    pub fn manifest(&self, url: &str, name: String) -> Result<Manifest> {
        let source = url.strip_prefix(MARK).unwrap_or(url);
        let extra = |groups: &[String]| json!([{ "name": "genre", "options": groups }, { "name": "search" }, { "name": "skip" }]);
        let mut catalogs = Vec::new();
        if self.has_live() { catalogs.push(json!({ "type": KIND, "id": "m3u", "name": name, "extra": extra(&self.groups) })) }
        if self.has_films() { catalogs.push(json!({ "type": FILES, "id": FILMS, "name": name, "extra": extra(&self.film_groups) })) }
        Ok(serde_json::from_value(json!({
            "id": format!("lista.{}", hash(source, 8)), "name": name, "description": format!("M3U · {}", self.channels.len()), "types": [KIND, FILES], "idPrefixes": [prefix(source)], "resources": ["catalog", "meta", "stream"],
            "catalogs": catalogs,
        }))?)
    }
    /// `kind`: channels, or films and series.
    pub fn catalog(&self, kind: &str, extra: &[(&str, &str)]) -> Vec<Meta> {
        let get = |k: &str| extra.iter().find(|e| e.0 == k).map(|e| e.1);
        let (group, skip) = (get("genre"), get("skip").and_then(|s| s.parse().ok()).unwrap_or(0));
        let words: Vec<String> = plain(get("search").unwrap_or("")).split_whitespace().map(Into::into).collect();
        let fits = |g: &str, plain: &str| group.is_none_or(|x| x == g) && words.iter().all(|w| plain.contains(w.as_str()));
        if kind == FILES { return self.films.iter().filter(|f| fits(&f.group, &f.plain)).skip(skip).take(PAGE).map(|f| self.film(f)).collect() }
        self.channels.iter().filter(|c| !c.film && fits(&c.group, &c.plain)).skip(skip).take(PAGE).map(Channel::meta).collect()
    }
    /// Positions of a group's channels that contain those words; with `only`, just those.
    pub fn find(&self, group: Option<&str>, search: &str, only: Option<&HashSet<String>>) -> Vec<usize> {
        let words: Vec<String> = plain(search).split_whitespace().map(Into::into).collect();
        (0..self.channels.len()).filter(|i| { let c = &self.channels[*i]; !c.film && group.is_none_or(|g| c.group == g) && only.is_none_or(|o| o.contains(&c.id)) && words.iter().all(|w| c.plain.contains(w.as_str())) }).collect()
    }
    /// Programmes with those words in the title, with the position of their channel: first what is on now and then by time.
    pub fn programs(&self, guide: &Guide, among: &[usize], search: &str, now: i64, max: usize) -> Vec<(usize, guide::Show)> {
        let words: Vec<String> = plain(search).split_whitespace().map(Into::into).collect();
        if words.is_empty() { return vec![] }
        let (mut seen, mut out) = (HashSet::new(), Vec::new());
        for &i in among {
            let c = &self.channels[i];
            let shows = guide.between(&c.tvg, &c.name, now, i64::MAX);
            // The same channel in HD and SD has the same programmes: one is enough.
            if shows.is_empty() || !seen.insert(shows.as_ptr() as usize) { continue }
            out.extend(shows.iter().filter(|s| { let t = plain(&s.title); words.iter().all(|w| t.contains(w.as_str())) }).map(|s| (i, s.clone())));
        }
        out.sort_by_key(|(i, s)| (s.start.max(now), *i));
        out.truncate(max);
        out
    }
    /// Position of a channel in the list.
    pub fn spot(&self, id: &str) -> Option<usize> { self.at.get(id).copied() }
    fn channel(&self, id: &str) -> Result<&Channel> { self.at.get(id).map(|i| &self.channels[*i]).ok_or_else(|| Error::Data("no longer in the list".into())) }
    /// The card of a film or series, with the poster the list gives.
    fn film(&self, f: &Film) -> Meta {
        Meta { id: f.id.clone(), kind: FILES.into(), name: f.name.clone(), poster: f.parts.iter().find_map(|i| self.channels[*i].logo.clone()), description: Some(f.group.clone()).filter(|g| !g.is_empty()), ..Default::default() }
    }
    pub fn meta(&self, id: &str) -> Result<Meta> {
        let Some(f) = self.film_at.get(id).map(|i| &self.films[*i]) else { return self.channel(id).map(Channel::meta) };
        let mut m = self.film(f);
        if is_series(id) {
            m.videos = f.parts.iter().map(|i| { let c = &self.channels[*i]; let e = files::parse(&c.name).and_then(|n| n.episode); Video { id: c.id.clone(), title: Some(c.name.clone()), season: e.map(|e| e.0), episode: e.map(|e| e.1), ..Default::default() } }).collect();
            m.videos.sort_by_key(|v| (v.season == Some(0), v.season, v.episode));
        }
        Ok(m)
    }
    pub fn streams(&self, id: &str) -> Result<Vec<Stream>> {
        let c = self.channel(id)?;
        Ok(c.links.iter().map(|l| Stream { name: Some(c.name.clone()), url: Some(l.url.clone()), behavior_hints: Hints { proxy_headers: ProxyHeaders { request: l.headers.clone() }, ..Default::default() }, ..Default::default() }).collect())
    }
}
impl Channel {
    /// False if it is a film or a stand-alone video from the list.
    pub fn live(&self) -> bool { !self.film }
    pub fn meta(&self) -> Meta {
        let logo = self.logo.as_ref().map(|l| format!("{}{LOGO}", l.split('#').next().unwrap_or(l)));
        Meta { id: self.id.clone(), kind: KIND.into(), name: self.name.clone(), poster: logo, description: Some(self.group.clone()).filter(|g| !g.is_empty()), ..Default::default() }
    }
}

/// Servers that give the list at `get.php` have the guide next to it.
fn panel(source: &str) -> Option<String> {
    let mut u = reqwest::Url::parse(source).ok().filter(|u| u.path().ends_with("/get.php"))?;
    let keep: Vec<(String, String)> = u.query_pairs().filter(|(k, _)| k == "username" || k == "password").map(|(k, v)| (k.into(), v.into())).collect();
    if keep.len() != 2 { return None }
    u.set_path(&u.path().replace("/get.php", "/xmltv.php"));
    u.query_pairs_mut().clear().extend_pairs(keep);
    Some(u.into())
}
fn prefix(source: &str) -> String { format!("{MARK}{}:", hash(source, 6)) }
/// Name of a list or a video without a title: the file's, or the server's.
fn title(url: &str) -> String {
    let Ok(u) = reqwest::Url::parse(url) else { return url.into() };
    let file = u.path_segments().and_then(|mut s| s.next_back().map(str::to_string)).unwrap_or_default();
    let stem = file.rsplit_once('.').map_or("", |f| f.0);
    if stem.is_empty() || matches!(stem, "get" | "index" | "playlist" | "master" | "live") { u.host_str().unwrap_or(url).to_string() } else { stem.replace(['_', '%'], " ") }
}

/// Lists already read, with a copy on disk to open the app without waiting.
type Kept<T> = tokio::sync::Mutex<HashMap<String, (Instant, T)>>;
pub struct Lists { dir: Option<PathBuf>, open: Kept<Arc<List>>, guides: Kept<Option<Arc<Guide>>> }
impl Lists {
    pub fn new(dir: Option<PathBuf>) -> Self { Self { dir, open: Default::default(), guides: Default::default() } }
    fn path(&self, source: &str) -> Option<PathBuf> { Some(self.dir.as_ref()?.join(format!("{}.m3u", hash(source, 16)))) }

    /// Adds the one at an address. Returns how to store it among the add-ons.
    pub async fn add(&self, http: &reqwest::Client, typed: &str) -> Result<(String, Manifest)> {
        let typed = typed.trim();
        let source = if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") };
        if !web(&source) || reqwest::Url::parse(&source).is_err() { return Err(Error::Data("invalid address".into())) }
        let list = self.download(http, &source).await?;
        let m = list.manifest(&source, title(&source))?;
        self.open.lock().await.insert(source.clone(), (Instant::now(), list));
        Ok((format!("{MARK}{source}"), m))
    }
    /// Adds the one from a file chosen by the user: a copy is stored.
    pub async fn add_file(&self, name: &str, bytes: Vec<u8>) -> Result<(String, Manifest)> {
        let name = Path::new(name).file_stem().map_or_else(|| "M3U".into(), |s| s.to_string_lossy().into_owned());
        let source = format!("{FILE}{}", hash(&name, 8));
        let bytes = Arc::new(bytes);
        let list = read(bytes.clone(), source.clone()).await?;
        let path = self.path(&source).ok_or_else(|| Error::Storage("no folder".into()))?;
        save(&path, &bytes).await.map_err(|e| Error::Storage(e.to_string()))?;
        let m = list.manifest(&source, name)?;
        self.open.lock().await.insert(source.clone(), (Instant::now(), list));
        Ok((format!("{MARK}{source}"), m))
    }
    pub fn forget(&self, url: &str) { if let Some(p) = url.strip_prefix(MARK).and_then(|s| self.path(s)) { let _ = std::fs::remove_file(p.with_extension("guia")); let _ = std::fs::remove_file(p); } }

    /// Guide of a list. `own`: the one set by the user, instead of the one the list gives. Nothing if it has none.
    pub async fn guide(&self, http: &reqwest::Client, url: &str, own: Option<&str>) -> Result<Option<Arc<Guide>>> {
        let source = url.strip_prefix(MARK).unwrap_or(url);
        let list = self.get(http, url).await?;
        let Some(from) = own.map(Into::into).or_else(|| list.guide.clone()) else { return Ok(None) };
        if !web(&from) { return Err(Error::Data("invalid address".into())) }
        let name = format!("{source}\n{from}");
        let mut open = self.guides.lock().await;
        let now = crate::time::now();
        // One that fails is not requested again for a while: some weigh hundreds of megabytes.
        if let Some((at, g)) = open.get(&name) && at.elapsed() < if g.is_some() { AGE } else { Duration::from_secs(600) } && g.as_ref().is_none_or(|g| g.until() > now) { return Ok(g.clone()) }
        let path = self.path(source).map(|p| p.with_extension("guia"));
        // The address it belongs to goes in front of the contents.
        let saved = match &path { Some(p) => tokio::fs::read(p).await.ok(), None => None };
        let old = saved.and_then(|b| { let mark = hash(&from, 16); serde_json::from_slice::<Guide>(b.strip_prefix(mark.as_bytes())?).ok() }).map(Arc::new);
        let age = match &path { Some(p) => tokio::fs::metadata(p).await.ok().and_then(|m| m.modified().ok()?.elapsed().ok()), None => None };
        if let Some(g) = &old && age.is_some_and(|a| a < AGE) && g.until() > now + 3600 { open.insert(name, (Instant::now(), old.clone())); return Ok(old) }
        let r = self.fetch_guide(http, &from, &list, now).await;
        let g = match r { Ok(g) => {
            if let (Some(p), Ok(b)) = (&path, serde_json::to_vec(&*g)) { let _ = save(p, &[hash(&from, 16).as_bytes(), &b].concat()).await; }
            Some(g)
        } Err(e) if old.is_none() => { open.insert(name, (Instant::now(), None)); return Err(e) } Err(_) => old };
        open.insert(name, (Instant::now(), g.clone()));
        Ok(g)
    }
    async fn fetch_guide(&self, http: &reqwest::Client, from: &str, list: &Arc<List>, now: i64) -> Result<Arc<Guide>> {
        use tokio::io::AsyncWriteExt;
        let bad = |e: std::io::Error| Error::Storage(e.to_string());
        let dir = self.dir.clone().unwrap_or_else(std::env::temp_dir);
        tokio::fs::create_dir_all(&dir).await.map_err(bad)?;
        // To disk and not to memory: a full guide does not fit on a phone.
        let file = dir.join(format!("{}.baja", hash(from, 16)));
        let got = async {
            let mut r = http.get(from).timeout(Duration::from_secs(300)).send().await?;
            if !r.status().is_success() { return Err(Error::Status(r.status().as_u16())) }
            let mut f = tokio::fs::File::create(&file).await.map_err(bad)?;
            let mut size = 0;
            while let Some(c) = r.chunk().await? { size += c.len(); if size > MAX_GUIDE { return Err(Error::TooLarge) } f.write_all(&c).await.map_err(bad)? }
            f.flush().await.map_err(bad)?;
            drop(f);
            let (list, file) = (list.clone(), file.clone());
            tokio::task::spawn_blocking(move || {
                let ids = list.channels.iter().map(|c| guide::key(&c.tvg)).filter(|k| !k.is_empty()).collect();
                let names = list.channels.iter().map(|c| guide::bare(&c.name)).filter(|k| !k.is_empty()).collect();
                Guide::open(&file, &ids, &names, now).map(Arc::new)
            }).await.map_err(|e| Error::Data(e.to_string()))?
        }.await;
        let _ = tokio::fs::remove_file(&file).await;
        got
    }

    async fn download(&self, http: &reqwest::Client, source: &str) -> Result<Arc<List>> {
        // A large list takes longer than a title's details.
        let r = http.get(source).timeout(Duration::from_secs(90)).send().await?;
        if !r.status().is_success() { return Err(Error::Status(r.status().as_u16())) }
        let bytes = Arc::new(http::read_limited(r, MAX_BODY).await?);
        let list = read(bytes.clone(), source.into()).await?;
        if let Some(p) = self.path(source) { let _ = save(&p, &bytes).await; }
        Ok(list)
    }
    pub async fn get(&self, http: &reqwest::Client, url: &str) -> Result<Arc<List>> {
        let source = url.strip_prefix(MARK).unwrap_or(url);
        // It waits for the one already being read instead of reading it twice.
        let mut open = self.open.lock().await;
        if let Some((at, l)) = open.get(source) && (at.elapsed() < AGE || source.starts_with(FILE)) { return Ok(l.clone()) }
        let path = self.path(source);
        let saved = match &path { Some(p) => tokio::fs::read(p).await.ok(), None => None };
        let fresh = source.starts_with(FILE) || match &path { Some(p) => tokio::fs::metadata(p).await.ok().and_then(|m| m.modified().ok()?.elapsed().ok()).is_some_and(|a| a < AGE), None => false };
        let old = match saved { Some(b) => read(b.into(), source.into()).await.ok(), None => None };
        let list = match old {
            Some(l) if fresh => l,
            _ if source.starts_with(FILE) => return Err(Error::Data("the list was opened on another device".into())),
            // Without a network the last one downloaded is valid.
            old => match self.download(http, source).await { Ok(l) => l, Err(e) => old.ok_or(e)? },
        };
        open.insert(source.into(), (Instant::now(), list.clone()));
        Ok(list)
    }
}
async fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() { tokio::fs::create_dir_all(d).await?; }
    tokio::fs::write(path, bytes).await
}
async fn read(bytes: Arc<Vec<u8>>, source: String) -> Result<Arc<List>> {
    tokio::task::spawn_blocking(move || List::parse(&String::from_utf8_lossy(&bytes), &source).map(Arc::new)).await.map_err(|e| Error::Data(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEXT: &str = "\u{feff}#EXTM3U x-tvg-url=\"http://epg\"\r\n#EXTINF:-1 tvg-id=\"a\" tvg-logo=\"https://l/a.png\" group-title=\"Noticias, 24 h;Otros\",Canal Uno, HD\r\n#EXTVLCOPT:http-user-agent=Tele/1\r\nhttps://v/uno.m3u8\r\n\
        #EXTINF:-1 group-title=\"Noticias, 24 h;Otros\",Canal Uno, HD\nhttps://v/uno-b.ts\n#EXTINF:-1,Cámara\n#EXTGRP:Playas\ncam/live.m3u8|User-Agent=X&Referer=https://r/\n#EXTINF:-1,Local\nfile:///C:/secreto.txt\n#EXTINF:-1,Raro\nrtmp://x/y\nhttps://v/suelto.mp4\n";

    #[test]
    fn reads_channels() {
        let l = List::parse(TEXT, "https://s.org/listas/mia.m3u").unwrap();
        // No local files and no other protocols.
        assert_eq!(l.channels.iter().map(|c| (c.name.as_str(), c.group.as_str(), c.links.len())).collect::<Vec<_>>(), [("Canal Uno, HD", "Noticias, 24 h", 2), ("Cámara", "Playas", 1), ("suelto", "", 1)]);
        assert_eq!(l.channels[0].links[0].headers["User-Agent"], "Tele/1");
        assert!(l.channels[0].links[1].headers.is_empty());
        assert_eq!((l.channels[1].links[0].url.as_str(), l.channels[1].links[0].headers.len()), ("https://s.org/listas/cam/live.m3u8", 2));
        assert_eq!(l.catalog(KIND, &[("search", "CAMARA")])[0].name, "Cámara");
        assert_eq!((l.catalog(KIND, &[("genre", "Playas")]).len(), l.catalog(KIND, &[("skip", "1")]).len()), (1, 1));
        let m = l.manifest("https://s.org/listas/mia.m3u", "mia".into()).unwrap();
        let first = &l.catalog(KIND, &[])[0];
        assert!(m.provides("stream", "tv", &first.id) && m.provides("meta", "tv", &first.id) && m.catalogs[0].is_browsable() && m.catalogs[0].supports("search"));
        assert_eq!(first.poster.as_deref(), Some("https://l/a.png#logo"));
        assert_eq!(l.streams(&first.id).unwrap().len(), 2);
    }
    #[test]
    fn films_apart() {
        let film = |n: &str, g: &str, p: &str| format!("#EXTINF:-1 tvg-logo=\"https://l/{p}.jpg\" group-title=\"{g}\",{n}\nhttp://s/{p}.mkv\n");
        let text = ["#EXTM3U\n#EXTINF:-1 group-title=\"Uno\",Canal\nhttp://s/live/1.ts\n".to_string(), film("ES - La nave (2020)", "Cine", "movie/1"), film("Rara S01 E02", "Series", "series/2"), film("Rara S01E01", "Series", "series/3"), film("Rara 2x01", "Series", "series/4")].concat();
        let l = List::parse(&text, "https://s.org/x.m3u").unwrap();
        assert_eq!((l.catalog(KIND, &[]).len(), l.groups.join(","), l.film_groups.join(","), l.find(None, "", None)), (1, "Uno".into(), "Cine,Series".into(), vec![0]));
        let v = l.catalog(FILES, &[]);
        assert_eq!(v.iter().map(|m| (m.name.as_str(), m.poster.as_deref().unwrap(), is_series(&m.id))).collect::<Vec<_>>(), [("ES - La nave (2020)", "https://l/movie/1.jpg", false), ("Rara", "https://l/series/2.jpg", true)]);
        let m = l.meta(&v[1].id).unwrap();
        assert_eq!(m.videos.iter().map(|v| (v.season.unwrap(), v.episode.unwrap())).collect::<Vec<_>>(), [(1, 1), (1, 2), (2, 1)]);
        assert!(l.streams(&m.videos[0].id).unwrap()[0].url.as_deref() == Some("http://s/series/3.mkv") && l.streams(&v[0].id).is_ok());
        let m = l.manifest("m3u:https://s.org/x.m3u", "x".into()).unwrap();
        assert!(m.catalogs.len() == 2 && m.provides("stream", FILES, &v[0].id) && m.id == l.manifest("https://s.org/x.m3u", "x".into()).unwrap().id);
        assert_eq!(List::parse(&["#EXTM3U\n", &film("Sola", "", "movie/1")].concat(), "https://s").unwrap().manifest("https://s", "x".into()).unwrap().catalogs.len(), 1);
    }
    #[test]
    fn other_shapes() {
        assert!(List::parse("<html>", "https://s").is_err() && List::parse("#EXTM3U\n", "https://s").is_err());
        let l = List::parse("#EXTM3U\n#EXT-X-TARGETDURATION:9\n#EXTINF:9,\nseg1.ts\n", "https://s.org/index.m3u8").unwrap();
        assert_eq!((l.channels.len(), l.channels[0].name.as_str(), l.channels[0].links[0].url.as_str()), (1, "s.org", "https://s.org/index.m3u8"));
        assert_eq!(info("-1 tvg-logo=\"sin cerrar,Nombre").1, "Nombre");
        assert!(is_live("tv", "http://s/live/u/p/1.ts") && is_live("tv", "http://s/1") && !is_live("tv", "http://s/movie/u/p/1.mkv?x") && !is_live("movie", "http://s/1.m3u8"));
        assert!(looks_like("http://s/get.php?username=a&type=m3u_plus") && looks_like("https://a.b/x.M3U8?k=1") && !looks_like("https://a.b/manifest.json") && !looks_like("https://a.b/m3u/manifest.json?m3u=1"));
    }
    #[tokio::test]
    async fn guide_of_a_list() {
        let dir = std::env::temp_dir().join(format!("lumbra-guia-{}", std::process::id()));
        let now = crate::time::now();
        let day = |t: i64| crate::time::iso(t)[..19].replace(['-', ':', 'T'], "");
        let xml = format!("<tv><programme start=\"{}\" stop=\"{}\" channel=\"uno\"><title>Ahora</title></programme><programme start=\"{}\" stop=\"{}\" channel=\"uno\"><title>Luego</title></programme></tv>", day(now - 600), day(now + 600), day(now + 600), day(now + 9000));
        let (base, log) = http::mock::serve(move |p, _| (200, if p.contains("lista") { "#EXTM3U\n#EXTINF:-1 tvg-id=\"Uno@HD\",Canal\nhttps://v/1.ts\n".into() } else { xml.clone() })).await;
        let client = http::client().unwrap();
        let lists = Lists::new(Some(dir.clone()));
        let (url, _) = lists.add(&client, &format!("{base}/lista.m3u")).await.unwrap();
        assert!(lists.guide(&client, &url, None).await.unwrap().is_none());
        let own = format!("{base}/guia.xml");
        let g = lists.guide(&client, &url, Some(&own)).await.unwrap().unwrap();
        let c = &lists.get(&client, &url).await.unwrap().channels[0];
        let (a, b) = g.at(&c.tvg, &c.name, now);
        assert_eq!((a.unwrap().title.as_str(), b.unwrap().title.as_str()), ("Ahora", "Luego"));
        let l = lists.get(&client, &url).await.unwrap();
        assert_eq!(l.programs(&g, &[0, 0], "LUEG", now, 9).iter().map(|p| (p.0, p.1.title.as_str())).collect::<Vec<_>>(), [(0, "Luego")]);
        assert!(l.programs(&g, &[0], "nada", now, 9).is_empty() && l.programs(&g, &[0], " ", now, 9).is_empty());
        // Next time it comes from disk.
        let asked = log.lock().unwrap().len();
        assert!(Lists::new(Some(dir.clone())).guide(&client, &url, Some(&own)).await.unwrap().is_some());
        assert_eq!(log.lock().unwrap().len(), asked);
        assert!(lists.guide(&client, &url, Some("file:///etc/x")).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!(panel("http://s:80/get.php?username=a&password=b&type=m3u").as_deref(), Some("http://s/xmltv.php?username=a&password=b"));
        assert_eq!(List::parse(TEXT.replace("http://epg", "https://e/g.xml.gz,https://otra").as_str(), "https://s").unwrap().guide.as_deref(), Some("https://e/g.xml.gz"));
    }
    #[tokio::test]
    async fn keeps_a_copy() {
        let dir = std::env::temp_dir().join(format!("lumbra-m3u-{}", std::process::id()));
        let (base, _) = http::mock::serve(|_, _| (200, "#EXTM3U\n#EXTINF:-1,Uno\nhttps://v/1.ts\n".into())).await;
        let client = http::client().unwrap();
        let (url, m) = Lists::new(Some(dir.clone())).add(&client, &format!("{base}/mia.m3u")).await.unwrap();
        assert_eq!((m.name.as_str(), m.description.as_deref()), ("mia", Some("M3U · 1")));
        // Another start, now with no server to ask.
        let again = Lists::new(Some(dir.clone()));
        let nowhere = reqwest::Client::builder().proxy(reqwest::Proxy::all("http://127.0.0.1:9").unwrap()).build().unwrap();
        assert_eq!(again.get(&nowhere, &url).await.unwrap().catalog(KIND, &[])[0].name, "Uno");
        let (file, _) = again.add_file("Mis canales.m3u", b"#EXTM3U\n#EXTINF:-1,Dos\nhttps://v/2.ts\n".to_vec()).await.unwrap();
        assert_eq!(Lists::new(Some(dir.clone())).get(&nowhere, &file).await.unwrap().catalog(KIND, &[])[0].name, "Dos");
        again.forget(&file);
        assert!(Lists::new(Some(dir.clone())).get(&nowhere, &file).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
