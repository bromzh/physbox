//! Shared application locale. English source messages are stable keys; catalogs contain translations.
use std::borrow::Cow;
use std::{
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

/// Persisted language choice shared by all tabs and background geometry preparation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    English,
    Russian,
}

impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Russian => "ru",
        }
    }
    pub fn parse(value: &str) -> Self {
        if value == "ru" {
            Self::Russian
        } else {
            Self::English
        }
    }
}

static LOCALE: AtomicU8 = AtomicU8::new(0);
pub const MESSAGES: &[(&str, &str)] = physbox_i18n_macros::catalog!();

pub fn locale() -> Locale {
    if is_russian() {
        Locale::Russian
    } else {
        Locale::English
    }
}

pub fn set_locale(locale: Locale) {
    LOCALE.store(u8::from(locale == Locale::Russian), Ordering::Relaxed);
}

pub fn is_russian() -> bool {
    LOCALE.load(Ordering::Relaxed) != 0
}

/// Constant-time lookup; unknown and language-independent notation is left intact.
pub fn translate(english: &'static str) -> &'static str {
    translate_in(locale(), english)
}

pub fn translate_in(locale: Locale, english: &'static str) -> &'static str {
    if locale == Locale::English {
        return english;
    }
    static CATALOG: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    CATALOG
        .get_or_init(|| MESSAGES.iter().copied().collect())
        .get(english)
        .copied()
        .unwrap_or(english)
}

/// Tokenized format template used only to retranslate stored event-log messages.
enum Part {
    Text(String),
    Argument(String),
}

fn parts(template: &str) -> Vec<Part> {
    let mut result = Vec::new();
    let mut literal = String::new();
    let mut chars = template.chars().peekable();
    let mut positional = 0;
    while let Some(c) = chars.next() {
        if (c == '{' || c == '}') && chars.peek() == Some(&c) {
            literal.push(c);
            chars.next();
        } else if c == '{' {
            result.push(Part::Text(std::mem::take(&mut literal)));
            let mut field = String::new();
            for c in chars.by_ref() {
                if c == '}' {
                    break;
                }
                field.push(c);
            }
            let key = field.split(':').next().unwrap_or("");
            result.push(Part::Argument(if key.is_empty() {
                let key = positional.to_string();
                positional += 1;
                key
            } else {
                key.into()
            }));
        } else {
            literal.push(c);
        }
    }
    result.push(Part::Text(literal));
    result
}

struct StoredTemplate {
    pattern: regex::Regex,
    arguments: Vec<String>,
    output: Vec<Part>,
    target: Locale,
    specificity: usize,
}

/// Keep the model's log in English and render it in either language after a live switch.
/// Formatting at creation is still checked by Rust; this handles already formatted event text only.
pub fn message_in(locale: Locale, text: &str) -> Cow<'_, str> {
    for &(en, ru) in MESSAGES {
        if text == en || text == ru {
            return Cow::Borrowed(if locale == Locale::English { en } else { ru });
        }
    }
    static TEMPLATES: OnceLock<Vec<StoredTemplate>> = OnceLock::new();
    let templates = TEMPLATES.get_or_init(|| {
        let mut templates = Vec::new();
        for &(en, ru) in MESSAGES {
            for (source, output, target) in [(en, ru, Locale::Russian), (ru, en, Locale::English)] {
                let mut pattern = "(?s)^".to_owned();
                let mut arguments = Vec::new();
                let mut specificity = 0;
                for part in parts(source) {
                    match part {
                        Part::Text(text) => {
                            specificity += text.len();
                            pattern.push_str(&regex::escape(&text));
                        }
                        Part::Argument(key) => {
                            pattern.push_str("(.*?)");
                            arguments.push(key);
                        }
                    }
                }
                if arguments.is_empty() {
                    continue;
                }
                pattern.push('$');
                templates.push(StoredTemplate {
                    pattern: regex::Regex::new(&pattern).unwrap(),
                    arguments,
                    output: parts(output),
                    target,
                    specificity,
                });
            }
        }
        templates.sort_by_key(|template| std::cmp::Reverse(template.specificity));
        templates
    });
    for template in templates.iter().filter(|t| t.target == locale) {
        let Some(captures) = template.pattern.captures(text) else {
            continue;
        };
        let mut output = String::new();
        for part in &template.output {
            match part {
                Part::Text(text) => output.push_str(text),
                Part::Argument(key) => {
                    if let Some(i) = template.arguments.iter().position(|k| k == key) {
                        let captured = &captures[i + 1];
                        let translated = MESSAGES
                            .iter()
                            .find(|(en, ru)| captured == *en || captured == *ru)
                            .map(|(en, ru)| if locale == Locale::English { *en } else { *ru });
                        output.push_str(translated.unwrap_or(captured));
                    }
                }
            }
        }
        return Cow::Owned(output);
    }
    Cow::Borrowed(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locales_cover_the_same_messages_and_unknown_keys_are_safe() {
        assert!(MESSAGES.len() > 400);
        for &(en, ru) in MESSAGES {
            assert!(!en.is_empty() && !ru.is_empty());
            assert_eq!(translate_in(Locale::English, en), en);
            assert_eq!(translate_in(Locale::Russian, en), ru);
        }
        assert_eq!(translate_in(Locale::Russian, "SU(3)"), "SU(3)");
        assert_eq!(Locale::parse("unknown"), Locale::English);
    }

    #[test]
    fn stored_events_retranslate_without_losing_numbers_or_notation() {
        let en = "Incoming photon: 10.20000 eV, q=+1.";
        let ru = message_in(Locale::Russian, en);
        assert_ne!(ru, en);
        assert!(ru.contains("10.20000") && ru.contains("+1"));
        assert_eq!(message_in(Locale::English, &ru), en);
        assert_eq!(message_in(Locale::Russian, "2p m=+1"), "2p m=+1");
        let en = "Absorption: 1s m=0 -> 2p m=+1.";
        let ru = message_in(Locale::Russian, en);
        assert_ne!(ru, en);
        assert_eq!(message_in(Locale::English, &ru), en);
        let fields = parts("{{x}} {v:.2} {}");
        assert!(matches!(&fields[0], Part::Text(text) if text == "{x} "));
    }
}
