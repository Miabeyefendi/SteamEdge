//! A live check of the Steam part. Nothing is saved and no achievement is written.
//!
//!   cargo run --example probe -- qr-start          asks Steam for a QR code and stops
//!   cargo run --example probe -- refused           logs on with a made-up token: the refusal has to come from Steam
//!   cargo run --example probe -- live <app id>     signs in with a QR code, shows the game as being played for 20 seconds,
//!                                                  reads its achievements and opens the badge page

use qrcode::{QrCode, render::unicode};
use std::time::Duration;
use steam_core::auth::{Auth, Progress};
use steam_core::client::{Client, Persona};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let http = reqwest::Client::new();
    let auth = Auth::new(http.clone(), "SteamEdge");
    match args.first().map(String::as_str) {
        Some("qr-start") => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let mut tx = Some(tx);
            tokio::select! {
                result = auth.with_qr(|p| if let (Progress::Qr(url), Some(tx)) = (p, tx.take()) { let _ = tx.send(url); }) => { result?; }
                url = rx => println!("QR address received: {}", url?.starts_with("https://s.team/q/")),
            }
        }
        Some("refused") => {
            // {"iss":"steam","sub":"76561197960287930","exp":4102444800}
            let made_up = "x.eyJpc3MiOiJzdGVhbSIsInN1YiI6Ijc2NTYxMTk3OTYwMjg3OTMwIiwiZXhwIjo0MTAyNDQ0ODAwfQ.x";
            match Client::log_on("steamedge_probe", made_up).await {
                Ok(_) => println!("logged on, which must not happen"),
                Err(e) => println!("refused: {e}"),
            }
        }
        Some("live") => {
            let app_id: u32 = args.get(1).ok_or("app id missing")?.parse()?;
            let signed_in = auth
                .with_qr(|p| match p {
                    Progress::Qr(url) => match QrCode::new(&url) {
                        Ok(code) => {
                            println!("{}\nScan it with the Steam app.", code.render::<unicode::Dense1x2>().quiet_zone(true).build())
                        }
                        Err(e) => println!("QR: {e}"),
                    },
                    Progress::Scanned => println!("Scanned, confirm on the phone."),
                })
                .await?;
            println!("1. signed in");
            let client = Client::log_on(&signed_in.account_name, &signed_in.refresh_token).await?;
            println!("2. logged on, profile name received: {}", !client.persona_name.is_empty());
            client.set_persona(Persona::Online).await?;
            client.play(&[app_id]).await?;
            println!("3. {app_id} is shown as being played for 20 seconds: look at the profile");
            match client.game_stats(app_id).await? {
                Some(s) => {
                    println!("4. achievements: {} of {}", s.achievements.iter().filter(|a| s.unlocked(a)).count(), s.achievements.len())
                }
                None => println!("4. this game has no achievements"),
            }
            let cookies = client.web_cookies().await?.join("; ");
            let page = http
                .get(format!("https://steamcommunity.com/profiles/{}/badges/?l=english", client.steam_id))
                .header("Cookie", cookies)
                .send()
                .await?;
            let status = page.status();
            println!("5. badge page: {status}, signed in: {}", page.text().await?.contains("g_steamID = \""));
            tokio::time::sleep(Duration::from_secs(20)).await;
            client.play(&[]).await?;
            tokio::time::sleep(Duration::from_secs(1)).await;
            println!("6. game closed");
        }
        _ => println!("usage: probe qr-start | probe refused | probe live <app id>"),
    }
    Ok(())
}
