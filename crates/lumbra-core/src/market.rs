//! Recommended add-ons: a short, reviewed list inside the app. Each user adds the others with their address.
//! To get in here: metadata, subtitles, public domain films or the user's own content. Never unlicensed third-party sources.

/// What it is, to describe it in the app's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About { Details, PublicDomain, Subtitles, Platforms, Sagas, Lists, Anime, OwnServer }

#[derive(Debug)]
pub struct Offer {
    pub url: &'static str, pub name: &'static str, pub about: About,
    /// Its page has to be filled in before it can be used.
    pub setup: bool,
}
impl Offer {
    /// Page where it is configured.
    pub fn page(&self) -> String { format!("{}/configure", self.url.trim_end_matches("/manifest.json")) }
}
const fn offer(name: &'static str, about: About, setup: bool, url: &'static str) -> Offer { Offer { url, name, about, setup } }

pub const OFFERS: [Offer; 11] = [
    offer("Cinemeta", About::Details, false, "https://v3-cinemeta.strem.io/manifest.json"),
    offer("Public Domain Movies", About::PublicDomain, false, "https://caching.stremio.net/publicdomainmovies.now.sh/manifest.json"),
    offer("OpenSubtitles v3", About::Subtitles, false, "https://opensubtitles-v3.strem.io/manifest.json"),
    offer("SubDL", About::Subtitles, true, "https://api3.subdl.com/manifest.json"),
    offer("Streaming Catalogs", About::Platforms, false, "https://7a82163c306e-stremio-netflix-catalog-addon.baby-beamup.club/manifest.json"),
    offer("TMDB Collections", About::Sagas, false, "https://61ab9c85a149-tmdb-collections.baby-beamup.club/manifest.json"),
    offer("Anime Kitsu", About::Anime, false, "https://anime-kitsu.strem.fun/manifest.json"),
    offer("Trakt", About::Lists, false, "https://2ecbbd610840-trakt.baby-beamup.club/manifest.json"),
    offer("Simkl", About::Lists, true, "https://stremio-simkl-backend.nktfh100.com/manifest.json"),
    offer("MDBList", About::Lists, true, "https://1fe84bc728af-stremio-mdblist.baby-beamup.club/manifest.json"),
    offer("StreamBridge (Emby)", About::OwnServer, true, "https://39427cdac546-streambridge.baby-beamup.club/manifest.json"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addon::{DEFAULT_ADDONS, normalize_url};
    #[test]
    fn short_and_installable() {
        for o in &OFFERS {
            assert_eq!(normalize_url(o.url).unwrap(), o.url);
            assert_eq!(OFFERS.iter().filter(|x| x.url == o.url).count(), 1, "{}", o.name);
        }
        // Whoever removes a default one can put it back from here.
        assert!(DEFAULT_ADDONS.iter().all(|d| OFFERS.iter().any(|o| o.url == *d)));
        assert_eq!(OFFERS[3].page(), "https://api3.subdl.com/configure");
    }
}
