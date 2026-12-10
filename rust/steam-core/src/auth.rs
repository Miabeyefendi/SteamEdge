//! Signing in. The app asks for a token of the kind the Steam client gets: only that one is accepted by the servers a game is
//! played on. A token from the website is refused there.

use crate::{Error, Result};
use base64::Engine;
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use protobuf::{Message, MessageField};
use std::time::{Duration, Instant};
use steam_vent_proto::steammessages_auth_steamclient::*;

const API: &str = "https://api.steampowered.com/IAuthenticationService";
const OS_WINDOWS_11: i32 = 20;
// Steam closes a sign-in nobody confirms; the app stops asking at about the same time.
const SIGN_IN_LIMIT: Duration = Duration::from_secs(300);

/// The result of a sign-in. No `Debug`: it must not reach a log.
pub struct SignedIn {
    pub account_name: String,
    pub steam_id: u64,
    pub refresh_token: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// Show this address as a QR code. Steam replaces it every few seconds.
    Qr(String),
    /// The code was scanned; the confirmation on the phone is still missing.
    Scanned,
}

pub struct Auth {
    http: reqwest::Client,
    device_name: String,
}

impl Auth {
    /// `device_name` is what the account's list of signed-in devices shows.
    pub fn new(http: reqwest::Client, device_name: impl Into<String>) -> Self {
        Auth { http, device_name: device_name.into() }
    }

    /// Signs in with a QR code. `progress` gets the first code at once.
    pub async fn with_qr(&self, mut progress: impl FnMut(Progress)) -> Result<SignedIn> {
        let mut device = CAuthentication_DeviceDetails::new();
        device.set_device_friendly_name(self.device_name.clone());
        device.set_platform_type(EAuthTokenPlatformType::k_EAuthTokenPlatformType_SteamClient);
        device.set_os_type(OS_WINDOWS_11);
        device.set_gaming_device_type(1);
        let mut request = CAuthentication_BeginAuthSessionViaQR_Request::new();
        request.device_details = MessageField::some(device);
        let started: CAuthentication_BeginAuthSessionViaQR_Response = self.call("BeginAuthSessionViaQR", &request).await?;
        progress(Progress::Qr(started.challenge_url().to_owned()));

        let interval = Duration::from_secs_f32(started.interval().clamp(1.0, 30.0));
        let mut client_id = started.client_id();
        let mut scanned = false;
        let begun = Instant::now();
        while begun.elapsed() < SIGN_IN_LIMIT {
            tokio::time::sleep(interval).await;
            let mut poll = CAuthentication_PollAuthSessionStatus_Request::new();
            poll.set_client_id(client_id);
            poll.set_request_id(started.request_id().to_vec());
            let status: CAuthentication_PollAuthSessionStatus_Response = self.call("PollAuthSessionStatus", &poll).await?;
            if status.new_client_id() != 0 {
                client_id = status.new_client_id();
            }
            if !status.new_challenge_url().is_empty() {
                progress(Progress::Qr(status.new_challenge_url().to_owned()));
            }
            if status.had_remote_interaction() && !scanned {
                scanned = true;
                progress(Progress::Scanned);
            }
            if !status.refresh_token().is_empty() {
                return Ok(SignedIn {
                    account_name: status.account_name().to_owned(),
                    steam_id: steam_id_of(status.refresh_token())?,
                    refresh_token: status.refresh_token().to_owned(),
                });
            }
        }
        Err(Error::SignInTimeout)
    }

    async fn call<Response: Message>(&self, method: &str, request: &impl Message) -> Result<Response> {
        let body = BASE64_STANDARD.encode(request.write_to_bytes()?);
        let answer = self
            .http
            .post(format!("{API}/{method}/v1/"))
            .form(&[("input_protobuf_encoded", body)])
            .timeout(Duration::from_secs(20))
            .send()
            .await?;
        let result = answer.headers().get("x-eresult").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<i32>().ok());
        match result {
            Some(1) => {}
            Some(other) => return Err(Error::Steam(other)),
            None => return Err(Error::Http(answer.status().as_u16())),
        }
        Ok(Response::parse_from_bytes(&answer.bytes().await?)?)
    }
}

#[derive(serde::Deserialize)]
struct Claims {
    sub: String,
}

/// The account a token belongs to, read from the token itself.
pub fn steam_id_of(token: &str) -> Result<u64> {
    let payload = token.split('.').nth(1).ok_or(Error::BadToken)?;
    let json = BASE64_URL_SAFE_NO_PAD.decode(payload).map_err(|_| Error::BadToken)?;
    let claims: Claims = serde_json::from_slice(&json).map_err(|_| Error::BadToken)?;
    claims.sub.parse().map_err(|_| Error::BadToken)
}

/// The cookies of the community and store pages. For this kind of token the access token is the session.
pub fn web_cookies(steam_id: u64, access_token: &str) -> [String; 2] {
    let session: [u8; 12] = rand::random();
    let session: String = session.iter().map(|b| format!("{b:02x}")).collect();
    [format!("steamLoginSecure={steam_id}%7C%7C{access_token}"), format!("sessionid={session}")]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_of_a_token() {
        let payload = BASE64_URL_SAFE_NO_PAD.encode(r#"{"iss":"steam","sub":"76561197960287930"}"#);
        assert_eq!(steam_id_of(&format!("h.{payload}.s")).unwrap(), 76561197960287930);
        for bad in ["", "a.b", "a.!!.c", "a.e30.c"] {
            assert!(matches!(steam_id_of(bad), Err(Error::BadToken)));
        }
    }

    #[test]
    fn cookies() {
        let [login, session] = web_cookies(1, "a.b.c");
        assert_eq!(login, "steamLoginSecure=1%7C%7Ca.b.c");
        assert_eq!(session.len(), "sessionid=".len() + 24);
    }
}
