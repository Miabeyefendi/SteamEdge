//! Steam for SteamEdge: sign-in, the connection to Steam's servers and the statistics of a game. No Steam client is needed.

pub mod auth;
pub mod client;
pub mod keyvalues;
pub mod stats;

/// What can go wrong between the app and Steam.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Steam answered EResult {0}")]
    Steam(i32),
    #[error("HTTP {0}")]
    Http(u16),
    #[error("request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("unreadable answer: {0}")]
    Decode(#[from] protobuf::Error),
    #[error("connection: {0}")]
    Connection(#[from] steam_vent::ConnectionError),
    #[error("network: {0}")]
    Network(#[from] steam_vent::NetworkError),
    #[error("server list: {0}")]
    Servers(#[from] steam_vent::ServerDiscoveryError),
    #[error("the login token cannot be read")]
    BadToken,
    #[error("Steam's password key cannot be used")]
    BadKey,
    #[error("the sign-in was not confirmed in time")]
    SignInTimeout,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
