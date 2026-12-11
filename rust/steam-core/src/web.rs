//! Steam's web pages as the account sees them.

use crate::{Error, Result, auth};
use reqwest::{RequestBuilder, Response, StatusCode};
use std::sync::Mutex;
use std::time::Duration;

const COMMUNITY: &str = "https://steamcommunity.com";

/// How patient a request is.
#[derive(Clone, Copy)]
pub struct Patience {
    pub tries: u32,
    pub limit: Duration,
}

impl Patience {
    pub const NORMAL: Patience = Patience { tries: 3, limit: Duration::from_secs(20) };
    pub const SHORT: Patience = Patience { tries: 2, limit: Duration::from_secs(20) };
    pub const ONCE: Patience = Patience { tries: 1, limit: Duration::from_secs(8) };
}

/// The web session of one account. No `Debug`: the cookies are the account.
pub struct Web {
    http: reqwest::Client,
    steam_id: u64,
    access_token: String,
    cookies: Mutex<Vec<String>>,
}

impl Web {
    pub fn new(http: reqwest::Client, steam_id: u64, access_token: String) -> Self {
        let cookies = Mutex::new(auth::web_cookies(steam_id, &access_token).to_vec());
        Web { http, steam_id, access_token, cookies }
    }

    pub fn access_token(&self) -> &str {
        &self.access_token
    }

    pub fn session_id(&self) -> String {
        self.cookies.lock().unwrap().iter().find_map(|c| c.strip_prefix("sessionid=")).unwrap_or_default().to_owned()
    }

    // Steam writes its pages in the language of the account; the cookie keeps them in the one that is read here
    fn cookie_header(&self) -> String {
        format!("{}; Steam_Language=english", self.cookies.lock().unwrap().join("; "))
    }

    /// The account's own pages. A custom address makes Steam redirect; that stays on the same host and keeps the cookies.
    pub fn profile(&self) -> String {
        format!("{COMMUNITY}/profiles/{}", self.steam_id)
    }

    pub fn get(&self, url: impl reqwest::IntoUrl) -> RequestBuilder {
        self.http.get(url)
    }

    pub fn post(&self, url: impl reqwest::IntoUrl) -> RequestBuilder {
        self.http.post(url)
    }

    /// One try and the answer whatever its status: the market reads its own 429 and refusals.
    pub(crate) async fn once(&self, request: RequestBuilder, cookies: bool, place: &'static str) -> Result<Response> {
        let request = if cookies { request.header("Cookie", self.cookie_header()) } else { request };
        request.timeout(Duration::from_secs(20)).send().await.map_err(|e| Error::At(place, Box::new(Error::Request(e.without_url()))))
    }

    pub async fn text(&self, url: &str, patience: Patience, place: &'static str) -> Result<String> {
        self.send(self.get(url), patience, place).await?.text().await.map_err(|e| Error::At(place, Box::new(e.into())))
    }

    pub async fn json(&self, url: &str, patience: Patience, place: &'static str) -> Result<serde_json::Value> {
        self.send(self.get(url), patience, place).await?.json().await.map_err(|e| Error::At(place, Box::new(e.into())))
    }

    /// Sends a request with the account's cookies. What passes by itself (no network, 429, 5xx) is tried again after 1.5 s, 3 s...
    /// `place` names the request in the message of an error.
    pub async fn send(&self, request: RequestBuilder, patience: Patience, place: &'static str) -> Result<Response> {
        self.send_as(request.header("Cookie", self.cookie_header()), patience, place).await
    }

    /// A public address: the account's cookies are not sent where nothing needs them.
    pub async fn public_json(&self, url: &str, patience: Patience, place: &'static str) -> Result<serde_json::Value> {
        self.send_as(self.get(url), patience, place).await?.json().await.map_err(|e| Error::At(place, Box::new(e.into())))
    }

    async fn send_as(&self, request: RequestBuilder, patience: Patience, place: &'static str) -> Result<Response> {
        let request = request.timeout(patience.limit).build()?;
        let mut tried = 0;
        loop {
            tried += 1;
            let again = request.try_clone();
            let this = again.ok_or(Error::BadAnswer)?;
            let (error, passing) = match self.http.execute(this).await {
                Ok(answer) if answer.status().is_success() => return Ok(answer),
                Ok(answer) => {
                    let status = answer.status();
                    (Error::Http(status.as_u16()), status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error())
                }
                Err(e) => (Error::Request(e.without_url()), true),
            };
            if !passing || tried >= patience.tries {
                return Err(Error::At(place, Box::new(error)));
            }
            tokio::time::sleep(Duration::from_millis(1500 << (tried - 1))).await;
        }
    }

    /// Family View: Steam gives a further cookie for the right PIN.
    pub async fn unlock_parental(&self, pin: &str) -> Result<()> {
        let answer = self
            .http
            .post(format!("{COMMUNITY}/parental/ajaxunlock"))
            .header("Cookie", self.cookie_header())
            .header("Referer", format!("{COMMUNITY}/"))
            .header("Origin", COMMUNITY)
            .form(&[("pin", pin), ("sessionid", &self.session_id())])
            .timeout(Duration::from_secs(20))
            .send()
            .await?;
        let given: Vec<String> = answer
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|c| c.to_str().ok()?.split(';').next())
            .filter(|c| c.starts_with("steamparental="))
            .map(str::to_owned)
            .collect();
        let done: serde_json::Value = answer.json().await.unwrap_or_default();
        if done["success"] != true && done["success"] != 1 {
            return Err(Error::ParentalPin);
        }
        if !given.is_empty() {
            let mut cookies = self.cookies.lock().unwrap();
            cookies.retain(|c| !c.starts_with("steamparental="));
            cookies.extend(given);
        }
        Ok(())
    }

    /// The currency of the account's market, as the market page itself names it.
    pub async fn market_currency(&self) -> Result<Option<&'static str>> {
        let page = self.text(&format!("{COMMUNITY}/market/?l=english"), Patience::SHORT, "Pazar kuru").await?;
        Ok(number_after(&page, "\"wallet_currency\"").and_then(currency_name))
    }

    /// The profile page in its XML form.
    pub async fn profile_xml(&self) -> Result<String> {
        self.text(&format!("{}/?xml=1", self.profile()), Patience::ONCE, "Steam profili").await
    }
}

fn number_after(text: &str, key: &str) -> Option<i32> {
    let rest = text[text.find(key)? + key.len()..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// The text of the first element of that name, with or without CDATA.
pub fn xml_text<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let rest = &xml[xml.find(&open)? + open.len()..];
    let rest = rest.strip_prefix("<![CDATA[").unwrap_or(rest);
    let text = rest[..rest.find([']', '<']).unwrap_or(rest.len())].trim();
    (!text.is_empty()).then_some(text)
}

/// Steam's number of a currency as its three letters (ECurrencyCode).
pub fn currency_name(code: i32) -> Option<&'static str> {
    const NAMES: [&str; 47] = [
        "USD", "GBP", "EUR", "CHF", "RUB", "PLN", "BRL", "JPY", "NOK", "IDR", "MYR", "PHP", "SGD", "THB", "VND", "KRW", "TRY", "UAH",
        "MXN", "CAD", "AUD", "NZD", "CNY", "INR", "CLP", "PEN", "COP", "ZAR", "HKD", "TWD", "SAR", "AED", "", "ARS", "ILS", "BYN", "KZT",
        "KWD", "QAR", "CRC", "UYU", "BGN", "HRK", "CZK", "DKK", "HUF", "RON",
    ];
    NAMES.get(usize::try_from(code).ok()?.checked_sub(1)?).copied().filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn currencies() {
        assert_eq!([1, 17, 34, 47].map(currency_name), [Some("USD"), Some("TRY"), Some("ARS"), Some("RON")]);
        assert_eq!([-1, 0, 33, 48].map(currency_name), [None; 4]);
        assert_eq!(number_after(r#"{"wallet_currency" : 17,"x":1}"#, "\"wallet_currency\""), Some(17));
        assert_eq!(number_after("nothing", "\"wallet_currency\""), None);
    }

    #[test]
    fn profile_texts() {
        let xml = "<a><customURL><![CDATA[my name]]></customURL><realname></realname><isLimitedAccount>0</isLimitedAccount></a>";
        assert_eq!(xml_text(xml, "customURL"), Some("my name"));
        assert_eq!(xml_text(xml, "realname"), None);
        assert_eq!(xml_text(xml, "isLimitedAccount"), Some("0"));
        assert_eq!(xml_text(xml, "location"), None);
    }

    #[test]
    fn the_cookies_of_a_request() {
        let web = Web::new(reqwest::Client::new(), 1, "a.b.c".into());
        assert_eq!(web.session_id().len(), 24);
        assert!(web.cookie_header().starts_with("steamLoginSecure=1%7C%7Ca.b.c; sessionid="));
        assert!(web.cookie_header().ends_with("; Steam_Language=english"));
    }
}
