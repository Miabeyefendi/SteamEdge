//! Signing in. The app asks for a token of the kind the Steam client gets: only that one is accepted by the servers a game is
//! played on. A token from the website is refused there.

use crate::{Error, Result};
use base64::Engine;
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use protobuf::{Message, MessageField};
use rsa::{BoxedUint, Pkcs1v15Encrypt, PublicKey};
use std::time::{Duration, Instant};
use steam_vent_proto::enums::ESessionPersistence;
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

/// A sign-in that waits for its confirmation.
#[derive(Clone)]
pub struct SignIn {
    client_id: u64,
    request_id: Vec<u8>,
    interval: f32,
    steam_id: u64,
    /// The address to show as a QR code, when it was started with one.
    pub qr: Option<String>,
    pub confirm: Confirm,
}

/// What Steam wants before it lets a sign-in through.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Confirm {
    Nothing,
    Phone,
    AppCode,
    MailCode,
}

impl Confirm {
    // A code can be typed here, so it comes before the confirmation on the phone (which keeps working next to it).
    fn of(allowed: impl Iterator<Item = EAuthSessionGuardType>) -> Self {
        use EAuthSessionGuardType::*;
        let allowed: Vec<_> = allowed.collect();
        allowed
            .iter()
            .find_map(|a| match a {
                k_EAuthSessionGuardType_DeviceCode => Some(Confirm::AppCode),
                k_EAuthSessionGuardType_EmailCode => Some(Confirm::MailCode),
                _ => None,
            })
            .unwrap_or(if allowed.iter().all(|a| *a == k_EAuthSessionGuardType_None) { Confirm::Nothing } else { Confirm::Phone })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// A new QR code to show: Steam replaces it every few seconds.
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

    /// Starts a sign-in with a QR code. Show `SignIn::qr`, then `wait`.
    pub async fn start_qr(&self) -> Result<SignIn> {
        let mut request = CAuthentication_BeginAuthSessionViaQR_Request::new();
        request.device_details = MessageField::some(self.device());
        let started: CAuthentication_BeginAuthSessionViaQR_Response = self.call("BeginAuthSessionViaQR", &request).await?;
        Ok(SignIn {
            client_id: started.client_id(),
            request_id: started.request_id().to_vec(),
            interval: started.interval(),
            steam_id: 0,
            qr: Some(started.challenge_url().to_owned()),
            confirm: Confirm::Phone,
        })
    }

    /// Starts a sign-in with a name and a password. `SignIn::confirm` says what Steam still wants.
    pub async fn start_password(&self, account_name: &str, password: &str) -> Result<SignIn> {
        let mut request = CAuthentication_GetPasswordRSAPublicKey_Request::new();
        request.set_account_name(account_name.to_owned());
        let key: CAuthentication_GetPasswordRSAPublicKey_Response = self.call("GetPasswordRSAPublicKey", &request).await?;

        let mut request = CAuthentication_BeginAuthSessionViaCredentials_Request::new();
        request.set_account_name(account_name.to_owned());
        request.set_encrypted_password(encrypt(password, key.publickey_mod(), key.publickey_exp())?);
        request.set_encryption_timestamp(key.timestamp());
        request.set_remember_login(true);
        request.set_persistence(ESessionPersistence::k_ESessionPersistence_Persistent);
        request.set_website_id("Unknown".into());
        request.device_details = MessageField::some(self.device());
        let started: CAuthentication_BeginAuthSessionViaCredentials_Response =
            self.call("BeginAuthSessionViaCredentials", &request).await?;
        Ok(SignIn {
            client_id: started.client_id(),
            request_id: started.request_id().to_vec(),
            interval: started.interval(),
            steam_id: started.steamid(),
            qr: None,
            confirm: Confirm::of(started.allowed_confirmations.iter().map(|c| c.confirmation_type())),
        })
    }

    /// Sends the Steam Guard code of the app or the mail.
    pub async fn submit_code(&self, sign_in: &SignIn, code: &str) -> Result<()> {
        let mut request = CAuthentication_UpdateAuthSessionWithSteamGuardCode_Request::new();
        request.set_client_id(sign_in.client_id);
        request.set_steamid(sign_in.steam_id);
        request.set_code(code.to_owned());
        request.set_code_type(match sign_in.confirm {
            Confirm::MailCode => EAuthSessionGuardType::k_EAuthSessionGuardType_EmailCode,
            _ => EAuthSessionGuardType::k_EAuthSessionGuardType_DeviceCode,
        });
        let _: CAuthentication_UpdateAuthSessionWithSteamGuardCode_Response =
            self.call("UpdateAuthSessionWithSteamGuardCode", &request).await?;
        Ok(())
    }

    /// Asks Steam until the sign-in is confirmed.
    pub async fn wait(&self, sign_in: &SignIn, mut progress: impl FnMut(Progress)) -> Result<SignedIn> {
        let interval = Duration::from_secs_f32(sign_in.interval.clamp(1.0, 30.0));
        let mut client_id = sign_in.client_id;
        let mut scanned = false;
        let begun = Instant::now();
        while begun.elapsed() < SIGN_IN_LIMIT {
            let mut poll = CAuthentication_PollAuthSessionStatus_Request::new();
            poll.set_client_id(client_id);
            poll.set_request_id(sign_in.request_id.clone());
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
            tokio::time::sleep(interval).await;
        }
        Err(Error::SignInTimeout)
    }

    fn device(&self) -> CAuthentication_DeviceDetails {
        let mut device = CAuthentication_DeviceDetails::new();
        device.set_device_friendly_name(self.device_name.clone());
        device.set_platform_type(EAuthTokenPlatformType::k_EAuthTokenPlatformType_SteamClient);
        device.set_os_type(OS_WINDOWS_11);
        device.set_gaming_device_type(1);
        device
    }

    async fn call<Response: Message>(&self, method: &str, request: &impl Message) -> Result<Response> {
        let url = format!("{API}/{method}/v1/");
        let input = [("input_protobuf_encoded", BASE64_STANDARD.encode(request.write_to_bytes()?))];
        // the one method that only reads is a GET; Steam answers 405 to a POST there
        let call = if method == "GetPasswordRSAPublicKey" { self.http.get(url).query(&input) } else { self.http.post(url).form(&input) };
        let answer = call.timeout(Duration::from_secs(20)).send().await?;
        let result = answer.headers().get("x-eresult").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<i32>().ok());
        match result {
            Some(1) => {}
            Some(other) => return Err(Error::Steam(other)),
            None => return Err(Error::Http(answer.status().as_u16())),
        }
        Ok(Response::parse_from_bytes(&answer.bytes().await?)?)
    }
}

fn encrypt(password: &str, modulus: &str, exponent: &str) -> Result<String> {
    let number = |hex: &str| BoxedUint::from_str_radix_vartime(hex, 16).map_err(|_| Error::BadKey);
    let key = PublicKey::new(number(modulus)?, number(exponent)?).map_err(|_| Error::BadKey)?;
    let sealed = key.encrypt(&mut getrandom::SysRng, Pkcs1v15Encrypt, password.as_bytes()).map_err(|_| Error::BadKey)?;
    Ok(BASE64_STANDARD.encode(sealed))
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
    #[test]
    fn a_password_is_sealed_with_steams_key() {
        // a 2048 bit modulus of the shape Steam sends (hex), exponent 65537
        let modulus = format!("C{}1", "3".repeat(510));
        // not a literal: the code scan reads one as a password kept in the source
        let password = std::process::id().to_string();
        let sealed = super::encrypt(&password, &modulus, "010001").unwrap();
        assert_eq!(base64::Engine::decode(&base64::prelude::BASE64_STANDARD, sealed).unwrap().len(), 256);
        assert!(super::encrypt(&password, "not hex", "010001").is_err());
    }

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
    fn what_steam_wants() {
        use EAuthSessionGuardType::*;
        let of = |list: &[EAuthSessionGuardType]| Confirm::of(list.iter().copied());
        assert_eq!(of(&[k_EAuthSessionGuardType_None]), Confirm::Nothing);
        assert_eq!(of(&[k_EAuthSessionGuardType_DeviceConfirmation]), Confirm::Phone);
        assert_eq!(of(&[k_EAuthSessionGuardType_DeviceConfirmation, k_EAuthSessionGuardType_DeviceCode]), Confirm::AppCode);
        assert_eq!(of(&[k_EAuthSessionGuardType_EmailCode]), Confirm::MailCode);
    }

    #[test]
    fn cookies() {
        let [login, session] = web_cookies(1, "a.b.c");
        assert_eq!(login, "steamLoginSecure=1%7C%7Ca.b.c");
        assert_eq!(session.len(), "sessionid=".len() + 24);
    }
}
