//! How an account reaches Steam: directly or through its own proxy. With a proxy set nothing ever goes out directly, not even a name lookup.

use crate::{Error, Result};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use bytes::BytesMut;
use futures_util::{SinkExt, StreamExt, future};
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use std::sync::Arc;
use std::time::Duration;
use steam_vent::connection::UnAuthenticatedConnection;
use steam_vent::{DiscoverOptions, NetworkError, ServerList};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::Connector;
use tokio_tungstenite::tungstenite::Message;
use url::Url;

/// Steam's newer market pages expect the name of a browser.
pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

trait Pipe: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Pipe for T {}

/// No `Debug`: the address can hold a password.
#[derive(Clone)]
pub struct Network {
    http: reqwest::Client,
    proxy: Option<Url>,
}

impl Network {
    /// An empty text means no proxy; `Error::BadProxy` is an address that cannot be used.
    pub fn new(proxy: &str) -> Result<Self> {
        let proxy = parse_proxy(proxy)?;
        let mut http = reqwest::Client::builder().user_agent(USER_AGENT).connect_timeout(Duration::from_secs(20));
        http = match &proxy {
            Some(url) => http.proxy(reqwest::Proxy::all(url.as_str())?),
            None => http,
        };
        Ok(Network { http: http.build()?, proxy })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// A client for GitHub's release files: it follows a redirect only to one of `hosts` over https, at most five times.
    pub(crate) fn release_client(&self, hosts: &'static [&'static str]) -> Result<reqwest::Client> {
        let policy = reqwest::redirect::Policy::custom(move |attempt| {
            let url = attempt.url();
            let allowed = url.scheme() == "https" && url.host_str().is_some_and(|h| hosts.contains(&h));
            if attempt.previous().len() > 5 || !allowed { attempt.stop() } else { attempt.follow() }
        });
        let mut http = reqwest::Client::builder().user_agent("SteamEdge").connect_timeout(Duration::from_secs(12)).redirect(policy);
        if let Some(url) = &self.proxy {
            http = http.proxy(reqwest::Proxy::all(url.as_str())?);
        }
        Ok(http.build()?)
    }

    /// Whether Steam answers at all, whatever the answer is.
    pub async fn steam_answers(&self) -> bool {
        let url = "https://api.steampowered.com/ISteamWebAPIUtil/GetServerInfo/v1/";
        self.http.get(url).timeout(Duration::from_secs(8)).send().await.is_ok()
    }

    pub(crate) async fn connect(&self) -> Result<UnAuthenticatedConnection> {
        let options = DiscoverOptions::default().with_web_client(self.http.clone());
        let address = ServerList::discover_with(options).await?.pick_ws();
        let url = Url::parse(&address).map_err(|_| Error::BadAnswer)?;
        let (host, port) = (url.host_str().ok_or(Error::BadAnswer)?, url.port_or_known_default().unwrap_or(443));
        let pipe: Box<dyn Pipe> = match &self.proxy {
            Some(proxy) => through(proxy, host, port).await?,
            None => Box::new(TcpStream::connect((host, port)).await?),
        };
        let tls = Connector::Rustls(tls_config());
        let (socket, _) =
            tokio_tungstenite::client_async_tls_with_config(address, pipe, None, Some(tls)).await.map_err(NetworkError::from)?;
        let (write, read) = socket.split();
        Ok(UnAuthenticatedConnection::from_sender_receiver(
            write.sink_map_err(NetworkError::from).with(|m: BytesMut| future::ready(Ok::<_, NetworkError>(Message::binary(m)))),
            read.map(|m| m.map(|m| BytesMut::from(m.into_data())).map_err(NetworkError::from)),
        )
        .await?)
    }
}

fn parse_proxy(text: &str) -> Result<Option<Url>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let full = if text.contains("://") { text.to_owned() } else { format!("http://{text}") };
    // socks5h: the proxy looks the names up, they do not reach the local DNS
    let full = full.strip_prefix("socks5://").map_or_else(|| full.clone(), |rest| format!("socks5h://{rest}"));
    let url = Url::parse(&full).map_err(|_| Error::BadProxy)?;
    let usable =
        matches!(url.scheme(), "http" | "https" | "socks5h") && url.host_str().is_some_and(|h| !h.is_empty()) && url.port().is_some();
    if usable { Ok(Some(url)) } else { Err(Error::BadProxy) }
}

fn tls_config() -> Arc<ClientConfig> {
    // Only the first call does something
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    Arc::new(ClientConfig::builder().with_root_certificates(roots).with_no_client_auth())
}

fn refused(why: impl std::fmt::Display) -> Error {
    Error::Proxy(why.to_string())
}

async fn through(proxy: &Url, host: &str, port: u16) -> Result<Box<dyn Pipe>> {
    let name = proxy.host_str().ok_or(Error::BadProxy)?.trim_matches(['[', ']']).to_owned();
    let plain = TcpStream::connect((name.as_str(), proxy.port().ok_or(Error::BadProxy)?)).await?;
    let mut pipe: Box<dyn Pipe> = if proxy.scheme() == "https" {
        let server = ServerName::try_from(name).map_err(|_| Error::BadProxy)?;
        Box::new(tokio_rustls::TlsConnector::from(tls_config()).connect(server, plain).await?)
    } else {
        Box::new(plain)
    };
    let decoded = |s: &str| percent_encoding::percent_decode_str(s).collect::<Vec<u8>>();
    let login = (!proxy.username().is_empty()).then(|| (decoded(proxy.username()), decoded(proxy.password().unwrap_or_default())));
    if proxy.scheme() == "socks5h" {
        socks(&mut pipe, login, host, port).await?;
    } else {
        http_connect(&mut pipe, login, host, port).await?;
    }
    Ok(pipe)
}

type Login = Option<(Vec<u8>, Vec<u8>)>;

async fn http_connect(pipe: &mut Box<dyn Pipe>, login: Login, host: &str, port: u16) -> Result<()> {
    let mut ask = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
    if let Some((user, password)) = login {
        let both = [user, password].join(&b':');
        ask.push_str(&format!("Proxy-Authorization: Basic {}\r\n", BASE64_STANDARD.encode(both)));
    }
    ask.push_str("\r\n");
    pipe.write_all(ask.as_bytes()).await?;
    pipe.flush().await?;
    // byte by byte: what follows the empty line already belongs to Steam
    let mut answer = Vec::new();
    while !answer.ends_with(b"\r\n\r\n") {
        if answer.len() > 8192 {
            return Err(refused("too long an answer"));
        }
        answer.push(pipe.read_u8().await?);
    }
    let first = String::from_utf8_lossy(&answer).lines().next().unwrap_or_default().to_owned();
    if first.split(' ').nth(1) == Some("200") { Ok(()) } else { Err(refused(first)) }
}

async fn socks(pipe: &mut Box<dyn Pipe>, login: Login, host: &str, port: u16) -> Result<()> {
    let length = |part: &[u8]| u8::try_from(part.len()).map_err(|_| Error::BadProxy);
    let method = if login.is_some() { 2 } else { 0 };
    pipe.write_all(&[5, 1, method]).await?;
    let mut chosen = [0; 2];
    pipe.read_exact(&mut chosen).await?;
    if chosen != [5, method] {
        return Err(refused("SOCKS sign-in method"));
    }
    if let Some((user, password)) = login {
        let mut ask = vec![1, length(&user)?];
        ask.extend(&user);
        ask.push(length(&password)?);
        ask.extend(&password);
        pipe.write_all(&ask).await?;
        let mut answer = [0; 2];
        pipe.read_exact(&mut answer).await?;
        if answer[1] != 0 {
            return Err(refused("SOCKS user name or password"));
        }
    }
    let mut ask = vec![5, 1, 0, 3, length(host.as_bytes())?];
    ask.extend(host.as_bytes());
    ask.extend(port.to_be_bytes());
    pipe.write_all(&ask).await?;
    let mut answer = [0; 4];
    pipe.read_exact(&mut answer).await?;
    if answer[1] != 0 {
        return Err(refused(format!("SOCKS code {}", answer[1])));
    }
    let address = match answer[3] {
        1 => 4,
        4 => 16,
        _ => usize::from(pipe.read_u8().await?),
    };
    pipe.read_exact(&mut vec![0; address + 2]).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn proxy_addresses() {
        let ok = |t: &str| parse_proxy(t).unwrap().map(|u| u.to_string());
        assert_eq!(ok("  "), None);
        assert_eq!(ok("10.0.0.1:8080").unwrap(), "http://10.0.0.1:8080/");
        assert_eq!(ok("socks5://u:p@host:1080").unwrap(), "socks5h://u:p@host:1080");
        for bad in ["http://host", "ftp://host:21", "socks5://:1080", "://", "host"] {
            assert!(matches!(parse_proxy(bad), Err(Error::BadProxy)), "{bad}");
        }
    }

    // A proxy that checks what it gets, answers and then sends one byte as Steam
    async fn proxy(expect: Vec<(Vec<u8>, Vec<u8>)>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut pipe, _) = listener.accept().await.unwrap();
            for (want, reply) in expect {
                let mut got = vec![0; want.len()];
                pipe.read_exact(&mut got).await.unwrap();
                assert_eq!(String::from_utf8_lossy(&got), String::from_utf8_lossy(&want));
                pipe.write_all(&reply).await.unwrap();
            }
            pipe.write_all(b"S").await.unwrap();
        });
        port
    }

    #[tokio::test]
    async fn through_an_http_proxy() {
        let ask = b"CONNECT cm.steam:443 HTTP/1.1\r\nHost: cm.steam:443\r\nProxy-Authorization: Basic dTpwQHM=\r\n\r\n".to_vec();
        let port = proxy(vec![(ask, b"HTTP/1.1 200 OK\r\nX: y\r\n\r\n".to_vec())]).await;
        let url = parse_proxy(&format!("http://u:p%40s@127.0.0.1:{port}")).unwrap().unwrap();
        assert_eq!(through(&url, "cm.steam", 443).await.unwrap().read_u8().await.unwrap(), b'S');

        let ask = b"CONNECT cm.steam:443 HTTP/1.1\r\nHost: cm.steam:443\r\n\r\n".to_vec();
        let port = proxy(vec![(ask, b"HTTP/1.1 407 Sign in\r\n\r\n".to_vec())]).await;
        let url = parse_proxy(&format!("127.0.0.1:{port}")).unwrap().unwrap();
        assert!(matches!(through(&url, "cm.steam", 443).await, Err(Error::Proxy(_))));
    }

    #[tokio::test]
    async fn through_a_socks_proxy() {
        let port = proxy(vec![
            (vec![5, 1, 2], vec![5, 2]),
            (b"\x01\x01u\x01p".to_vec(), vec![1, 0]),
            (b"\x05\x01\x00\x03\x08cm.steam\x01\xbb".to_vec(), vec![5, 0, 0, 1, 0, 0, 0, 0, 0, 0]),
        ])
        .await;
        let url = parse_proxy(&format!("socks5://u:p@127.0.0.1:{port}")).unwrap().unwrap();
        assert_eq!(through(&url, "cm.steam", 443).await.unwrap().read_u8().await.unwrap(), b'S');
    }
}
