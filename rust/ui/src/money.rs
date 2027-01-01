//! Amounts in the account's market currency, as src/main/js/format.js writes them. Nothing is converted.

use chrono::{Local, TimeZone};

// code, symbol, decimal mark, group mark, smallest market price
const CURRENCIES: [(&str, &str, char, char, f64); 16] = [
    ("USD", "$", '.', ',', 0.03),
    ("EUR", "€", ',', '.', 0.03),
    ("GBP", "£", '.', ',', 0.02),
    ("TRY", "₺", ',', '.', 0.23),
    ("RUB", "₽", ',', ' ', 1.0),
    ("BRL", "R$", ',', '.', 0.10),
    ("JPY", "¥", '.', ',', 3.0),
    ("CNY", "¥", '.', ',', 0.23),
    ("CAD", "CA$", '.', ',', 0.04),
    ("AUD", "A$", '.', ',', 0.05),
    ("INR", "₹", '.', ',', 2.0),
    ("UAH", "₴", ',', ' ', 1.0),
    ("PLN", "zł", ',', ' ', 0.11),
    ("KZT", "₸", ',', ' ', 12.0),
    ("ARS", "AR$", ',', '.', 2.0),
    ("MXN", "MX$", '.', ',', 0.50),
];

/// Empty until the wallet said which currency it is: a wrong symbol would pass the amount off as another one.
pub fn symbol(code: Option<&str>) -> String {
    let Some(code) = code else { return String::new() };
    CURRENCIES.iter().find(|c| c.0 == code).map_or_else(|| format!("{code} "), |c| c.1.to_owned())
}

/// What a hundredth of it is called.
pub fn subunit(code: Option<&str>) -> &'static str {
    match code.unwrap_or_default() {
        "USD" | "EUR" | "CAD" | "AUD" => "sent",
        "GBP" => "peni",
        "TRY" => "kuruş",
        "RUB" => "kopek",
        "BRL" | "ARS" | "MXN" => "sentavo",
        "JPY" => "yen",
        "CNY" => "fen",
        "INR" => "paisa",
        "UAH" => "kopiyka",
        "PLN" => "grosz",
        "KZT" => "tıyın",
        _ => "birim",
    }
}

pub fn smallest(code: Option<&str>) -> f64 {
    code.and_then(|code| CURRENCIES.iter().find(|c| c.0 == code)).map_or(0.03, |c| c.4)
}

pub fn cents(value: f64) -> u64 {
    (value * 100.0).round().max(0.0) as u64
}

pub fn format(value: f64, code: Option<&str>) -> String {
    let (decimal, group) = code.and_then(|code| CURRENCIES.iter().find(|c| c.0 == code)).map_or(('.', ','), |c| (c.2, c.3));
    // a value that would read 0.00 keeps its real digits
    let digits = if value > 0.0 && value < 0.005 { 3 } else { 2 };
    let plain = format!("{:.*}", digits, value.abs());
    let (whole, part) = plain.split_once('.').unwrap_or((&plain, ""));
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push(group);
        }
        grouped.push(c);
    }
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{}{grouped}{decimal}{part}", symbol(code))
}

pub fn clock(at: u64, twelve: bool) -> String {
    let format = if twelve { "%-I:%M:%S %p" } else { "%H:%M:%S" };
    Local.timestamp_millis_opt(at as i64).single().map(|d| d.format(format).to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_in_the_accounts_currency() {
        assert_eq!(format(1234.5, Some("TRY")), "₺1.234,50");
        assert_eq!(format(0.004, Some("USD")), "$0.004");
        assert_eq!(format(0.0, None), "0.00");
        assert_eq!(cents(0.29), 29);
    }
}
