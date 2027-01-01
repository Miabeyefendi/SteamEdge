//! The dictionaries of src/main/js/lang. Turkish is the source language: the key is the Turkish text.

use std::collections::HashMap;

use crate::overview::fill;

#[derive(Default)]
pub struct Dictionary(HashMap<String, String>);

impl Dictionary {
    pub fn load(code: &str) -> Self {
        crate::kit::set_language(code);
        let json = match code {
            "en" => include_str!("../../../src/main/js/lang/en.json"),
            "de" => include_str!("../../../src/main/js/lang/de.json"),
            "es" => include_str!("../../../src/main/js/lang/es.json"),
            "ru" => include_str!("../../../src/main/js/lang/ru.json"),
            "zh" => include_str!("../../../src/main/js/lang/zh.json"),
            _ => return Self::default(),
        };
        Self(serde_json::from_str(json).expect("the dictionaries are checked by npm run lang"))
    }

    /// A text with numbers is kept under a '#' pattern, as t() of js/i18n.js does. A text without an entry stays as it is.
    pub fn t(&self, source: &str) -> String {
        if let Some(found) = self.0.get(source) {
            return found.clone();
        }
        let (pattern, numbers) = split_numbers(source);
        match self.0.get(&pattern) {
            Some(found) if !numbers.is_empty() => fill(found.clone(), &numbers),
            _ => source.to_owned(),
        }
    }
}

fn split_numbers(text: &str) -> (String, Vec<String>) {
    let (mut pattern, mut numbers) = (String::new(), Vec::<String>::new());
    let mut inside = false;
    for c in text.chars() {
        if c.is_ascii_digit() || (inside && matches!(c, '.' | ',')) {
            if !inside {
                pattern.push('#');
                numbers.push(String::new());
                inside = true;
            }
            if let Some(number) = numbers.last_mut() {
                number.push(c);
            }
        } else {
            inside = false;
            pattern.push(c);
        }
    }
    (pattern, numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_looked_up_as_a_pattern() {
        assert_eq!(Dictionary::load("en").t("30 gün"), "30 days");
        assert_eq!(Dictionary::load("en").t("1 yıl"), "1 year");
        assert_eq!(Dictionary::load("tr").t("30 gün"), "30 gün");
    }

    #[test]
    fn every_dictionary_loads_and_translates_the_menu() {
        for code in ["en", "de", "es", "ru", "zh"] {
            assert_ne!(Dictionary::load(code).t("Ayarlar"), "Ayarlar", "{code}");
        }
        assert_eq!(Dictionary::load("tr").t("Ayarlar"), "Ayarlar");
    }
}
