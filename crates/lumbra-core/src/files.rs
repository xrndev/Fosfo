//! Which title a file is, from its name: "Harry Potter [HDTV 1080p][Cap.101].mkv".
use crate::addon::{Meta, Video};
use crate::lang::fold;
use serde::{Deserialize, Serialize};

/// `series` without `episode`: a whole season, that of `season` if it says so.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Named { pub title: String, pub year: Option<u32>, pub series: bool, pub season: Option<u32>, pub episode: Option<(u32, u32)> }

const VIDEO: [&str; 10] = ["mkv", "mp4", "avi", "m4v", "mov", "ts", "webm", "wmv", "mpg", "m2ts"];
/// The title ends at the first of these words.
const TAGS: [&str; 62] = ["2160p", "1440p", "1080p", "1080i", "720p", "576p", "480p", "4k", "uhd", "hdtv", "hdrip", "bluray", "blu", "bdremux", "remux", "bdrip", "brrip", "dvdrip", "dvd", "web", "webdl", "webrip", "hdcam", "microhd", "x264", "x265", "h264", "h265", "hevc", "avc", "av1", "xvid", "divx", "hdr", "hdr10", "dv", "imax", "remastered", "proper", "repack", "extended", "unrated",
    "multi", "dual", "castellano", "latino", "español", "spanish", "english", "vose", "subs", "dts", "ac3", "eac3", "aac", "ddp5", "atmos", "truehd", "nf", "amzn", "dsnp", "complete"];

/// Nothing if it does not look like a video's name: an ordinary folder stays as it is.
pub fn parse(name: &str) -> Option<Named> {
    let name = name.trim();
    let (name, mut sure) = match name.rsplit_once('.') { Some((n, e)) if VIDEO.contains(&e.to_lowercase().as_str()) => (n, true), _ => (name, false) };
    // Uploaders often sign at the front: "[Group] Title" or "www.site.com - Title".
    let mut name = name;
    while let Some((_, rest)) = name.strip_prefix('[').and_then(|n| n.split_once(']')) { if rest.trim().is_empty() { break } name = rest.trim_start() }
    if let Some((site, rest)) = name.split_once(" - ") && site.to_lowercase().starts_with("www.") { name = rest }
    // Lists put the language at the front: "ES - Title", "|ES| Title".
    let bare = name.trim_start_matches(['|', '┃', ' ']);
    if let Some((code, rest)) = bare.split_once(" - ").or_else(|| bare.split_once('|')).or_else(|| bare.split_once('┃')) && (2..=3).contains(&code.trim().len()) && code.trim().bytes().all(|b| b.is_ascii_uppercase()) && !rest.trim().is_empty() { name = rest.trim_start() }
    let spaced = name.contains(' ');
    let text: String = name.chars().map(|c| if c == '_' || c == '.' && !spaced { ' ' } else { c }).collect();
    let mut out = Named::default();
    let mut end = text.len();
    let mut year_at = None;
    let mut words = Vec::new();
    let mut from = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        if c.is_alphanumeric() || c == '\'' { from.get_or_insert(i); } else if let Some(f) = from.take() { words.push((f, &text[f..i])) }
    }
    for (n, (at, w)) in words.iter().enumerate() {
        let low = w.to_lowercase();
        let number = |s: &str| if s.is_empty() || s.len() > 4 { None } else { s.parse::<u32>().ok() };
        let next = words.get(n + 1).and_then(|w| number(w.1));
        let found = pair(&low).map(|(s, e)| (s, Some(e)))
            .or_else(|| low.strip_prefix('s').and_then(number).filter(|s| *s < 60 && low.len() > 2).map(|s| (s, None)))
            .or_else(|| (matches!(low.as_str(), "temporada" | "season" | "saison" | "stagione" | "staffel")).then_some(next).flatten().map(|s| (s, None)))
            // "Cap.101" is the first of season one.
            .or_else(|| (low == "cap").then_some(next).flatten().filter(|n| *n > 100).map(|n| (n / 100, Some(n % 100))));
        if let Some((s, e)) = found {
            (out.series, sure) = (true, true);
            out.season = out.season.or(Some(s));
            if let (None, Some(e)) = (out.episode, e) { out.episode = Some((s, e)) }
            if n > 0 { end = end.min(*at) }
        } else if let (Some(s), None, Some(e)) = (out.season, out.episode, low.strip_prefix('e').and_then(number)) {
            // «S01 E02».
            out.episode = Some((s, e));
        } else if n > 0 && number(&low).is_some_and(|y| (1900..2100).contains(&y) && low.len() == 4) && *at < end {
            // The last one counts: "2001 Una odisea del espacio 1968", "Blade Runner 2049 (2017)".
            (out.year, year_at, sure) = (number(&low), Some(*at), true);
        } else if TAGS.contains(&low.as_str()) { sure = true; if n > 0 { end = end.min(*at) } }
    }
    if let Some(y) = year_at { end = end.min(y) }
    // What is between square brackets is never the title.
    if let Some(i) = text[..end].find('[').filter(|i| *i > 0) { end = i }
    out.title = text[..end].trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '!' | '?' | '¿' | '¡')).to_string();
    (sure && !out.title.is_empty()).then_some(out)
}
/// «s01e02», «1x02».
fn pair(w: &str) -> Option<(u32, u32)> {
    let (a, b) = match w.strip_prefix('s') { Some(r) => r.split_once('e')?, None => w.split_once('x')? };
    let b: &str = b.split(|c: char| !c.is_ascii_digit()).next()?;
    let ok = |s: &str| (1..=3).contains(&s.len()).then(|| s.parse().ok()).flatten();
    Some((ok(a).filter(|s: &u32| *s < 60)?, ok(b)?))
}
/// For comparing titles: without accents, punctuation or capitals.
pub fn plain(s: &str) -> String { s.chars().map(fold).filter(|c| c.is_alphanumeric()).collect() }

/// Setting with what the user has corrected: the title of each `fix_key`, or nothing if it is none.
pub const FIXES: &str = "file-fixes";
/// What a correction is recorded under: it covers all the episodes of the same series.
pub fn fix_key(name: &str) -> String { parse(name).map_or_else(|| format!("={}", name.trim()), |n| format!("{}:{}:{}", n.series, plain(&n.title), n.year.unwrap_or(0))) }

/// A file with the poster and data of its title. It is still opened by its own id.
pub fn dressed(file: Meta, n: &Named, work: Meta) -> Meta {
    let name = match n.episode { Some((s, e)) => format!("{} {s}×{e:02}", work.name), None => work.name };
    Meta { file: Some(file.name), id: file.id, kind: file.kind, videos: file.videos, name, twin: Some((work.kind, work.id)), poster: work.poster.or(file.poster), background: work.background, description: work.description, release_info: work.release_info, imdb_rating: work.imdb_rating, genres: work.genres, cast: work.cast, ..Default::default() }
}

/// At the front of the id of a series that is in several files. Which ones they are is also stored under that id.
pub const GROUP: &str = "grupo:";
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Part { pub id: String, pub name: String, pub season: Option<u32>, pub episode: Option<u32> }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Group { pub work: (String, String), pub parts: Vec<Part> }

/// The files of the same title share an id even if some are added or deleted.
pub fn group_id(file: &str, work: &str) -> String { format!("{GROUP}{}:{work}", file.split_once(':').map_or("", |f| f.0)) }

/// Episodes in those files, in order. `found`: the videos of each one. `known`: those of the series, for their titles.
pub fn episodes(found: Vec<(Part, Vec<Video>)>, known: &[Video]) -> Vec<Video> {
    let mut out = Vec::new();
    for (p, videos) in found {
        let alone = videos.len() == 1;
        for (i, v) in videos.into_iter().enumerate() {
            let name = v.title.clone().unwrap_or_else(|| p.name.clone());
            let (season, episode) = p.season.zip(p.episode).filter(|_| alone)
                .or_else(|| parse(&name).and_then(|n| n.episode))
                .or_else(|| v.season.filter(|s| *s > 0).zip(v.episode))
                .unwrap_or((p.season.unwrap_or(0), i as u32 + 1));
            let k = known.iter().find(|k| k.season == Some(season) && k.episode == Some(episode));
            out.push(Video { id: v.id, title: k.and_then(|k| k.title.clone()).or(Some(name)), season: Some(season), episode: Some(episode), released: k.and_then(|k| k.released.clone()), thumbnail: k.and_then(|k| k.thumbnail.clone()).or(v.thumbnail), overview: k.and_then(|k| k.overview.clone()) });
        }
    }
    out.sort_by_key(|v| (v.season == Some(0), v.season, v.episode));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let p = |s: &str| parse(s).map(|n| (n.title, n.year, n.series, n.episode));
        let film = |t: &str, y| Some((t.to_string(), y, false, None));
        let show = |t: &str, e| Some((t.to_string(), None, true, e));
        assert_eq!(p("Harry Potter [HDTV 1080p][Cap.101].mkv"), show("Harry Potter", Some((1, 1))));
        assert_eq!(p("The Odyssey (2026) 2160p 4K Blu-ray Remux IMAX BDRemux DV HDR HEVC DTS-HD.MA.5.1 Español Latino [KukiG].mkv"), film("The Odyssey", Some(2026)));
        assert_eq!(p("Blade.Runner.2049.2017.1080p.BluRay.x264-GRP.mkv"), film("Blade Runner 2049", Some(2017)));
        assert_eq!(p("2001 A Space Odyssey 1968 720p"), film("2001 A Space Odyssey", Some(1968)));
        assert_eq!(p("[Grupo] Una Serie - S02E13 [1080p].mkv"), show("Una Serie", Some((2, 13))));
        assert_eq!(p("Dr. No (1962).avi"), film("Dr. No", Some(1962)));
        assert_eq!(p("Una.Serie.S01.COMPLETE.720p.WEB"), show("Una Serie", None));
        assert_eq!(p("Una serie 3x07 castellano"), show("Una serie", Some((3, 7))));
        assert_eq!(p("www.sitio.com - Película Rara.mp4"), film("Película Rara", None));
        assert_eq!(p("300.mkv"), film("300", None));
        assert_eq!(parse("Una.Serie.S01.COMPLETE.720p.WEB").unwrap().season, Some(1));
        assert_eq!((parse("ES - Una Serie S01 E02").unwrap(), parse("|EN| La nave (2020)").unwrap()), (Named { title: "Una Serie".into(), series: true, season: Some(1), episode: Some((1, 2)), ..Default::default() }, Named { title: "La nave".into(), year: Some(2020), ..Default::default() }));
        assert!(p("Downloads").is_none() && p("Fotos del verano").is_none() && p("").is_none() && p("[].mkv").is_none());
    }
    #[test]
    fn joins_the_files_of_a_series() {
        let v = |id: &str, t: Option<&str>| Video { id: id.into(), title: t.map(Into::into), ..Default::default() };
        let part = |id: &str, s, e| Part { id: id.into(), name: format!("{id}.mkv"), season: s, episode: e };
        let known = [Video { id: "tt1:1:2".into(), title: Some("El faro".into()), season: Some(1), episode: Some(2), ..Default::default() }];
        let all = episodes(vec![
            (part("n:9", Some(2), Some(1)), vec![v("n:9:0", Some("Serie.S02E01.mkv"))]),
            (part("n:1", Some(1), None), vec![v("n:1:0", Some("Serie.S01E02.mkv")), v("n:1:1", Some("Serie.S01E01.mkv")), v("n:1:2", Some("extras.mkv"))]),
        ], &known);
        assert_eq!(all.iter().map(|v| (v.id.as_str(), v.season.unwrap(), v.episode.unwrap())).collect::<Vec<_>>(), [("n:1:1", 1, 1), ("n:1:0", 1, 2), ("n:1:2", 1, 3), ("n:9:0", 2, 1)]);
        assert_eq!(all[1].title.as_deref(), Some("El faro"));
        assert_eq!(group_id("nube:12", "tt1"), group_id("nube:7", "tt1"));
    }
}
