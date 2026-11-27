//! Translations. All text lives in `ui/i18n/<lang>.json`, shared by the tray
//! menu (here) and the break window (break.js).
//!
//! The real app should use a format with plural rules, such as Fluent.

use std::collections::HashMap;

use crate::settings::Lang;

const EN: &str = include_str!("../ui/i18n/en.json");
const FA: &str = include_str!("../ui/i18n/fa.json");

pub struct Strings {
    lang: Lang,
    text: HashMap<String, String>,
    english: HashMap<String, String>,
}

impl Strings {
    pub fn load(lang: Lang) -> Self {
        let parse = |json: &str| -> HashMap<String, String> {
            serde_json::from_str(json).expect("language files are valid JSON")
        };
        let text = match lang {
            Lang::En => EN,
            Lang::Fa => FA,
        };
        Self {
            lang,
            text: parse(text),
            english: parse(EN),
        }
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// The text for `key`, falling back to English, then to the key itself.
    pub fn get(&self, key: &str) -> String {
        self.text
            .get(key)
            .or_else(|| self.english.get(key))
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// Like [`Strings::get`], with `{name}` placeholders filled in.
    pub fn fill(&self, key: &str, values: &[(&str, String)]) -> String {
        let mut text = self.get(key);
        for (name, value) in values {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    /// `text` with its digits written in this language's digits (Persian:
    /// ۰۱۲۳۴۵۶۷۸۹).
    pub fn digits(&self, text: &str) -> String {
        match self.lang {
            Lang::En => text.to_string(),
            Lang::Fa => text
                .chars()
                .map(|c| match c.to_digit(10) {
                    Some(d) => char::from_u32(0x06F0 + d).unwrap_or(c),
                    None => c,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_have_the_same_keys() {
        let en = Strings::load(Lang::En);
        let fa = Strings::load(Lang::Fa);
        let mut en_keys: Vec<_> = en.text.keys().collect();
        let mut fa_keys: Vec<_> = fa.text.keys().collect();
        en_keys.sort();
        fa_keys.sort();
        assert_eq!(en_keys, fa_keys);
    }

    #[test]
    fn persian_digits() {
        assert_eq!(Strings::load(Lang::Fa).digits("2059"), "۲۰۵۹");
        assert_eq!(Strings::load(Lang::En).digits("2059"), "2059");
    }

    #[test]
    fn placeholders() {
        let fa = Strings::load(Lang::Fa);
        let text = fa.fill("tray.next_break", &[("time", fa.digits("12:05"))]);
        assert!(text.contains("۱۲:۰۵"), "{text}");
    }
}
