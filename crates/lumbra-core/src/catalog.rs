//! Our own catalogue: what there is to watch, with data from Cinemeta, and its titles and synopses in the user's language, from Wikidata and Wikipedia.
//! It does not know which platform each title is on: that comes from the add-ons each user installs.
use crate::addon::Meta;
use crate::sagas::is_id;
use crate::store::Store;
use crate::{Error, Result, files, http, time};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Actors stored for each title.
pub const CAST: usize = 24;
const PAGE: usize = 50;
const DAY: i64 = 86_400;
/// A week and a half: running series keep adding episodes.
const AGE: i64 = 10 * DAY;
/// Titles per Wikidata query.
const BATCH: usize = 120;
const LANGUAGES: [&str; 13] = ["en", "es", "pt", "fr", "it", "de", "pl", "nl", "tr", "ru", "ar", "hi", "ja"];
/// Cinemeta genres with their name in each language of `LANGUAGES`.
const GENRES: [[&str; 13]; 22] = [
    ["Action", "Acción", "Ação", "Action", "Azione", "Action", "Akcja", "Actie", "Aksiyon", "Боевик", "أكشن", "एक्शन", "アクション"],
    ["Adventure", "Aventura", "Aventura", "Aventure", "Avventura", "Abenteuer", "Przygodowe", "Avontuur", "Macera", "Приключения", "مغامرة", "रोमांच", "アドベンチャー"],
    ["Animation", "Animación", "Animação", "Animation", "Animazione", "Animation", "Animacja", "Animatie", "Animasyon", "Мультфильмы", "رسوم متحركة", "एनिमेशन", "アニメーション"],
    ["Biography", "Biografía", "Biografia", "Biographie", "Biografico", "Biografie", "Biograficzne", "Biografie", "Biyografi", "Биография", "سيرة ذاتية", "जीवनी", "伝記"],
    ["Comedy", "Comedia", "Comédia", "Comédie", "Commedia", "Komödie", "Komedia", "Komedie", "Komedi", "Комедия", "كوميديا", "कॉमेडी", "コメディ"],
    ["Crime", "Crimen", "Crime", "Policier", "Crimine", "Krimi", "Kryminał", "Misdaad", "Suç", "Криминал", "جريمة", "अपराध", "犯罪"],
    ["Documentary", "Documental", "Documentário", "Documentaire", "Documentario", "Dokumentarfilm", "Dokument", "Documentaire", "Belgesel", "Документальный", "وثائقي", "वृत्तचित्र", "ドキュメンタリー"],
    ["Drama", "Drama", "Drama", "Drame", "Drammatico", "Drama", "Dramat", "Drama", "Dram", "Драма", "دراما", "ड्रामा", "ドラマ"],
    ["Family", "Familiar", "Família", "Famille", "Famiglia", "Familie", "Familijne", "Familie", "Aile", "Семейный", "عائلي", "पारिवारिक", "ファミリー"],
    ["Fantasy", "Fantasía", "Fantasia", "Fantastique", "Fantasy", "Fantasy", "Fantasy", "Fantasy", "Fantastik", "Фэнтези", "فانتازيا", "फ़ैंटेसी", "ファンタジー"],
    ["History", "Historia", "História", "Histoire", "Storico", "Historie", "Historyczne", "Geschiedenis", "Tarih", "История", "تاريخي", "इतिहास", "歴史"],
    ["Horror", "Terror", "Terror", "Horreur", "Horror", "Horror", "Horror", "Horror", "Korku", "Ужасы", "رعب", "हॉरर", "ホラー"],
    ["Mystery", "Misterio", "Mistério", "Mystère", "Mistero", "Mystery", "Tajemnica", "Mysterie", "Gizem", "Детектив", "غموض", "रहस्य", "ミステリー"],
    ["Romance", "Romance", "Romance", "Romance", "Romantico", "Liebesfilm", "Romans", "Romantiek", "Romantik", "Мелодрама", "رومانسي", "रोमांस", "ロマンス"],
    ["Sci-Fi", "Ciencia ficción", "Ficção científica", "Science-fiction", "Fantascienza", "Science-Fiction", "Science fiction", "Sciencefiction", "Bilim kurgu", "Фантастика", "خيال علمي", "साइंस फ़िक्शन", "SF"],
    ["Sport", "Deporte", "Esporte", "Sport", "Sport", "Sport", "Sport", "Sport", "Spor", "Спорт", "رياضة", "खेल", "スポーツ"],
    ["Thriller", "Suspense", "Suspense", "Thriller", "Thriller", "Thriller", "Thriller", "Thriller", "Gerilim", "Триллер", "إثارة", "थ्रिलर", "スリラー"],
    ["War", "Bélica", "Guerra", "Guerre", "Guerra", "Krieg", "Wojenne", "Oorlog", "Savaş", "Военный", "حرب", "युद्ध", "戦争"],
    ["Western", "Wéstern", "Faroeste", "Western", "Western", "Western", "Western", "Western", "Western", "Вестерн", "غرب أمريكي", "वेस्टर्न", "西部劇"],
    ["Reality-TV", "Telerrealidad", "Reality show", "Téléréalité", "Reality", "Reality-TV", "Reality show", "Realityserie", "Reality şov", "Реалити-шоу", "تلفزيون الواقع", "रियलिटी शो", "リアリティ番組"],
    ["Talk-Show", "Entrevistas", "Talk show", "Talk-show", "Talk show", "Talkshow", "Talk-show", "Talkshow", "Talk şov", "Ток-шоу", "برنامج حواري", "टॉक शो", "トーク番組"],
    ["Game-Show", "Concursos", "Game show", "Jeu télévisé", "Quiz e giochi", "Spielshow", "Teleturniej", "Spelprogramma", "Yarışma", "Телеигра", "مسابقات", "गेम शो", "クイズ番組"],
];
/// Only series exist for these.
const ONLY_SERIES: [&str; 3] = ["Reality-TV", "Talk-Show", "Game-Show"];
/// Those a child can watch, as long as the age rating also allows it.
const FOR_KIDS: [&str; 2] = ["Family", "Animation"];

/// Genres, as code and name in the requested language.
pub fn genres(language: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = GENRES.iter().map(|g| (g[0].to_string(), genre(g[0], language))).collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}
/// Name of a genre; the code itself if unknown.
pub fn genre(code: &str, language: &str) -> String {
    let l = LANGUAGES.iter().position(|l| *l == language).unwrap_or(0);
    GENRES.iter().find(|g| g[0] == code).map_or(code, |g| g[l]).into()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort { #[default] Popular, Score, Newest }
/// What is asked for when browsing the catalogue. Whatever is missing does not filter.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub series: Option<bool>, pub genre: Option<String>, pub years: Option<(u32, u32)>, pub score: Option<u8>, pub sort: Sort,
    /// Only films and series for children.
    pub kids: bool,
}

/// What the add-ons' details lack, in the user's language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Details {
    pub title: String, pub overview: String, pub similar: Vec<Similar>,
    /// Code and name.
    pub genres: Vec<(String, String)>,
    /// IMDb rating.
    pub rating: Option<String>,
    /// Main actors.
    pub cast: Vec<String>,
    /// The similar titles came from the genre alone: it is worth asking again soon.
    #[serde(default)] pub partial: bool,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Similar { pub id: String, pub kind: String, pub name: String, pub poster: Option<String>, pub background: Option<String>, pub year: String, pub overview: String, pub kids: bool,
    /// Codes of its genres.
    #[serde(default)] pub genres: Vec<String>, #[serde(default)] pub rating: Option<String> }
impl Similar {
    pub fn meta(&self) -> Meta { Meta { id: self.id.clone(), kind: self.kind.clone(), name: self.name.clone(), poster: self.poster.clone(), background: self.background.clone(), description: Some(self.overview.clone()), release_info: Some(self.year.clone()), imdb_rating: self.rating.clone(), ..Default::default() } }
}
/// A title in another language, with its TMDB id for the plugins that search by it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Localized { pub tmdb: String, pub title: String, pub overview: String }

/// Title from the catalogue, with what is needed to compare it with others.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Film { meta: Meta, directors: Vec<String>, released: String }
impl Film {
    fn read(v: &Value) -> Option<Self> {
        let mut meta: Meta = serde_json::from_value(v.clone()).ok().filter(|m: &Meta| is_id(&m.id, "tt") && !m.name.is_empty())?;
        // The episodes take a lot of space and are not used here.
        meta.videos = vec![];
        let directors = v["director"].as_array().into_iter().flatten().filter_map(|d| d.as_str().map(Into::into)).collect();
        Some(Self { meta, directors, released: v["released"].as_str().unwrap_or("").chars().take(10).collect() })
    }
    fn has(&self, genre: &str) -> bool { self.meta.genres.iter().any(|g| g == genre) }
    fn year(&self) -> Option<u32> { self.meta.release_info.as_deref()?.get(..4)?.parse().ok() }
    fn score(&self) -> f64 { self.meta.imdb_rating.as_deref().and_then(|r| r.parse().ok()).unwrap_or(0.0) }
    /// How similar it is to another: genres and people in common, and to some extent the period.
    fn likeness(&self, o: &Self) -> f64 {
        let (a, b) = (&self.meta.genres, &o.meta.genres);
        let both = a.iter().filter(|g| b.contains(g)).count() as f64;
        let all = (a.len() + b.len()) as f64 - both;
        let people = self.directors.iter().filter(|d| o.directors.contains(d)).count() + self.meta.cast.iter().filter(|c| o.meta.cast.contains(c)).count();
        let apart = self.year().zip(o.year()).map_or(30, |(a, b)| a.abs_diff(b));
        if both == 0.0 { return people.min(2) as f64 * 0.4 }
        both / all.max(1.0) + people.min(2) as f64 * 0.4 + 0.25 * (1.0 - f64::from(apart.min(30)) / 30.0) + o.score() / 50.0
    }
}

// Age ratings on Wikidata: MPA, FSK, ICAA and BBFC. Those suitable for a child and those that are not; the ones in between say nothing.
const FIT: [&str; 5] = ["Q18665330", "Q20644795", "Q20644794", "Q23817729", "Q23301853"];
const UNFIT: [&str; 20] = ["Q18665344", "Q18665339", "Q18665349", "Q47274658", "Q20644796", "Q20644797", "Q20644798", "Q4550895", "Q23301856", "Q23301855", "Q4557532", "Q47542339", "Q104657801", "Q7274429", "Q23817740",
    "Q23817741", "Q23837002", "Q23926014", "Q23817742", "Q23925995"];
/// Children's series.
const CHILDREN: &str = "Q1273568";

/// Wikidata genres so broad that they say nothing: action, drama, comedy, thriller, animation…
const BROAD: [&str; 30] = ["Q1361932", "Q652256", "Q1919632", "Q17013749", "Q188473", "Q471839", "Q130232", "Q157443", "Q319221", "Q200092", "Q2484376", "Q959790", "Q2975633", "Q1054574", "Q157394", "Q21401869", "Q1366112", "Q5398426", "Q622548", "Q24925", "Q1535153", "Q202866", "Q581714", "Q859369", "Q132311", "Q182015", "Q1257444", "Q645928", "Q93204", "Q8261"];
/// Wikidata limits each user's computing time: no more than two heavy queries are made at once.
static HEAVY: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// Title that has something in common with another, and how much of each thing.
#[derive(Debug, Default)]
struct Near { id: String, name: String, known: f64, year: Option<u32>, series: bool, makers: f64, saga: f64, topics: f64, genres: f64, cast: f64 }
impl Near {
    fn weight(&self, year: Option<u32>, series: bool) -> f64 {
        let apart = self.year.zip(year).map_or(30, |(a, b)| a.abs_diff(b));
        0.5 * self.makers.min(1.0) + 0.45 * self.saga.min(1.0) + 0.3 * self.topics.min(3.0) + 0.28 * self.genres.min(3.0) + 0.12 * self.cast.min(3.0)
            + 0.06 * self.known.max(1.0).ln() + 0.25 * (1.0 - f64::from(apart.min(30)) / 30.0) - if self.series == series { 0.0 } else { 0.4 }
    }
}

pub struct Catalog<'a> { http: &'a reqwest::Client, store: &'a Store, language: String, films: String, facts: String, wiki: Option<String> }
impl<'a> Catalog<'a> {
    /// `language` is like `es`.
    pub fn new(http: &'a reqwest::Client, store: &'a Store, language: &str) -> Self {
        Self { http, store, language: LANGUAGES.iter().find(|l| **l == language).unwrap_or(&"en").to_string(), films: "https://v3-cinemeta.strem.io".into(), facts: "https://query.wikidata.org/sparql".into(), wiki: None }
    }
    async fn json(&self, url: &str) -> Result<Value> {
        let r = self.http.get(url).send().await?;
        if !r.status().is_success() { return Err(Error::Status(r.status().as_u16())) }
        Ok(serde_json::from_slice(&http::read_limited(r, 8 << 20).await?)?)
    }
    async fn ask(&self, query: &str) -> Result<Vec<Value>> {
        let r = self.http.post(&self.facts).header("Accept", "application/sparql-results+json").form(&[("query", query)]).timeout(Duration::from_secs(25)).send().await?;
        if !r.status().is_success() { return Err(Error::Status(r.status().as_u16())) }
        let mut v: Value = serde_json::from_slice(&http::read_limited(r, 8 << 20).await?)?;
        Ok(match v["results"]["bindings"].take() { Value::Array(a) => a, _ => vec![] })
    }
    fn saved<T: serde::de::DeserializeOwned>(&self, key: &str, age: i64) -> Option<T> { self.store.cached(key).ok().flatten().filter(|c| c.1 < age).and_then(|c| serde_json::from_str(&c.0).ok()) }

    /// One page of a Cinemeta catalogue. Stored for a day.
    async fn page(&self, series: bool, list: &str, genre: Option<&str>, skip: usize) -> Result<Vec<Film>> {
        let kind = if series { "series" } else { "movie" };
        let key = format!("cine:{kind}:{list}:{}:{skip}", genre.unwrap_or(""));
        if let Some(v) = self.saved(&key, DAY) { return Ok(v) }
        let extra: Vec<String> = genre.map(|g| format!("genre={g}")).into_iter().chain((skip > 0).then(|| format!("skip={skip}"))).collect();
        let tail = if extra.is_empty() { String::new() } else { format!("/{}", extra.join("&")) };
        let v = match self.json(&format!("{}/catalog/{kind}/{list}{tail}.json", self.films)).await { Err(Error::Status(404)) => return Ok(vec![]), r => r? };
        let films: Vec<Film> = v["metas"].as_array().into_iter().flatten().filter_map(Film::read).collect();
        if !films.is_empty() { self.store.save_cache(&key, &serde_json::to_string(&films)?)? }
        Ok(films)
    }

    /// One page of the catalogue and where to continue from. Titles are as Cinemeta gives them: `names` translates them.
    pub async fn browse(&self, f: &Filter, after: Option<&str>) -> Result<(Vec<Meta>, Option<String>)> {
        let mut step: usize = after.and_then(|a| a.parse().ok()).unwrap_or(0);
        let (mut out, mut seen) = (Vec::<Film>::new(), HashSet::new());
        // With narrow filters several pages have to be examined to gather a few.
        for _ in 0..6 {
            let (a, b) = futures_util::future::join(self.step(f, false, step), self.step(f, true, step)).await;
            if a.is_err() && b.is_err() || out.is_empty() && f.series.is_some() && (a.is_err() || b.is_err()) { if !out.is_empty() { break } return Err(a.err().or(b.err()).unwrap_or(Error::Timeout)) }
            let ((a, more_a), (b, more_b)) = (a.unwrap_or_default(), b.unwrap_or_default());
            step += 1;
            let (mut a, mut b) = (a.into_iter(), b.into_iter());
            let mut new: Vec<Film> = Vec::new();
            loop {
                let pair = [a.next(), b.next()];
                if pair.iter().all(Option::is_none) { break }
                new.extend(pair.into_iter().flatten().filter(|x| seen.insert(x.meta.id.clone())));
            }
            if f.sort == Sort::Score { new.sort_by(|a, b| b.score().total_cmp(&a.score())) }
            out.extend(new);
            if !more_a && !more_b { return Ok((out.into_iter().map(|f| f.meta).collect(), None)) }
            if out.len() >= 24 { break }
        }
        Ok((out.into_iter().map(|f| f.meta).collect(), Some(step.to_string())))
    }
    /// The same with the titles translated. If they take long, the original ones are returned and the rest is stored for next time.
    pub async fn browse_named(&self, f: &Filter, after: Option<&str>) -> Result<(Vec<Meta>, Option<String>)> {
        let (mut v, next) = self.browse(f, after).await?;
        self.rename(&mut v).await;
        Ok((v, next))
    }
    async fn rename(&self, v: &mut [Meta]) {
        let names = tokio::time::timeout(Duration::from_secs(5), self.names(v.iter().map(|m| m.id.clone()))).await.unwrap_or_default();
        for m in v { if let Some(n) = names.get(&m.id) { m.name = n.clone() } }
    }
    /// Searches for a title among what a child can watch: by age and, for films, also by genre.
    pub async fn search_kids(&self, q: &str) -> Result<Vec<Meta>> {
        use futures_util::StreamExt;
        let q: String = q.chars().map(|c| if matches!(c, '/' | '?' | '#' | '%' | '&') { ' ' } else { c }).collect();
        let (films, shows) = (format!("{}/catalog/movie/top/search={q}.json", self.films), format!("{}/catalog/series/top/search={q}.json", self.films));
        let found = futures_util::future::join(self.json(&films), self.json(&shows)).await;
        let mut all: Vec<Film> = [found.0?, found.1?].iter().flat_map(|v| v["metas"].as_array().into_iter().flatten().filter_map(Film::read)).collect();
        let ok = self.suitable(&all.iter().map(|x| x.meta.id.clone()).collect::<Vec<_>>()).await?;
        all.retain(|x| ok.contains(&x.meta.id));
        // The search does not give the genres: they are in the details.
        let ids: Vec<Option<String>> = all.iter().map(|x| (x.meta.kind != "series").then(|| x.meta.id.clone())).collect();
        let fits: Vec<bool> = futures_util::stream::iter(ids).map(|id| async move {
            let Some(id) = id else { return true };
            let full = self.json(&format!("{}/meta/movie/{id}.json", self.films)).await.ok().and_then(|v| Film::read(&v["meta"]));
            full.is_some_and(|x| FOR_KIDS.iter().any(|g| x.has(g)))
        }).buffered(6).collect().await;
        let mut out: Vec<Meta> = all.into_iter().zip(fits).filter(|x| x.1).map(|x| x.0.meta).collect();
        self.rename(&mut out).await;
        Ok(out)
    }
    /// What is due from each kind at step `n`, and whether there is more.
    async fn step(&self, f: &Filter, series: bool, n: usize) -> Result<(Vec<Film>, bool)> {
        let wanted = f.genre.as_deref();
        if f.series == Some(!series) || !series && wanted.is_some_and(|g| ONLY_SERIES.contains(&g)) || f.kids && wanted.is_some_and(|g| !FOR_KIDS.contains(&g)) { return Ok((vec![], false)) }
        let today = time::iso(time::now())[..10].to_string();
        let now: u32 = today[..4].parse().unwrap_or(2026);
        let years: Vec<u32> = match (f.years, f.sort) { (Some((a, b)), _) => (a..=b.min(now)).rev().collect(), (None, Sort::Newest) => (1920..=now).rev().collect(), _ => vec![] };
        let (page, more) = if f.kids && series {
            let all = self.for_children().await?;
            let more = all.len() > (n + 1) * PAGE;
            (all.into_iter().skip(n * PAGE).take(PAGE).collect::<Vec<_>>(), more)
        } else if !years.is_empty() {
            let v = self.page(series, "year", Some(&years[n % years.len()].to_string()), n / years.len() * PAGE).await?;
            let more = !v.is_empty() || n + 1 < years.len();
            (v, more)
        } else {
            let (genre, n) = if f.kids && wanted.is_none() { (Some(FOR_KIDS[n % 2]), n / 2) } else { (wanted, n) };
            let v = self.page(series, if f.sort == Sort::Score { "imdbRating" } else { "top" }, genre, n * PAGE).await?;
            let more = !v.is_empty();
            (v, more)
        };
        let fits = |x: &Film| (f.kids && series || wanted.is_none_or(|g| x.has(g))) && f.score.is_none_or(|s| x.score() >= f64::from(s))
            && f.years.is_none_or(|(a, b)| x.year().is_some_and(|y| (a..=b).contains(&y)))
            // What has not been released yet cannot be watched.
            && (x.released.is_empty() || x.released <= today) && (!f.kids || series || FOR_KIDS.iter().any(|g| x.has(g)));
        let mut page: Vec<Film> = page.into_iter().filter(fits).collect();
        if f.kids && !series { let ok = self.suitable(&page.iter().map(|x| x.meta.id.clone()).collect::<Vec<_>>()).await?; page.retain(|x| ok.contains(&x.meta.id)) }
        Ok((page, more))
    }

    // ---- For children ----
    /// Of those titles, the ones with a suitable age rating and no unsuitable one, and children's series. Without data, they do not pass.
    pub async fn suitable(&self, ids: &[String]) -> Result<HashSet<String>> {
        let mut out = HashSet::new();
        let mut unknown: Vec<&String> = Vec::new();
        for id in ids.iter().filter(|i| is_id(i, "tt")) {
            match self.store.cached(&format!("edad:{id}"))?.filter(|c| c.1 < 60 * DAY) { Some((v, _)) => if v == "1" { out.insert(id.clone()); }, None => unknown.push(id) }
        }
        for some in unknown.chunks(BATCH) {
            let list = some.iter().map(|i| format!("\"{i}\"")).collect::<Vec<_>>().join(" ");
            let rows = self.ask(&format!("SELECT DISTINCT ?i ?a ?g WHERE {{ VALUES ?i {{ {list} }} ?x wdt:P345 ?i. OPTIONAL {{ ?x wdt:P1657|wdt:P1981|wdt:P2758|wdt:P2629 ?a }} OPTIONAL {{ ?x wdt:P136 ?g FILTER(?g = wd:{CHILDREN}) }} }}")).await?;
            let mut found: HashMap<&str, (bool, bool)> = HashMap::new();
            for r in &rows {
                let Some(id) = value(r, "i") else { continue };
                let age = value(r, "a").and_then(|a| a.rsplit('/').next()).unwrap_or("");
                let e = found.entry(id).or_default();
                e.0 |= FIT.contains(&age) || value(r, "g").is_some();
                e.1 |= UNFIT.contains(&age);
            }
            for id in some {
                let ok = matches!(found.get(id.as_str()), Some((true, false)));
                self.store.save_cache(&format!("edad:{id}"), if ok { "1" } else { "0" })?;
                if ok { out.insert((*id).clone()); }
            }
        }
        Ok(out)
    }
    /// Children's series, from best to least known.
    async fn for_children(&self) -> Result<Vec<Film>> {
        let key = format!("infantiles:{}", self.language);
        if let Some(v) = self.saved(&key, 30 * DAY) { return Ok(v) }
        let kinds = crate::people::SERIES.map(|s| format!("wd:{s}")).join(" ");
        let bad = UNFIT.map(|s| format!("wd:{s}")).join(" ");
        let rows = self.ask(&format!(r#"SELECT ?i ?n (SAMPLE(?a) AS ?own) (SAMPLE(?b) AS ?other) (MIN(?d) AS ?y) WHERE {{
            ?x wdt:P136 wd:{CHILDREN}; wdt:P345 ?i; wikibase:sitelinks ?n; wdt:P31 ?t. VALUES ?t {{ {kinds} }} FILTER(?n > 9)
            FILTER NOT EXISTS {{ VALUES ?no {{ {bad} }} ?x wdt:P1657|wdt:P1981|wdt:P2758|wdt:P2629 ?no }}
            OPTIONAL {{ ?x wdt:P580|wdt:P577 ?d }} OPTIONAL {{ ?x rdfs:label ?a FILTER(LANG(?a)="{}") }} OPTIONAL {{ ?x rdfs:label ?b FILTER(LANG(?b)="en" || LANG(?b)="mul") }}
            }} GROUP BY ?i ?n ORDER BY DESC(?n) LIMIT 300"#, self.language)).await?;
        let mut seen = HashSet::new();
        let v: Vec<Film> = rows.iter().filter_map(|r| {
            let (id, name) = (value(r, "i").filter(|i| is_id(i, "tt") && seen.insert(i.to_string()))?, value(r, "own").or(value(r, "other"))?);
            let image = |what: &str| Some(format!("https://images.metahub.space/{what}/medium/{id}/img"));
            Some(Film { meta: Meta { id: id.into(), kind: "series".into(), name: clean(name).into(), poster: image("poster"), background: image("background"), release_info: value(r, "y").and_then(|y| y.get(..4)).map(Into::into), ..Default::default() }, ..Default::default() })
        }).collect();
        if !v.is_empty() { self.store.save_cache(&key, &serde_json::to_string(&v)?)? }
        Ok(v)
    }

    // ---- In the user's language ----
    /// Translated titles of those titles. Only those with a different name or that are known.
    pub async fn names(&self, ids: impl IntoIterator<Item = String>) -> HashMap<String, String> {
        let mut out = HashMap::new();
        if self.language == "en" { return out }
        let mut unknown = Vec::new();
        let mut seen = HashSet::new();
        for id in ids.into_iter().filter(|i| is_id(i, "tt")) {
            if !seen.insert(id.clone()) { continue }
            match self.store.cached(&format!("nombre:{}:{id}", self.language)).ok().flatten() { Some((n, _)) => if !n.is_empty() { out.insert(id, n); }, None => unknown.push(id) }
        }
        for some in unknown.chunks(BATCH) {
            let list = some.iter().map(|i| format!("\"{i}\"")).collect::<Vec<_>>().join(" ");
            // If it fails, the original title stays and it is asked again another day.
            let Ok(rows) = self.ask(&format!("SELECT ?i (SAMPLE(?a) AS ?n) WHERE {{ VALUES ?i {{ {list} }} ?x wdt:P345 ?i; rdfs:label ?a. FILTER(LANG(?a)=\"{}\") }} GROUP BY ?i", self.language)).await else { break };
            let found: HashMap<&str, &str> = rows.iter().filter_map(|r| Some((value(r, "i")?, clean(value(r, "n")?)))).collect();
            for id in some {
                let n = found.get(id.as_str()).copied().unwrap_or("");
                let _ = self.store.save_cache(&format!("nombre:{}:{id}", self.language), n);
                if !n.is_empty() { out.insert(id.clone(), n.into()); }
            }
        }
        out
    }
    /// What is already known about a title without asking anyone.
    pub fn known(&self, imdb: &str) -> Option<Localized> { self.saved(&format!("ficha:{}:{imdb}", self.language), 30 * DAY) }
    /// Title and synopsis in the user's language. In English the details add-on already gives them.
    pub async fn localized(&self, imdb: &str) -> Result<Localized> {
        if !is_id(imdb, "tt") { return Err(Error::NoVideo) }
        if let Some(l) = self.known(imdb) { return Ok(l) }
        let l = &self.language;
        let rows = self.ask(&format!("SELECT ?a ?m ?s ?w WHERE {{ ?x wdt:P345 \"{imdb}\". OPTIONAL {{ ?x rdfs:label ?a FILTER(LANG(?a)=\"{l}\") }} OPTIONAL {{ ?x wdt:P4947 ?m }} OPTIONAL {{ ?x wdt:P4983 ?s }} OPTIONAL {{ ?w schema:about ?x; schema:isPartOf <https://{l}.wikipedia.org/> }} }} LIMIT 1")).await?;
        let none = Value::Null;
        let r = rows.first().unwrap_or(&none);
        let mut out = Localized { tmdb: value(r, "m").or(value(r, "s")).filter(|i| i.bytes().all(|b| b.is_ascii_digit())).unwrap_or("").into(), title: value(r, "a").map(clean).unwrap_or("").into(), overview: String::new() };
        if l != "en" && let Some((_, page)) = value(r, "w").and_then(|w| w.split_once(".wikipedia.org/wiki/")) {
            let base = self.wiki.clone().unwrap_or_else(|| format!("https://{l}.wikipedia.org"));
            let v = self.json(&format!("{base}/api/rest_v1/page/summary/{}", page.replace('/', "%2F"))).await?;
            if v["type"] == "standard" { out.overview = short(v["extract"].as_str().unwrap_or("")) }
        }
        self.store.save_cache(&format!("ficha:{l}:{imdb}"), &serde_json::to_string(&out)?)?;
        Ok(out)
    }

    // ---- Details ----
    /// The same as `details` without the similar titles, which take long. Nothing if `details` can already answer at once.
    pub async fn quick(&self, imdb: &str, series: bool) -> Option<Details> {
        if !is_id(imdb, "tt") || self.saved::<Details>(&format!("details:propio2:{}:{imdb}", self.language), DAY).is_some() { return None }
        let url = format!("{}/meta/{}/{imdb}.json", self.films, if series { "series" } else { "movie" });
        let (film, local) = futures_util::future::join(self.json(&url), self.localized(imdb)).await;
        Some(self.sheet(&Film::read(&film.ok()?["meta"])?, local.unwrap_or_default(), vec![]))
    }
    fn sheet(&self, film: &Film, local: Localized, similar: Vec<Similar>) -> Details {
        Details { title: local.title, overview: local.overview, similar, genres: film.meta.genres.iter().map(|g| (g.clone(), genre(g, &self.language))).collect(), rating: film.meta.imdb_rating.clone().filter(|r| !r.is_empty()), cast: film.meta.cast.iter().take(CAST).cloned().collect(), partial: false }
    }
    /// Genres, rating, similar titles and translated texts. What was requested recently is read from disk.
    pub async fn details(&self, imdb: &str, series: bool) -> Result<Details> {
        if !is_id(imdb, "tt") { return Err(Error::NoVideo) }
        // Cache pruning keeps what starts like this for longer.
        let key = format!("details:propio2:{}:{imdb}", self.language);
        let saved = self.store.cached(&key)?.and_then(|(b, age)| Some((serde_json::from_str::<Details>(&b).ok()?, age)));
        if let Some((d, age)) = &saved && *age < if d.genres.is_empty() || d.partial { DAY } else { AGE } { return Ok(d.clone()) }
        let url = format!("{}/meta/{}/{imdb}.json", self.films, if series { "series" } else { "movie" });
        let (film, local) = futures_util::future::join(self.json(&url), self.localized(imdb)).await;
        let Some(film) = film.as_ref().ok().and_then(|v| Film::read(&v["meta"])) else {
            // What is stored, even if old, is better than nothing; and failing that, at least the texts.
            return match (saved, local) { (Some((d, _)), _) => Ok(d), (None, Ok(l)) => Ok(Details { title: l.title, overview: l.overview, ..Default::default() }), (None, Err(e)) => Err(e) };
        };
        let (similar, partial) = self.similar(&film, series).await;
        let complete = local.is_ok();
        let local = local.unwrap_or_default();
        let d = Details { partial, ..self.sheet(&film, local, similar) };
        if complete { self.store.save_cache(&key, &serde_json::to_string(&d)?)? }
        if let Some(r) = &d.rating { self.store.save_cache(&format!("rating:{imdb}"), r)? }
        Ok(d)
    }
    /// Titles with the same director or creator, the same saga, the same themes or specific genres, or several actors in common.
    async fn near(&self, imdb: &str, series: bool) -> Result<(Vec<Near>, Option<u32>)> {
        let _one = HEAVY.acquire().await.map_err(|_| Error::Timeout)?;
        let broad = BROAD.map(|g| format!("wd:{g}")).join(",");
        // A series has one director per episode: whoever created it counts.
        let makers = if series { "wdt:P170" } else { "wdt:P57" };
        let kinds = crate::people::FILM.iter().map(|k| format!("(wd:{k} 0)")).chain(crate::people::SERIES.iter().map(|k| format!("(wd:{k} 1)"))).collect::<Vec<_>>().join(" ");
        let rows = tokio::time::timeout(Duration::from_secs(20), self.ask(&format!(r#"SELECT ?i ?w ?k ?n (MIN(?d) AS ?y) (MAX(?u) AS ?s) (SAMPLE(?a) AS ?t) WHERE {{ hint:Query hint:optimizer "None".
            {{ SELECT ?f ?w (COUNT(DISTINCT ?p) AS ?k) WHERE {{ hint:Query hint:optimizer "None". ?x wdt:P345 "{imdb}".
                {{ ?x {makers} ?p. ?f {makers} ?p. BIND("m" AS ?w) }} UNION {{ ?x wdt:P179|wdt:P8345 ?p. ?f wdt:P179 ?p. BIND("s" AS ?w) }}
                UNION {{ ?x wdt:P921 ?p. ?f wdt:P921 ?p. ?f wdt:P345 ?z. BIND("t" AS ?w) }} UNION {{ ?x wdt:P136 ?p. FILTER(?p NOT IN ({broad})) ?f wdt:P136 ?p. BIND("g" AS ?w) }}
                UNION {{ ?x wdt:P161 ?p. ?f wdt:P161 ?p. BIND("c" AS ?w) }}
            }} GROUP BY ?f ?w HAVING(?w != "c" || ?k > 1) }}
            ?f wikibase:sitelinks ?n. FILTER(?n > 14) ?f wdt:P345 ?i. FILTER(STRSTARTS(?i, "tt")) ?f wdt:P31 ?c. VALUES (?c ?u) {{ {kinds} }}
            OPTIONAL {{ ?f rdfs:label ?a FILTER(LANG(?a)="en" || LANG(?a)="mul") }} OPTIONAL {{ ?f wdt:P577|wdt:P580 ?d }} }} GROUP BY ?i ?w ?k ?n LIMIT 4000"#))).await.map_err(|_| Error::Timeout)??;
        let today = time::iso(time::now())[..10].to_string();
        let saga = rows.iter().filter(|r| value(r, "w") == Some("s")).count();
        let mut all: HashMap<&str, Near> = HashMap::new();
        for r in &rows {
            let (Some(id), Some(what)) = (value(r, "i").filter(|i| is_id(i, "tt")), value(r, "w")) else { continue };
            let when = value(r, "y").and_then(|y| y.get(..10));
            if when.is_none_or(|w| w > today.as_str()) { continue }
            let number = |k: &str| value(r, k).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0);
            let e = all.entry(id).or_insert_with(|| Near { id: id.into(), name: value(r, "t").map(clean).unwrap_or("").into(), known: number("n"), year: when.and_then(|w| w[..4].parse().ok()), series: number("s") > 0.0, ..Default::default() });
            let k = number("k");
            // A studio's lists are not one story: they go over forty titles.
            match what { "m" => e.makers = k, "s" if saga <= 45 => e.saga = k, "t" => e.topics = k, "g" => e.genres = k, "c" => e.cast = k, _ => {} }
        }
        let year = all.remove(imdb).and_then(|n| n.year);
        Ok((all.into_values().filter(|n| !n.name.is_empty()).collect(), year))
    }
    /// Similar titles, from most to least, and whether they came from the genre alone.
    async fn similar(&self, film: &Film, series: bool) -> (Vec<Similar>, bool) {
        let first: Vec<&str> = film.meta.genres.iter().filter(|g| GENRES.iter().any(|x| x[0] == **g)).take(3).map(String::as_str).collect();
        let mut wanted: Vec<(bool, &str, usize)> = first.iter().filter(|g| series || !ONLY_SERIES.contains(g)).flat_map(|g| [(series, *g, 0), (series, *g, PAGE)]).collect();
        if let Some(g) = first.first().filter(|g| !ONLY_SERIES.contains(g)) { wanted.push((!series, g, 0)) }
        let pages = futures_util::future::join_all(wanted.into_iter().map(|(s, g, skip)| async move { self.page(s, "top", Some(g), skip).await.unwrap_or_default() }));
        let (found, near) = futures_util::future::join(pages, self.near(&film.meta.id, series)).await;
        let mut seen = HashSet::from([film.meta.id.clone()]);
        let mut all: Vec<(f64, Film)> = found.into_iter().flatten().filter(|f| seen.insert(f.meta.id.clone())).map(|f| (film.likeness(&f), f)).filter(|x| x.0 > 0.5).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.meta.id.cmp(&b.1.meta.id)));
        let partial = near.is_err();
        let (near, year) = near.unwrap_or_default();
        let year = film.year().or(year);
        let mut near: Vec<(f64, Near)> = near.into_iter().map(|n| (n.weight(year, series), n)).filter(|n| n.0 > 0.55).collect();
        near.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
        near.truncate(30);
        // At the front, those with something specific in common; the genre only fills in.
        let mut first: Vec<(f64, Film)> = near.into_iter().map(|(w, n)| match all.iter().position(|a| a.1.meta.id == n.id) {
            Some(i) => (w, all.remove(i).1),
            None => { let image = |what: &str| Some(format!("https://images.metahub.space/{what}/medium/{}/img", n.id));
                (w, Film { meta: Meta { poster: image("poster"), background: image("background"), kind: if n.series { "series" } else { "movie" }.into(), release_info: n.year.map(|y| y.to_string()), imdb_rating: Some(self.store.rating(&n.id)).filter(|r| !r.is_empty()), id: n.id, name: n.name, ..Default::default() }, ..Default::default() }) }
        }).collect();
        first.extend(all.into_iter().take(if first.len() >= 12 { 0 } else { 24 }));
        let mut all = first;
        all.truncate(30);
        let child = FOR_KIDS.iter().any(|g| film.has(g));
        let maybe: Vec<String> = all.iter().filter(|(_, f)| FOR_KIDS.iter().any(|g| f.has(g)) || child && f.meta.genres.is_empty()).map(|(_, f)| f.meta.id.clone()).collect();
        let (names, kids) = futures_util::future::join(self.names(all.iter().map(|x| x.1.meta.id.clone())), self.suitable(&maybe)).await;
        let kids = kids.unwrap_or_default();
        (all.into_iter().map(|(_, f)| { let m = f.meta; Similar {
            kids: kids.contains(&m.id), name: names.get(&m.id).cloned().unwrap_or(m.name), id: m.id, kind: m.kind, poster: m.poster, background: m.background,
            year: m.release_info.unwrap_or_default(), overview: m.description.unwrap_or_default(), genres: m.genres, rating: m.imdb_rating } }).collect(), partial)
    }

    // ---- User's files ----
    /// Gives recognised files a poster, title and details, and puts them at the front. The rest stay the same.
    /// The episodes of a series and whole seasons appear in a single card.
    pub async fn dress(&self, metas: Vec<Meta>) -> Vec<Meta> {
        use futures_util::StreamExt;
        let fixes: &HashMap<String, Option<Meta>> = &self.store.setting(1, files::FIXES).ok().flatten().unwrap_or_default();
        let mut found: Vec<(Meta, Option<(files::Named, Meta)>)> = futures_util::stream::iter(metas.into_iter().enumerate().map(|(i, mut m)| async move {
            let listed = crate::m3u::is_list(&m.id);
            if m.poster.is_some() && !listed { return (m, None) }
            m.file = Some(m.name.clone());
            let mut named = files::parse(&m.name);
            if listed {
                // In a list it is known to be a film or a series even if the name says nothing else.
                let n = named.get_or_insert_with(|| files::Named { title: m.name.clone(), ..Default::default() });
                n.series |= crate::m3u::is_series(&m.id);
            }
            // What the user has said overrides what it seems to be.
            if let Some(fix) = fixes.get(&files::fix_key(&m.name)) {
                let mut n = named.unwrap_or_default();
                n.series = fix.as_ref().is_some_and(|w| w.kind == "series");
                if !n.series { (n.season, n.episode) = (None, None) }
                return (m, fix.clone().map(|w| (n, w)))
            }
            let named = named.filter(|_| i < 100);
            let work = match &named { Some(n) => tokio::time::timeout(Duration::from_secs(10), self.identify(n)).await.ok().flatten(), None => None };
            (m, named.zip(work))
        })).buffered(5).collect().await;
        let names = tokio::time::timeout(Duration::from_secs(6), self.names(found.iter().filter_map(|f| Some(f.1.as_ref()?.1.id.clone())))).await.unwrap_or_default();
        found.sort_by_key(|f| f.1.is_none());
        let mut groups: Vec<(String, files::Group, bool)> = Vec::new();
        for (file, work) in &found {
            let Some((n, w)) = work.as_ref().filter(|w| w.0.series) else { continue };
            let id = files::group_id(&file.id, &w.id);
            let part = files::Part { id: file.id.clone(), name: file.name.clone(), season: n.episode.map(|e| e.0).or(n.season), episode: n.episode.map(|e| e.1) };
            match groups.iter_mut().find(|g| g.0 == id) { Some(g) => g.1.parts.push(part), None => groups.push((id, files::Group { work: (w.kind.clone(), w.id.clone()), parts: vec![part] }, false)) }
        }
        for (id, g, _) in &mut groups {
            // The catalogue arrives in pages: those on the others count too.
            let old = self.store.cached(id).ok().flatten().filter(|c| c.1 < 30 * DAY).and_then(|c| serde_json::from_str::<files::Group>(&c.0).ok()).unwrap_or_default();
            for p in old.parts { if !g.parts.iter().any(|x| x.id == p.id) { g.parts.push(p) } }
        }
        groups.retain(|(_, g, _)| g.parts.len() > 1 || g.parts[0].episode.is_none());
        for (id, g, _) in &groups { let _ = self.store.save_cache(id, &serde_json::to_string(g).unwrap_or_default()); }
        found.into_iter().filter_map(|(file, work)| {
            let Some((mut n, mut w)) = work else { return Some(file) };
            if let Some(t) = names.get(&w.id) { w.name = t.clone() }
            let id = files::group_id(&file.id, &w.id);
            let Some(g) = groups.iter_mut().find(|g| n.series && g.0 == id) else { return Some(files::dressed(file, &n, w)) };
            if std::mem::replace(&mut g.2, true) { return None }
            n.episode = None;
            Some(Meta { id, videos: vec![], ..files::dressed(file, &n, w) })
        }).collect()
    }
    /// The files behind a card from `dress`.
    pub fn group(store: &Store, id: &str) -> Option<files::Group> { if !id.starts_with(files::GROUP) { return None } serde_json::from_str(&store.cached(id).ok()??.0).ok() }
    /// Records which title a file is: a chosen one, none (`Some(None)`) or whichever it seems (`None`).
    pub fn fix(store: &Store, file: &str, work: Option<Option<Meta>>) -> Result<()> {
        let key = files::fix_key(file);
        let mut all: HashMap<String, Option<Meta>> = store.setting(1, files::FIXES)?.unwrap_or_default();
        match work { Some(w) => { all.insert(key.clone(), w); } None => { all.remove(&key); } }
        store.set_setting(1, files::FIXES, &all)?;
        // It leaves the series it was in; `dress` puts it in its own.
        for (id, body) in store.cached_from(files::GROUP)? {
            let Ok(mut g) = serde_json::from_str::<files::Group>(&body) else { continue };
            let before = g.parts.len();
            g.parts.retain(|p| files::fix_key(&p.name) != key);
            if g.parts.len() < before { store.save_cache(&id, &serde_json::to_string(&g)?)?; }
        }
        Ok(())
    }
    /// Films and series with that title, or the one with that IMDb id. With the names in the user's language.
    pub async fn works(&self, query: &str) -> Result<Vec<Meta>> {
        let id = query.split(|c: char| !c.is_ascii_alphanumeric()).find(|w| w.len() > 6 && is_id(w, "tt"));
        let q: String = query.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
        let q = q.split_whitespace().collect::<Vec<_>>().join(" ");
        if q.is_empty() { return Ok(vec![]) }
        let url = |kind: &str| match id { Some(i) => format!("{}/meta/{kind}/{i}.json", self.films), None => format!("{}/catalog/{kind}/top/search={q}.json", self.films) };
        let (movies, series) = (url("movie"), url("series"));
        let (a, b) = futures_util::future::join(self.json(&movies), self.json(&series)).await;
        if a.is_err() && b.is_err() { return Err(a.err().unwrap_or(Error::NoVideo)) }
        let read = |v: Result<Value>, kind: &str| -> Vec<Meta> {
            let Ok(v) = v else { return vec![] };
            if id.is_some() { return Film::read(&v["meta"]).map(|f| f.meta).filter(|m| m.kind == kind).into_iter().collect() }
            v["metas"].as_array().into_iter().flatten().filter_map(Film::read).map(|f| f.meta).take(12).collect()
        };
        let (a, b) = (read(a, "movie"), read(b, "series"));
        let names = tokio::time::timeout(Duration::from_secs(6), self.names(a.iter().chain(&b).map(|m| m.id.clone()))).await.unwrap_or_default();
        let title = files::plain(query);
        // Both lists mixed, and at the front whatever has the same name.
        let mut out: Vec<(bool, usize, Meta)> = a.into_iter().enumerate().chain(b.into_iter().enumerate()).map(|(i, mut m)| {
            let same = files::plain(&m.name) == title || names.get(&m.id).is_some_and(|n| files::plain(n) == title);
            if let Some(n) = names.get(&m.id) { m.name = n.clone() }
            (!same, i, m)
        }).collect();
        out.sort_by_key(|o| (o.0, o.1));
        let mut seen = HashSet::new();
        Ok(out.into_iter().map(|o| o.2).filter(|m| seen.insert(m.id.clone())).collect())
    }
    /// The title of a file. Only if there is no doubt: the same title, in its language or the user's, and the same year.
    async fn identify(&self, n: &files::Named) -> Option<Meta> {
        let key = format!("archivo:{}:{}:{}:{}", self.language, n.series, files::plain(&n.title), n.year.unwrap_or(0));
        if let Some((b, age)) = self.store.cached(&key).ok().flatten() && let Ok(m) = serde_json::from_str::<Option<Meta>>(&b) && age < if m.is_some() { 60 * DAY } else { 3 * DAY } { return m }
        let q: String = n.title.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
        let kind = if n.series { "series" } else { "movie" };
        // Without a network nothing is stored: it tries again.
        let v = self.json(&format!("{}/catalog/{kind}/top/search={}.json", self.films, q.split_whitespace().collect::<Vec<_>>().join(" "))).await.ok()?;
        let all: Vec<Film> = v["metas"].as_array().into_iter().flatten().filter_map(Film::read).take(12).collect();
        let dated: Vec<&Film> = all.iter().filter(|f| n.year.is_none_or(|y| f.year().is_some_and(|x| if n.series { x <= y } else { x.abs_diff(y) <= 1 }))).collect();
        let title = files::plain(&n.title);
        let mut hit = dated.iter().find(|f| files::plain(&f.meta.name) == title).copied();
        if hit.is_none() && !dated.is_empty() {
            let names = self.names(dated.iter().map(|f| f.meta.id.clone())).await;
            hit = dated.iter().find(|f| names.get(&f.meta.id).is_some_and(|t| files::plain(t) == title)).copied()
                // The search knows titles from other countries: with the same year, the first is valid.
                .or_else(|| dated.first().copied().filter(|f| n.year.is_some() && f.year() == n.year && f.meta.id == all[0].meta.id));
        }
        let out = hit.map(|f| f.meta.clone());
        let _ = self.store.save_cache(&key, &serde_json::to_string(&out).unwrap_or_default());
        out
    }
}

fn value<'v>(row: &'v Value, k: &str) -> Option<&'v str> { row[k]["value"].as_str().filter(|s| !s.is_empty()) }
/// Wikidata tells namesakes apart with brackets: "Nocturne (serie de televisión)".
fn clean(name: &str) -> &str { name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).map_or(name, |n| n.0).trim() }
/// The first sentences, without cutting any.
fn short(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= 600 { return text.into() }
    let cut: String = text.chars().take(600).collect();
    match cut.rfind(". ").or_else(|| cut.rfind('。').map(|i| i + 2)).or_else(|| cut.rfind("। ").map(|i| i + 2)) { Some(i) if i > 80 => cut[..=i].trim().into(), _ => cut.trim_end().to_string() + "…" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn film(id: u32, name: &str, year: u32, genres: &[&str], score: &str, director: &str) -> Value {
        json!({ "id": format!("tt{id}"), "type": "movie", "name": name, "releaseInfo": year.to_string(), "genres": genres, "imdbRating": score, "director": [director], "cast": ["Ana"], "released": format!("{year}-05-01T00:00:00.000Z") })
    }
    fn at<'a>(c: &'a reqwest::Client, s: &'a Store, films: &str, facts: &str) -> Catalog<'a> { Catalog { films: films.into(), facts: facts.into(), wiki: Some(facts.into()), ..Catalog::new(c, s, "es") } }

    #[tokio::test]
    async fn the_user_corrects_a_file() {
        let (c, s) = (http::client().unwrap(), Store::in_memory().unwrap());
        // Without a network: there is no need to ask with what was corrected.
        let k = Catalog { films: "http://127.0.0.1:9".into(), facts: "http://127.0.0.1:9".into(), ..Catalog::new(&c, &s, "en") };
        let file = |n: &str| Meta { id: format!("nube:{n}"), kind: "other".into(), name: n.into(), ..Default::default() };
        let work = |id: &str, kind: &str| Meta { id: id.into(), kind: kind.into(), name: "Obra".into(), poster: Some("p".into()), ..Default::default() };
        Catalog::fix(&s, "Rara.S01E01.720p.mkv", Some(Some(work("tt1", "series")))).unwrap();
        Catalog::fix(&s, "Cosas", Some(Some(work("tt2", "movie")))).unwrap();
        let all = || vec![file("Rara.S01E01.720p.mkv"), file("Rara.S01E02.720p.mkv"), file("Cosas")];
        let v = k.dress(all()).await;
        assert_eq!(v.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["grupo:nube:tt1", "nube:Cosas"]);
        assert_eq!((v[1].twin.clone().unwrap().1.as_str(), v[1].file.as_deref()), ("tt2", Some("Cosas")));
        // On saying it is none of them it leaves the series, and the file stays as it was.
        Catalog::fix(&s, "Rara.S01E02.720p.mkv", Some(None)).unwrap();
        assert!(Catalog::group(&s, "grupo:nube:tt1").unwrap().parts.is_empty());
        let v = k.dress(all()).await;
        assert_eq!(v.iter().filter(|m| m.twin.is_none()).map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Rara.S01E01.720p.mkv", "Rara.S01E02.720p.mkv"]);
        Catalog::fix(&s, "Cosas", None).unwrap();
        assert!(k.dress(vec![file("Cosas")]).await[0].twin.is_none());
    }
    #[tokio::test]
    async fn browses_and_filters() {
        let (films, log) = http::mock::serve(|path, _| (200, if path.contains("skip") || path.contains("series") { r#"{"metas":[]}"#.into() } else {
            json!({ "metas": [film(1, "Uno", 2020, &["Drama"], "8.1", "x"), film(2, "Dos", 1999, &["Drama", "Family"], "6.0", "x"), film(3, "Sin estrenar", 2999, &["Drama"], "9.9", "x"), { "id": "raro" }] }).to_string() })).await;
        let (c, s) = (http::client().unwrap(), Store::in_memory().unwrap());
        let k = at(&c, &s, &films, "http://127.0.0.1:1");
        let ids = |r: Result<(Vec<Meta>, Option<String>)>| { let (v, next) = r.unwrap(); (v.into_iter().map(|m| m.id).collect::<Vec<_>>(), next) };
        assert_eq!(ids(k.browse(&Filter::default(), None).await), (vec!["tt1".into(), "tt2".into()], None));
        assert_eq!(ids(k.browse(&Filter { genre: Some("Drama".into()), score: Some(8), ..Default::default() }, None).await).0, ["tt1"]);
        assert_eq!(ids(k.browse(&Filter { years: Some((1990, 1999)), series: Some(false), ..Default::default() }, None).await).0, ["tt2"]);
        assert!(log.lock().unwrap().iter().any(|l| l.contains("/catalog/movie/top/genre=Drama.json")) && log.lock().unwrap().iter().any(|l| l.contains("/catalog/movie/year/genre=1999.json")));
        // A quiz show is not a film, and with the age data down nothing is shown to a child.
        assert!(ids(k.browse(&Filter { genre: Some("Game-Show".into()), series: Some(false), ..Default::default() }, None).await).0.is_empty());
        assert!(k.browse(&Filter { kids: true, ..Default::default() }, None).await.is_err());
    }
    #[tokio::test]
    async fn only_suitable_for_kids() {
        let row = |i: &str, a: &str| json!({ "i": { "value": i }, "a": { "value": format!("http://www.wikidata.org/entity/{a}") } });
        let body = json!({ "results": { "bindings": [row("tt1", "Q18665330"), row("tt2", "Q18665330"), row("tt2", "Q20644797"), row("tt3", "Q18665334"), { "i": { "value": "tt5" }, "g": { "value": "x" } }] } }).to_string();
        let (facts, log) = http::mock::serve(move |_, _| (200, body.clone())).await;
        let (c, s) = (http::client().unwrap(), Store::in_memory().unwrap());
        let k = at(&c, &s, "http://127.0.0.1:1", &facts);
        let all: Vec<String> = ["tt1", "tt2", "tt3", "tt4", "tt5", "tt6\" }"].map(String::from).into();
        // Suitable in one place and for adults in another, no; without data, no either.
        let ok = HashSet::from(["tt1".to_string(), "tt5".to_string()]);
        assert_eq!(k.suitable(&all).await.unwrap(), ok);
        assert_eq!(k.suitable(&all).await.unwrap(), ok);
        assert_eq!(log.lock().unwrap().len(), 1);
    }
    #[tokio::test]
    async fn speaks_the_language() {
        let (facts, log) = http::mock::serve(|path, _| (200, if path.contains("summary") { json!({ "type": "standard", "extract": "Una película." }).to_string() } else {
            json!({ "results": { "bindings": [{ "i": { "value": "tt1" }, "n": { "value": "Solo en casa (película)" }, "a": { "value": "Solo en casa (película)" }, "m": { "value": "771" }, "w": { "value": "https://es.wikipedia.org/wiki/AC/DC" } }] } }).to_string() })).await;
        let (films, _) = http::mock::serve(|path, _| (200, if path.contains("/meta/") { json!({ "meta": film(1, "Home Alone", 1990, &["Comedy", "Family"], "7.7", "Chris") }) } else if path.contains("series") { json!({ "metas": [] }) } else {
            json!({ "metas": [film(1, "Home Alone", 1990, &["Comedy", "Family"], "7.7", "Chris"), film(2, "Lejos", 1950, &["Comedy", "War"], "5", "Otro"), film(3, "Cerca", 1992, &["Comedy", "Family"], "6.8", "Chris")] }) }.to_string())).await;
        let (c, s) = (http::client().unwrap(), Store::in_memory().unwrap());
        let k = at(&c, &s, &films, &facts);
        assert_eq!(k.names(["tt1".to_string(), "tt9".to_string(), "x".to_string()]).await, HashMap::from([("tt1".to_string(), "Solo en casa".to_string())]));
        assert_eq!(k.localized("tt1").await.unwrap(), Localized { tmdb: "771".into(), title: "Solo en casa".into(), overview: "Una película.".into() });
        assert!(log.lock().unwrap().iter().any(|l| l.contains("summary/AC%2FDC")) && k.localized("tt1\" }").await.is_err());
        let d = k.details("tt1", false).await.unwrap();
        assert_eq!((d.title.as_str(), d.genres[0].1.as_str(), d.rating.as_deref()), ("Solo en casa", "Comedia", Some("7.7")));
        // First the one that shares director, genres and period.
        assert_eq!(d.similar[0].id, "tt3");
        assert!(d.similar.iter().all(|x| x.id != "tt1"));
    }
    #[test]
    fn texts() {
        assert_eq!((clean("Dune (película de 2021)"), clean("Matrix"), clean("(500) días juntos")), ("Dune", "Matrix", "(500) días juntos"));
        let long = "Primera frase con bastante texto para que no sea demasiado corta y sirva. ".repeat(12);
        assert!(short(&long).chars().count() <= 600 && short(&long).ends_with("sirva."));
        assert!(genres("de").iter().any(|g| g == &("Comedy".to_string(), "Komödie".to_string())) && genre("Raro", "es") == "Raro");
        assert!(GENRES.iter().flatten().all(|g| !g.is_empty()));
    }
    #[tokio::test]
    #[ignore = "usa internet"]
    async fn for_real() {
        let (c, s) = (http::client().unwrap(), Store::in_memory().unwrap());
        let k = Catalog::new(&c, &s, "es");
        let y = time::date(time::now()).0 as u32;
        for f in [Filter::default(), Filter { years: Some((y - 1, y)), ..Default::default() }, Filter { score: Some(8), ..Default::default() }, Filter { kids: true, series: Some(false), ..Default::default() }, Filter { kids: true, series: Some(true), ..Default::default() }, Filter { years: Some((1994, 1994)), score: Some(7), ..Default::default() }] {
            let t = std::time::Instant::now();
            let v = k.browse(&f, None).await.unwrap().0;
            let half = t.elapsed();
            let n = k.names(v.iter().map(|m| m.id.clone())).await;
            println!("{half:?} + {:?}, {} obras, {} traducidas: {}\n", t.elapsed() - half, v.len(), n.len(), v.iter().take(12).map(|m| n.get(&m.id).unwrap_or(&m.name).as_str()).collect::<Vec<_>>().join(" · "));
            assert!(v.len() > 5);
        }
    }
    #[tokio::test]
    #[ignore = "usa internet"]
    async fn similar_for_real() {
        let (c, s) = (http::client().unwrap(), Store::in_memory().unwrap());
        let k = Catalog::new(&c, &s, "es");
        for (id, series) in [("tt0133093", false), ("tt0903747", true), ("tt2294629", false), ("tt0314331", false)] {
            let t = std::time::Instant::now();
            let d = k.details(id, series).await.unwrap();
            println!("{:?} partial={} {} — {}\n", t.elapsed(), d.partial, d.title, d.similar.iter().take(14).map(|x| format!("{} {}{}", x.name, x.year, if x.kids { "*" } else { "" })).collect::<Vec<_>>().join(" · "));
            assert!(d.similar.len() > 8);
        }
    }
    #[tokio::test]
    #[ignore = "usa internet"]
    async fn files_for_real() {
        let (c, s) = (http::client().unwrap(), Store::in_memory().unwrap());
        let k = Catalog::new(&c, &s, "es");
        let file = |n: &str| Meta { id: n.into(), kind: "other".into(), name: n.into(), ..Default::default() };
        let t = std::time::Instant::now();
        let v = k.dress(["Downloads", "Harry Potter [HDTV 1080p][Cap.101].mkv", "The Odyssey (2026) 2160p 4K Blu-ray Remux Español Latino [KukiG].mkv", "El.padrino.1972.1080p.mkv", "Breaking Bad S02E03 720p.mkv", "Breaking.Bad.S01E05.mkv", "Cosas de casa del verano 2019.mp4"].map(file).into()).await;
        println!("{:?} {:#?}", t.elapsed(), v.iter().map(|m| (&m.id, &m.name, &m.twin, m.poster.is_some())).collect::<Vec<_>>());
        assert_eq!(v.iter().filter(|m| m.twin.is_some()).count(), 4);
        assert_eq!(v.iter().filter_map(|m| Catalog::group(&s, &m.id)).map(|g| g.parts.len()).collect::<Vec<_>>(), [2]);
    }
}
