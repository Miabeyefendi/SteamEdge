//! The texts the app itself writes (tray, notifications, errors), from the dictionaries of the interface. The key is the Turkish text; a text with
//! numbers is found under '#' in their place. The rules are those of src/core/translation.js.

use serde_json::{Map, Value};

pub struct Translation {
    language: &'static str,
    table: Map<String, Value>,
}

macro_rules! dictionaries {
    ($($code:literal),*) => {
        fn dictionary(code: &str) -> Option<(&'static str, &'static str)> {
            match code {
                $($code => Some(($code, include_str!(concat!("../../../../src/main/js/lang/", $code, ".json")))),)*
                _ => None,
            }
        }
    };
}
dictionaries!("en", "de", "es", "zh", "ru");

impl Translation {
    pub fn new(code: &str) -> Self {
        if code == "tr" {
            return Translation { language: "tr", table: Map::new() };
        }
        let (language, text) = dictionary(code).or_else(|| dictionary("en")).expect("English is there");
        Translation { language, table: serde_json::from_str(text).expect("npm run lang checks the dictionaries") }
    }

    pub fn t(&self, source: &str) -> String {
        let flat = source.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(found) = self.table.get(&flat).and_then(Value::as_str) {
            return self.plural(found, None).to_owned();
        }
        let (pattern, numbers) = split_numbers(&flat);
        match self.table.get(&pattern).and_then(Value::as_str) {
            Some(found) => fill(self.plural(found, numbers.first().map(String::as_str)), &numbers),
            None => source.to_owned(),
        }
    }

    /// "singular|plural", or "one|few|many" in Russian.
    fn plural<'a>(&self, text: &'a str, number: Option<&str>) -> &'a str {
        let forms: Vec<&str> = text.split('|').collect();
        if forms.len() < 2 {
            return text;
        }
        let digits: String = number.unwrap_or_default().chars().filter(char::is_ascii_digit).collect();
        let n: u64 = digits.parse().unwrap_or(0);
        let (one, few) = match self.language {
            "ru" => (n % 10 == 1 && n % 100 != 11, (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100))),
            "zh" => (false, false),
            _ => (n == 1, false),
        };
        match (one, few) {
            (true, _) => forms[0],
            (_, true) => forms[1],
            _ => forms[forms.len().min(3) - 1],
        }
    }
}

// A number starts with a digit and goes on over digits, dots and commas
fn split_numbers(text: &str) -> (String, Vec<String>) {
    let (mut pattern, mut numbers) = (String::new(), Vec::<String>::new());
    let mut inside = false;
    for c in text.chars() {
        if c.is_ascii_digit() || (inside && matches!(c, '.' | ',')) {
            if !inside {
                pattern.push('#');
                numbers.push(String::new());
            }
            inside = true;
            numbers.last_mut().unwrap().push(c);
        } else {
            inside = false;
            pattern.push(c);
        }
    }
    (pattern, numbers)
}

// '#' takes the values in order, '#1' to '#9' name one
fn fill(text: &str, values: &[String]) -> String {
    let mut out = String::new();
    let mut next = values.iter();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '#' {
            out.push(c);
            continue;
        }
        match chars.peek().and_then(|d| d.to_digit(10)).filter(|d| *d > 0) {
            Some(n) => {
                chars.next();
                match values.get(n as usize - 1) {
                    Some(v) => out.push_str(v),
                    None => out.push_str(&format!("#{n}")),
                }
            }
            None => out.push_str(next.next().map_or("#", String::as_str)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(language: &'static str, key: &str, value: &str) -> Translation {
        Translation { language, table: Map::from_iter([(key.to_owned(), value.into())]) }
    }

    #[test]
    fn real_dictionaries() {
        assert_eq!(Translation::new("tr").t("Ayarlar"), "Ayarlar");
        assert_eq!(Translation::new("en").t("Ayarlar"), "Settings");
        assert_eq!(Translation::new("xx").t("Ayarlar"), "Settings");
        assert_eq!(Translation::new("de").t("no such text 5"), "no such text 5");
        for code in ["en", "de", "es", "zh", "ru"] {
            assert_ne!(Translation::new(code).t("Pencereyi göster"), "Pencereyi göster", "{code}");
        }
    }

    #[test]
    fn numbers_and_plurals() {
        let ru = with("ru", "# oyun", "# one|# few|# many");
        assert_eq!([1, 3, 5, 11, 22].map(|n| ru.t(&format!("{n} oyun"))), ["1 one", "3 few", "5 many", "11 many", "22 few"]);
        assert_eq!(with("en", "# / # oyun", "#2 of #1").t("1.5 / 7 oyun"), "7 of 1.5");
    }
}
