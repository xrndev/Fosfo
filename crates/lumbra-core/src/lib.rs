//! Lumbra's core. No interface and no dependencies on a particular operating system.
pub mod addon;
pub mod catalog;
pub mod cast;
pub mod debrid;
pub mod download;
pub mod files;
pub mod filter;
pub mod guide;
pub mod http;
pub mod lang;
pub mod news;
pub mod people;
pub mod plugin;
pub mod release;
pub mod share;
pub mod skip;
pub mod store;
pub mod sagas;
pub mod subs;
pub mod sync;
pub mod taste;
pub mod time;
pub mod import;
pub mod link;
pub mod m3u;
pub mod market;
pub mod together;
pub mod trakt;
pub mod translate;
pub mod transfer;
pub mod update;
pub mod voice;

#[derive(Debug)]
pub enum Error {
    Network(String),
    /// HTTP response with an error.
    Status(u16),
    TooLarge,
    Data(String),
    /// Wrong or expired debrid key.
    Unauthorized,
    /// The service has not downloaded the file yet.
    NotCached,
    NoVideo,
    Service(String),
    Plugin(String),
    Timeout,
    Storage(String),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(e) => write!(f, "network: {e}"),
            Self::Status(s) => write!(f, "the server answered {s}"),
            Self::TooLarge => f.write_str("response too large"),
            Self::Data(e) => write!(f, "invalid data: {e}"),
            Self::Unauthorized => f.write_str("invalid key"),
            Self::NotCached => f.write_str("not cached"),
            Self::NoVideo => f.write_str("it does not contain the requested video"),
            Self::Service(e) => write!(f, "service: {e}"),
            Self::Plugin(e) => write!(f, "plugin: {e}"),
            Self::Timeout => f.write_str("timed out"),
            Self::Storage(e) => write!(f, "storage: {e}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        // Without the URL: it may contain debrid or add-on keys.
        let e = e.without_url();
        if e.is_timeout() { Self::Timeout } else { Self::Network(e.to_string()) }
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self { Self::Data(e.to_string()) }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self { Self::Storage(e.to_string()) }
}
pub type Result<T> = std::result::Result<T, Error>;
