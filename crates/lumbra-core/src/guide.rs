//! Programme guide for the M3U lists, in XMLTV format: what each channel is showing now and next.
use crate::{Error, Result};
use quick_xml::events::{BytesStart, Event};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

/// Decompressed it cannot exceed this.
const MAX: u64 = 3 << 30;
const MAX_SHOWS: usize = 400_000;
/// Days kept ahead.
const AHEAD: i64 = 2 * 86_400;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Show { pub start: i64, pub end: i64, pub title: String }
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Guide {
    shows: HashMap<String, Vec<Show>>,
    /// Channels that only match by name, and their key in `shows`.
    named: HashMap<String, String>,
}

/// "La1.es@SD" and "la1.es" are the same channel.
pub fn key(id: &str) -> String { id.split('@').next().unwrap_or("").trim().to_lowercase() }
/// Name of a channel without what changes from one list to another: "Canal Uno HD (1080p)" is "canaluno".
pub fn bare(name: &str) -> String {
    let mut depth = 0;
    let open: String = name.chars().filter(|c| match c { '(' | '[' => { depth += 1; false } ')' | ']' => { depth -= 1; false } _ => depth <= 0 }).map(crate::lang::fold).collect();
    open.split(|c: char| !c.is_alphanumeric()).filter(|w| !matches!(*w, "hd" | "fhd" | "uhd" | "4k" | "sd" | "hevc" | "h265" | "1080p" | "720p")).collect()
}
/// "20261229213000 +0100". Without a zone, it is universal time.
fn time(t: &str) -> Option<i64> {
    let (d, zone) = t.trim().split_once(' ').unwrap_or((t.trim(), ""));
    if d.len() < 12 || !d.bytes().all(|b| b.is_ascii_digit()) { return None }
    let at = crate::time::parse(&format!("{}-{}-{}T{}:{}:{}", &d[..4], &d[4..6], &d[6..8], &d[8..10], &d[10..12], d.get(12..14).unwrap_or("00")))?;
    let z = zone.trim();
    let n = |a, b| z.get(a..b).and_then(|s: &str| s.parse::<i64>().ok()).unwrap_or(0);
    let off = n(1, 3) * 3600 + n(3, 5) * 60;
    Some(if z.starts_with('-') { at + off } else { at - off })
}

impl Guide {
    /// What is on now and what is next.
    pub fn at(&self, tvg: &str, name: &str, now: i64) -> (Option<&Show>, Option<&Show>) {
        let v = self.of(tvg, name);
        let i = v.partition_point(|s| s.end <= now);
        match v.get(i) { Some(s) if s.start <= now => (Some(s), v.get(i + 1)), s => (None, s) }
    }
    fn of(&self, tvg: &str, name: &str) -> &[Show] { self.shows.get(&key(tvg)).or_else(|| self.shows.get(self.named.get(&bare(name))?)).map_or(&[], Vec::as_slice) }
    /// What is on between two moments, including what had already started.
    pub fn between(&self, tvg: &str, name: &str, from: i64, to: i64) -> &[Show] {
        let v = self.of(tvg, name);
        let i = v.partition_point(|s| s.end <= from);
        &v[i..i + v[i..].partition_point(|s| s.start < to)]
    }
    pub fn is_empty(&self) -> bool { self.shows.is_empty() }
    /// How far half of the channels reach: past that moment another one has to be downloaded.
    pub fn until(&self) -> i64 {
        let mut ends: Vec<i64> = self.shows.values().filter_map(|v| v.last()).map(|s| s.end).collect();
        ends.sort_unstable();
        ends.get(ends.len() / 2).copied().unwrap_or(0)
    }
    /// Reads a file, compressed or not. It only keeps the requested channels: `ids` passed through `key` and `names` through `bare`.
    pub fn open(path: &Path, ids: &HashSet<String>, names: &HashSet<String>, now: i64) -> Result<Self> {
        let bad = |e: std::io::Error| Error::Data(e.to_string());
        let mut f = BufReader::new(std::fs::File::open(path).map_err(bad)?);
        if f.fill_buf().map_err(bad)?.starts_with(&[0x1f, 0x8b]) { Self::read(BufReader::new(flate2::read::MultiGzDecoder::new(f).take(MAX)), ids, names, now) } else { Self::read(f.take(MAX), ids, names, now) }
    }
    pub fn read(from: impl BufRead, ids: &HashSet<String>, names: &HashSet<String>, now: i64) -> Result<Self> {
        let mut xml = quick_xml::Reader::from_reader(from);
        // Many guides are made by hand and are not closed properly.
        xml.config_mut().check_end_names = false;
        let mut out = Self::default();
        let mut wanted: HashSet<String> = HashSet::new();
        let (mut channel, mut show, mut into) = (String::new(), None::<(String, Show)>, None::<String>);
        let (mut buf, mut total) = (Vec::new(), 0);
        let attr = |e: &BytesStart, k: &str| e.try_get_attribute(k).ok().flatten().map(|a| unescape(&String::from_utf8_lossy(&a.value))).unwrap_or_default();
        loop {
            buf.clear();
            match xml.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => match e.name().as_ref() {
                    b"channel" => { channel = key(&attr(&e, "id")); if ids.contains(&channel) { wanted.insert(channel.clone()); } }
                    b"display-name" if !channel.is_empty() => into = Some(String::new()),
                    b"programme" => {
                        let c = key(&attr(&e, "channel"));
                        let (start, end) = (time(&attr(&e, "start")), time(&attr(&e, "stop")));
                        show = start.filter(|s| *s < now + AHEAD && end.is_none_or(|e| e > now - 3600) && (wanted.contains(&c) || ids.contains(&c))).map(|start| (c, Show { start, end: end.unwrap_or(0), title: String::new() }));
                    }
                    b"title" if show.as_ref().is_some_and(|s| s.1.title.is_empty()) => into = Some(String::new()),
                    _ => {}
                },
                Ok(Event::Text(t)) => if let Some(s) = &mut into { s.push_str(&String::from_utf8_lossy(&t)) },
                Ok(Event::CData(t)) => if let Some(s) = &mut into { s.push_str(&String::from_utf8_lossy(&t).replace('&', "&amp;")) },
                Ok(Event::GeneralRef(r)) => if let Some(s) = &mut into { s.push_str(&format!("&{};", String::from_utf8_lossy(&r))) },
                Ok(Event::End(e)) => match e.name().as_ref() {
                    b"display-name" => if let Some(n) = into.take().map(|n| bare(&unescape(&n))) && names.contains(&n) { wanted.insert(channel.clone()); out.named.entry(n).or_insert_with(|| channel.clone()); },
                    b"title" => if let (Some(t), Some(s)) = (into.take(), &mut show) { s.1.title = unescape(&t).trim().chars().take(160).collect() },
                    b"channel" => channel.clear(),
                    b"programme" => if let Some((c, s)) = show.take().filter(|s| !s.1.title.is_empty()) { out.shows.entry(c).or_default().push(s); total += 1; if total >= MAX_SHOWS { break } },
                    _ => {}
                },
                Ok(Event::Eof) => break,
                Ok(_) => {}
                // A truncated guide is valid as far as it goes.
                Err(_) if total > 0 => break,
                Err(e) => return Err(Error::Data(format!("guide: {e}"))),
            }
        }
        for v in out.shows.values_mut() {
            v.sort_by_key(|s| s.start);
            v.dedup_by_key(|s| s.start);
            for i in 0..v.len() { let next = v.get(i + 1).map(|n| n.start); if v[i].end <= v[i].start { v[i].end = next.unwrap_or(v[i].start + 3600) } }
        }
        if out.shows.is_empty() { return Err(Error::Data("the guide does not include these channels".into())) }
        Ok(out)
    }
}
fn unescape(s: &str) -> String { quick_xml::escape::unescape(s).map_or_else(|_| s.to_string(), Into::into) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn now_and_next() {
        let xml = r#"<?xml version="1.0"?><!DOCTYPE tv SYSTEM "xmltv.dtd"><tv><channel id="Uno.es"><display-name>Canal Uno</display-name></channel><channel id="x9"><display-name lang="es">Cámara &amp; Más HD</display-name></channel><channel id="otro"><display-name>Otro</display-name></channel>
            <programme start="20261229210000 +0100" stop="20261229220000 +0100" channel="Uno.es"><title lang="es">Noticias &amp; más</title><title>News</title><desc>x</desc></programme>
            <programme start="20261229220000 +0100" channel="Uno.es"><title><![CDATA[Cine & noche]]></title></programme>
            <programme start="20261229200000" stop="20261229210000" channel="x9"><title>Mar</title></programme><programme start="20261229200000" stop="20261229210000" channel="otro"><title>No</title></programme>
            <programme start="20200101000000" stop="20200101010000" channel="Uno.es"><title>Viejo</title></programme></tv>"#;
        let now = crate::time::parse("2026-12-29T20:30:00").unwrap();
        let (ids, names) = (HashSet::from([key("Uno.es@SD")]), HashSet::from([bare("Camara & mas (1080p) [Geo]")]));
        let g = Guide::read(xml.as_bytes(), &ids, &names, now).unwrap();
        let t = |x: (Option<&Show>, Option<&Show>)| (x.0.map(|s| s.title.clone()), x.1.map(|s| s.title.clone()));
        assert_eq!(t(g.at("uno.ES@HD", "", now)), (Some("Noticias & más".into()), Some("Cine & noche".into())));
        assert_eq!(t(g.at("", "CÁMARA & MÁS FHD", now)), (Some("Mar".into()), None));
        assert_eq!(t(g.at("otro", "Otro", now)), (None, None));
        assert_eq!(g.at("uno.es", "", now + 3600).0.unwrap().end, now + 1800 + 3600);
        let titles = |a, b| g.between("uno.es", "", a, b).iter().map(|s| s.title.as_str()).collect::<Vec<_>>();
        assert_eq!(titles(now, now + 1800), ["Noticias & más"]);
        assert_eq!(titles(now, now + 1801), ["Noticias & más", "Cine & noche"]);
        assert!(titles(now + 9000, now + 9999).is_empty());
        assert!(Guide::read(&b"<html>no</html>"[..], &ids, &names, now).is_err());
    }
}
