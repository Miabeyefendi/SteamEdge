//! The sale fee as Steam's economy_common.js works it out. There is no web view here to run that script, so its functions
//! (ToValidMarketPrice, CalculateFee, GetTotalWithFees, GetItemPriceFromTotal) are repeated below; the test holds the
//! answers the script itself gave on 2027-01-01.

use serde_json::{Value, json};
use steam_core::web::Web;

use crate::AppHandle;

struct Wallet {
    publisher: f64,
    steam: f64,
    floor: i64,
    step: i64,
}

impl Wallet {
    fn of(w: &Value) -> Self {
        // the fields arrive as text or as numbers
        let number = |key: &str, otherwise: f64| w[key].as_f64().or_else(|| w[key].as_str()?.trim().parse().ok()).unwrap_or(otherwise);
        Wallet {
            publisher: number("wallet_publisher_fee_percent_default", 0.10),
            steam: number("wallet_fee_percent", 0.05),
            floor: number("wallet_market_minimum", 1.0) as i64,
            step: (number("wallet_currency_increment", 1.0) as i64).max(1),
        }
    }

    fn valid(&self, price: i64) -> i64 {
        if price <= self.floor {
            self.floor
        } else if price <= self.step {
            self.step
        } else {
            (price as f64 / self.step as f64 + 0.5).floor() as i64 * self.step
        }
    }

    fn fee(&self, base: i64, share: f64) -> i64 {
        if share > 0.0 { self.valid((base as f64 * share).floor() as i64) } else { 0 }
    }

    /// What the buyer pays when the seller asks `base`.
    fn with_fees(&self, base: i64) -> i64 {
        self.valid(base) + self.fee(base, self.publisher) + self.fee(base, self.steam)
    }

    /// What the seller asks so that the buyer pays `total`.
    fn seller(&self, total: i64) -> i64 {
        let guess = (total as f64 / (1.0 + self.publisher + self.steam)).floor() as i64;
        let mut base = self.valid(guess.min(total - 2 * self.floor));
        for _ in 0..3 {
            let paid = self.with_fees(base);
            if paid == total {
                return base;
            }
            if paid < total {
                base += self.step;
            } else {
                base -= self.step;
                break;
            }
        }
        base.max(self.floor)
    }
}

pub async fn compute(_app: &AppHandle, _web: &Web, wallet: &Value, totals: &[u64]) -> Result<Vec<Value>, String> {
    let w = Wallet::of(wallet);
    Ok(totals
        .iter()
        .map(|&total| {
            let seller = w.seller(total as i64);
            json!({ "totalSum": total, "seller": seller, "buyer": w.with_fees(seller) })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_of_steams_script() {
        let totals = [0, 1, 3, 5, 20, 57, 115, 200, 999, 1234, 5000, 100_000];
        let usual = [
            (1, 3),
            (1, 3),
            (1, 3),
            (3, 5),
            (18, 20),
            (50, 57),
            (100, 115),
            (175, 200),
            (869, 998),
            (1074, 1234),
            (4349, 5000),
            (86958, 100_000),
        ];
        let cases = [
            (json!({}), usual),
            (
                json!({ "wallet_fee_percent": "0.05", "wallet_publisher_fee_percent_default": "0.10",
                        "wallet_market_minimum": "1", "wallet_currency_increment": "1" }),
                usual,
            ),
            (
                json!({ "wallet_market_minimum": "18", "wallet_currency_increment": "1" }),
                [
                    (18, 54),
                    (18, 54),
                    (18, 54),
                    (18, 54),
                    (18, 54),
                    (21, 57),
                    (79, 115),
                    (164, 200),
                    (869, 998),
                    (1074, 1234),
                    (4349, 5000),
                    (86958, 100_000),
                ],
            ),
            (
                json!({ "wallet_market_minimum": "100", "wallet_currency_increment": "100" }),
                [
                    (100, 300),
                    (100, 300),
                    (100, 300),
                    (100, 300),
                    (100, 300),
                    (100, 300),
                    (100, 300),
                    (100, 300),
                    (700, 900),
                    (1000, 1200),
                    (4400, 5000),
                    (86900, 99900),
                ],
            ),
            (
                json!({ "wallet_market_minimum": 7, "wallet_currency_increment": 5 }),
                [
                    (7, 21),
                    (7, 21),
                    (7, 21),
                    (7, 21),
                    (7, 21),
                    (40, 54),
                    (95, 112),
                    (175, 200),
                    (865, 995),
                    (1070, 1230),
                    (4350, 5000),
                    (86955, 99995),
                ],
            ),
        ];
        for (wallet, expected) in cases {
            let w = Wallet::of(&wallet);
            let got = totals.map(|t| {
                let seller = w.seller(t);
                (seller, w.with_fees(seller))
            });
            assert_eq!(got, expected, "{wallet}");
        }
    }
}
