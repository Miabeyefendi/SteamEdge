//! Steam for SteamEdge: sign-in, the connection to Steam's servers and the statistics of a game. No Steam client is needed.

pub mod achievements;
pub mod auth;
pub mod client;
pub mod engine;
pub mod farm;
pub mod keyvalues;
pub mod library;
pub mod market;
pub mod network;
pub mod realistic;
pub mod stats;
pub mod sync;
pub mod update;
pub mod web;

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
    #[error("unreadable answer")]
    BadAnswer,
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("the address of the proxy cannot be used")]
    BadProxy,
    #[error("the proxy refused: {0}")]
    Proxy(String),
    #[error("not connected")]
    NotConnected,
    #[error("no answer by the deadline")]
    Deadline,
    #[error("the Family View PIN was refused")]
    ParentalPin,
    /// What was being asked for, as a text of the interface
    #[error("{0}: {1}")]
    At(&'static str, Box<Error>),
    /// A text of the interface, translated by the app
    #[error("{0}")]
    Said(&'static str),
    #[error("the sign-in was not confirmed in time")]
    SignInTimeout,
}

impl Error {
    /// Steam's own number for what went wrong, when it gave one.
    pub fn eresult(&self) -> Option<i32> {
        use steam_vent::{ConnectionError, LoginError, NetworkError};
        match self {
            Error::Steam(code) => Some(*code),
            Error::BadToken => Some(5),
            Error::At(_, inner) => inner.eresult(),
            Error::Network(NetworkError::ApiError(e)) | Error::Connection(ConnectionError::Network(NetworkError::ApiError(e))) => {
                Some(*e as i32)
            }
            Error::Connection(ConnectionError::LoginError(e)) => match e {
                LoginError::InvalidCredentials => Some(5),
                LoginError::RateLimited => Some(84),
                LoginError::Unknown(e) => Some(*e as i32),
                _ => None,
            },
            _ => None,
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
