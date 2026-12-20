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
    still: reqwest::Client,
    proxy: Option<Url>,
}

impl Network {
    /// An empty text means no proxy; `Error::BadProxy` is an address that cannot be used.
    pub fn new(proxy: &str) -> Result<Self> {
        let proxy = parse_proxy(proxy)?;
        let builder = || -> Result<reqwest::ClientBuilder> {
            let http = reqwest::Client::builder().user_agent(USER_AGENT).connect_timeout(Duration::from_secs(20));
            Ok(match &proxy {
                Some(url) => http.proxy(reqwest::Proxy::all(url.as_str())?),
                None => http,
            })
        };
        let http = builder()?.build()?;
        let still = builder()?.redirect(reqwest::redirect::Policy::none()).build()?;
        Ok(Network { http, still, proxy })
    }

    /// The same client that does not follow redirects: a cookie that comes with one can be read.
    pub(crate) fn still(&self) -> &reqwest::Client {
        &self.still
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

/// A proxy on 127.0.0.1 for the app window, as src/core/localProxy.js: the window always goes through it, and it sends the traffic through the
/// proxy of the account on screen, or directly when that account has none. A browser cannot sign in to a proxy by itself, and the window's proxy
/// can only be set when it is made; this one changes its way out at once when another account comes on screen.
pub struct Relay {
    port: u16,
    upstream: Arc<std::sync::Mutex<Option<Url>>>,
}

impl Relay {
    /// Listens on a free port of 127.0.0.1; `run` has to be called inside the runtime.
    pub fn bind() -> Result<(Relay, std::net::TcpListener)> {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        Ok((Relay { port, upstream: Arc::default() }, listener))
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The way out from now on: a proxy address, or an empty text for directly. Connections already open stay as they are.
    pub fn route(&self, proxy: &str) -> Result<()> {
        *self.upstream.lock().unwrap() = parse_proxy(proxy)?;
        Ok(())
    }

    pub async fn run(&self, listener: std::net::TcpListener) {
        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
        while let Ok((client, _)) = listener.accept().await {
            let upstream = self.upstream.lock().unwrap().clone();
            tokio::spawn(async move {
                let _ = relay_one(client, upstream).await;
            });
        }
    }
}

async fn open(upstream: Option<&Url>, host: &str, port: u16) -> Result<Box<dyn Pipe>> {
    match upstream {
        Some(proxy) => through(proxy, host, port).await,
        None => Ok(Box::new(TcpStream::connect((host, port)).await?)),
    }
}

async fn relay_one(mut client: TcpStream, upstream: Option<Url>) -> Result<()> {
    // byte by byte up to the empty line: what follows belongs to the target
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 * 1024 {
            return Err(refused("too long a request"));
        }
        head.push(client.read_u8().await?);
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split(' ');
    let (method, target, version) =
        (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next().unwrap_or("HTTP/1.1"));
    if method == "CONNECT" {
        // https (and anything else over TLS): answered once the tunnel is open
        let Some((host, port)) = target.rsplit_once(':') else {
            client.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await?;
            return Ok(());
        };
        let (host, port) = (host.trim_matches(['[', ']']), port.parse::<u16>().unwrap_or(0));
        if host.is_empty() || port == 0 {
            client.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await?;
            return Ok(());
        }
        let mut pipe = match open(upstream.as_ref(), host, port).await {
            Ok(pipe) => pipe,
            Err(e) => {
                client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await?;
                return Err(e);
            }
        };
        client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await?;
        tokio::io::copy_bidirectional(&mut client, &mut pipe).await?;
        return Ok(());
    }
    // a plain http request: it comes with the full address and goes out on a connection of its own, closed after the answer
    let Some(url) = Url::parse(target).ok().filter(|u| u.scheme() == "http") else {
        client.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nConnection: close\r\n\r\n").await?;
        return Ok(());
    };
    let (Some(host), port) = (url.host_str().map(|h| h.trim_matches(['[', ']']).to_owned()), url.port_or_known_default().unwrap_or(80))
    else {
        client.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n").await?;
        return Ok(());
    };
    let mut pipe = match open(upstream.as_ref(), &host, port).await {
        Ok(pipe) => pipe,
        Err(e) => {
            client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n").await?;
            return Err(e);
        }
    };
    let path = &url[url::Position::BeforePath..url::Position::AfterQuery];
    let mut out = format!("{method} {path} {version}\r\n");
    for line in lines.filter(|l| !l.is_empty()) {
        let name = line.split(':').next().unwrap_or_default().trim().to_ascii_lowercase();
        if !matches!(name.as_str(), "proxy-connection" | "proxy-authorization" | "connection" | "keep-alive") {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out.push_str("Connection: close\r\n\r\n");
    pipe.write_all(out.as_bytes()).await?;
    tokio::io::copy_bidirectional(&mut client, &mut pipe).await?;
    Ok(())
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

    // The relay without a proxy behind it: a CONNECT reaches the target, and a plain request goes out in origin form with its connection closed
    #[tokio::test]
    async fn the_relay_goes_out_directly() {
        let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_port = target.local_addr().unwrap().port();
        tokio::spawn(async move {
            for _ in 0..2 {
                let (mut pipe, _) = target.accept().await.unwrap();
                let mut got = vec![0; 4];
                pipe.read_exact(&mut got).await.unwrap();
                if got == b"ping" {
                    pipe.write_all(b"pong").await.unwrap();
                } else {
                    let mut rest = Vec::new();
                    while !rest.ends_with(b"\r\n\r\n") {
                        rest.push(pipe.read_u8().await.unwrap());
                    }
                    let request = format!("{}{}", String::from_utf8_lossy(&got), String::from_utf8_lossy(&rest));
                    assert!(request.starts_with("GET /a?b=1 HTTP/1.1\r\n"), "{request}");
                    assert!(request.contains("Connection: close") && !request.contains("Proxy-Connection"), "{request}");
                    pipe.write_all(b"HTTP/1.1 204 No Content\r\n\r\n").await.unwrap();
                }
            }
        });
        let (relay, listener) = Relay::bind().unwrap();
        let port = relay.port();
        tokio::spawn(async move { relay.run(listener).await });
        let mut c = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        c.write_all(format!("CONNECT 127.0.0.1:{target_port} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).await.unwrap();
        let mut answer = vec![0; b"HTTP/1.1 200 Connection Established\r\n\r\n".len()];
        c.read_exact(&mut answer).await.unwrap();
        assert!(answer.starts_with(b"HTTP/1.1 200"));
        c.write_all(b"ping").await.unwrap();
        let mut pong = [0; 4];
        c.read_exact(&mut pong).await.unwrap();
        assert_eq!(&pong, b"pong");
        let mut p = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let ask = format!("GET http://127.0.0.1:{target_port}/a?b=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nProxy-Connection: keep-alive\r\n\r\n");
        p.write_all(ask.as_bytes()).await.unwrap();
        let mut reply = Vec::new();
        p.read_to_end(&mut reply).await.unwrap();
        assert!(reply.starts_with(b"HTTP/1.1 204"));
    }

    #[test]
    fn the_relay_takes_only_usable_addresses() {
        let (relay, _listener) = Relay::bind().unwrap();
        assert!(relay.route("socks5://u:p@host:1080").is_ok() && relay.route("").is_ok());
        assert!(relay.route("http://host").is_err());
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
