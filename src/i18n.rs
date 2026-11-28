//! The UI's words, in F11's language. English is the code itself: each sentence
//! is written where used, inside `t!`, and is the key its translation is looked
//! up by - so the code reads normally and translators see the real sentence.
//! Untranslated sentences show in English.
//!
//! Every translation is compiled in from `lang/` in the repository. Nothing is
//! read from disk: a copy beside the config would outlive its fm84 and hide
//! sentences added since.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

/// A UI language.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Language {
    English,
    /// In the Latin alphabet.
    Serbian,
    Turkish,
    /// Bokmål.
    Norwegian,
    German,
    Italian,
    Greek,
    French,
    Slovenian,
    Croatian,
    Macedonian,
    Hungarian,
    Slovak,
    Czech,
    Polish,
    Swedish,
    Spanish,
    /// As written in Brazil.
    Portuguese,
    Dutch,
    Danish,
    Irish,
    Romanian,
    Bulgarian,
    /// Serbian in the Cyrillic alphabet.
    SerbianCyrillic,
}

impl Language {
    /// In F11's order: English, then the rest alphabetically by their own
    /// names, a Greek or Cyrillic name by its Latin spelling.
    pub const ALL: [Language; 24] = [
        Language::English,
        Language::Bulgarian,
        Language::Czech,
        Language::Danish,
        Language::German,
        Language::Greek,
        Language::Spanish,
        Language::French,
        Language::Irish,
        Language::Croatian,
        Language::Italian,
        Language::Hungarian,
        Language::Macedonian,
        Language::Dutch,
        Language::Norwegian,
        Language::Polish,
        Language::Portuguese,
        Language::Romanian,
        Language::Slovak,
        Language::Slovenian,
        Language::SerbianCyrillic,
        Language::Serbian,
        Language::Swedish,
        Language::Turkish,
    ];

    /// Its name in the config file.
    pub fn key(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Serbian => "sr",
            Language::Turkish => "tr",
            Language::Norwegian => "nb",
            Language::German => "de",
            Language::Italian => "it",
            Language::Greek => "el",
            Language::French => "fr",
            Language::Slovenian => "sl",
            Language::Croatian => "hr",
            Language::Macedonian => "mk",
            Language::Hungarian => "hu",
            Language::Slovak => "sk",
            Language::Czech => "cs",
            Language::Polish => "pl",
            Language::Swedish => "sv",
            Language::Spanish => "es",
            Language::Portuguese => "pt",
            Language::Dutch => "nl",
            Language::Danish => "da",
            Language::Irish => "ga",
            Language::Romanian => "ro",
            Language::Bulgarian => "bg",
            Language::SerbianCyrillic => "sr-cyrl",
        }
    }

    /// Its own name, never translated: someone looking for their language finds
    /// it written in it.
    pub fn label(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Serbian => "Srpski (latinica)",
            Language::Turkish => "Türkçe",
            Language::Norwegian => "Norsk bokmål",
            Language::German => "Deutsch",
            Language::Italian => "Italiano",
            Language::Greek => "Ελληνικά",
            Language::French => "Français",
            Language::Slovenian => "Slovenščina",
            Language::Croatian => "Hrvatski",
            Language::Macedonian => "Македонски",
            Language::Hungarian => "Magyar",
            Language::Slovak => "Slovenčina",
            Language::Czech => "Čeština",
            Language::Polish => "Polski",
            Language::Swedish => "Svenska",
            Language::Spanish => "Español",
            Language::Portuguese => "Português (Brasil)",
            Language::Dutch => "Nederlands",
            Language::Danish => "Dansk",
            Language::Irish => "Gaeilge",
            Language::Romanian => "Română",
            Language::Bulgarian => "Български",
            Language::SerbianCyrillic => "Српски (ћирилица)",
        }
    }

    pub fn from_key(key: &str) -> Option<Language> {
        Language::ALL.into_iter().find(|language| language.key() == key)
    }

    /// The catalog from `lang/`. None for English, which is the code.
    pub(crate) fn source(self) -> Option<&'static str> {
        match self {
            Language::English => None,
            Language::Serbian => Some(include_str!("../lang/sr.lang")),
            Language::Turkish => Some(include_str!("../lang/tr.lang")),
            Language::Norwegian => Some(include_str!("../lang/nb.lang")),
            Language::German => Some(include_str!("../lang/de.lang")),
            Language::Italian => Some(include_str!("../lang/it.lang")),
            Language::Greek => Some(include_str!("../lang/el.lang")),
            Language::French => Some(include_str!("../lang/fr.lang")),
            Language::Slovenian => Some(include_str!("../lang/sl.lang")),
            Language::Croatian => Some(include_str!("../lang/hr.lang")),
            Language::Macedonian => Some(include_str!("../lang/mk.lang")),
            Language::Hungarian => Some(include_str!("../lang/hu.lang")),
            Language::Slovak => Some(include_str!("../lang/sk.lang")),
            Language::Czech => Some(include_str!("../lang/cs.lang")),
            Language::Polish => Some(include_str!("../lang/pl.lang")),
            Language::Swedish => Some(include_str!("../lang/sv.lang")),
            Language::Spanish => Some(include_str!("../lang/es.lang")),
            Language::Portuguese => Some(include_str!("../lang/pt.lang")),
            Language::Dutch => Some(include_str!("../lang/nl.lang")),
            Language::Danish => Some(include_str!("../lang/da.lang")),
            Language::Irish => Some(include_str!("../lang/ga.lang")),
            Language::Romanian => Some(include_str!("../lang/ro.lang")),
            Language::Bulgarian => Some(include_str!("../lang/bg.lang")),
            Language::SerbianCyrillic => Some(include_str!("../lang/sr-cyrl.lang")),
        }
    }

    /// Which plural form a count takes, by the language's own rule.
    pub fn plural(self, count: u64) -> Form {
        match self {
            // A noun after a number does not change in Turkish - "5 dosya" -
            // but a sentence can still treat one differently.
            Language::English | Language::Turkish | Language::Norwegian | Language::German | Language::Italian | Language::Greek | Language::Hungarian | Language::Swedish | Language::Spanish | Language::Dutch | Language::Danish | Language::Bulgarian => {
                if count == 1 {
                    Form::One
                } else {
                    Form::Other
                }
            }
            // Zero counts as one too: "0 fichier", like "1 fichier".
            Language::French | Language::Portuguese => {
                if count <= 1 {
                    Form::One
                } else {
                    Form::Other
                }
            }
            // By the last two digits: 1, 101 one; 2, 102 two; 3, 4, 103 few;
            // the rest, and 11 to 14, other.
            Language::Slovenian => match count % 100 {
                1 => Form::One,
                2 => Form::Two,
                3 | 4 => Form::Few,
                _ => Form::Other,
            },
            // Ending in 1 but not 11 is one - 1, 21, 101 - the rest other.
            Language::Macedonian => {
                if count % 10 == 1 && count % 100 != 11 {
                    Form::One
                } else {
                    Form::Other
                }
            }
            // 1 one; 2, 3 and 4 few; everything else, 21 too, other.
            Language::Slovak | Language::Czech => match count {
                1 => Form::One,
                2..=4 => Form::Few,
                _ => Form::Other,
            },
            // 1 alone one; 2-4, 22-24 few, but not 12-14; the rest, 21 too,
            // other.
            Language::Polish => match (count, count % 10, count % 100) {
                (1, _, _) => Form::One,
                (_, 2..=4, tens) if !(12..=14).contains(&tens) => Form::Few,
                _ => Form::Other,
            },
            // 1, 21, 101 one; 2-4, 22-24 few; the rest, and 11-14, other.
            Language::Serbian | Language::SerbianCyrillic | Language::Croatian => match (count % 10, count % 100) {
                (1, tens) if tens != 11 => Form::One,
                (2..=4, tens) if !(12..=14).contains(&tens) => Form::Few,
                _ => Form::Other,
            },
            // 1 one; 0, and 1 to 19 by the last two digits, few - "5 fișiere",
            // "101 fișiere"; the rest other, which takes "de" - "20 de
            // fișiere", "100 de fișiere".
            Language::Romanian => match (count, count % 100) {
                (1, _) => Form::One,
                (0, _) | (_, 1..=19) => Form::Few,
                _ => Form::Other,
            },
            // By the whole number, as the following noun changes: 1 one, 2 two,
            // 3-6 few ("3 chomhad"), 7-10 many ("7 gcomhad"), the rest other
            // ("20 comhad").
            Language::Irish => match count {
                1 => Form::One,
                2 => Form::Two,
                3..=6 => Form::Few,
                7..=10 => Form::Many,
                _ => Form::Other,
            },
        }
    }

    /// The language a locale names - `sr_RS.UTF-8`, `sr@latin`, `en-GB` - or
    /// None for an unsupported one. `C` and `POSIX` are English. Serbian is
    /// Latin unless the locale asks for Cyrillic, as `sr@cyrillic` or `sr-Cyrl`
    /// do.
    pub fn from_locale(locale: &str) -> Option<Language> {
        let lower = locale.to_ascii_lowercase();
        let mut parts = lower.split(['_', '-', '.', '@']);
        let code = parts.next().unwrap_or("");
        match code {
            "c" | "posix" | "en" => Some(Language::English),
            "sr" if parts.any(|part| part == "cyrillic" || part == "cyrl") => Some(Language::SerbianCyrillic),
            "sr" => Some(Language::Serbian),
            "tr" => Some(Language::Turkish),
            // Bokmål, and its older code; Nynorsk is a separate language.
            "nb" | "no" => Some(Language::Norwegian),
            "de" => Some(Language::German),
            "it" => Some(Language::Italian),
            "el" => Some(Language::Greek),
            "fr" => Some(Language::French),
            "sl" => Some(Language::Slovenian),
            "hr" => Some(Language::Croatian),
            "mk" => Some(Language::Macedonian),
            "hu" => Some(Language::Hungarian),
            "sk" => Some(Language::Slovak),
            "cs" => Some(Language::Czech),
            "pl" => Some(Language::Polish),
            "sv" => Some(Language::Swedish),
            "es" => Some(Language::Spanish),
            "pt" => Some(Language::Portuguese),
            "nl" => Some(Language::Dutch),
            "da" => Some(Language::Danish),
            "ga" => Some(Language::Irish),
            "ro" => Some(Language::Romanian),
            "bg" => Some(Language::Bulgarian),
            _ => None,
        }
    }
}

/// The forms a counted sentence can take.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Form {
    One,
    /// For languages with a dual, like Slovenian: two of a thing.
    Two,
    Few,
    /// For languages distinguishing more than few, as Irish separates 7 to 10
    /// from 3 to 6.
    Many,
    Other,
}

impl Form {
    fn from_key(key: &str) -> Option<Form> {
        match key {
            "one" => Some(Form::One),
            "two" => Some(Form::Two),
            "few" => Some(Form::Few),
            "many" => Some(Form::Many),
            "other" => Some(Form::Other),
            _ => None,
        }
    }
}

/// The environment's language: the first supported entry of `LANGUAGE`'s list,
/// then `LC_ALL`, `LC_MESSAGES` and `LANG`, the first set one deciding. English
/// when none is set or the named one is unsupported.
pub fn detect() -> Language {
    let var = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(var);
    // GNU's fallback list, which counts only when the locale is not C - as in
    // gettext, where an unset locale is C too.
    let plain_c = locale.as_deref().is_none_or(|locale| locale == "C" || locale == "POSIX" || locale.starts_with("C."));
    if !plain_c
        && let Some(list) = var("LANGUAGE")
        && let Some(language) = list.split(':').find_map(Language::from_locale)
    {
        return language;
    }
    locale.as_deref().and_then(Language::from_locale).unwrap_or(Language::English)
}

/// One language's translations: each English sentence and, for counted ones,
/// each form.
#[derive(Default, Debug)]
pub(crate) struct Catalog {
    pub plain: HashMap<String, String>,
    pub forms: HashMap<(String, Form), String>,
}

/// An unparsable catalog line, and why.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ParseError {
    pub line: usize,
    pub message: String,
}

/// A catalog's text, as in `lang/`:
///
/// ```text
/// # A comment.
/// msgid  Cannot open file: {e}
/// msgstr Ne mogu da otvorim datoteku: {e}
///
/// msgid  Renamed {done} of {total}
/// msgstr[one]   Preimenovan {done} od {total}
/// msgstr[few]   Preimenovana {done} od {total}
/// msgstr[other] Preimenovano {done} od {total}
///
/// msgctxt job
/// msgid   Copy
/// msgstr  Kopiranje
/// ```
///
/// Each text runs to the end of its line, trimmed; `\n` is a line break and
/// `\\` a backslash. A `msgctxt` before a `msgid` distinguishes the word from
/// the same word elsewhere, as `tc!` requests.
pub(crate) fn parse(text: &str) -> Result<Catalog, ParseError> {
    let mut catalog = Catalog::default();
    let mut id: Option<String> = None;
    let mut context: Option<String> = None;
    let mut translated = false;
    let error = |line: usize, message: &str| ParseError { line: line + 1, message: message.to_string() };
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (keyword, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = unescape(rest.trim());
        if keyword == "msgctxt" {
            if id.is_some() && !translated {
                return Err(error(number, "a msgctxt after a msgid with no msgstr"));
            }
            if rest.is_empty() {
                return Err(error(number, "an empty msgctxt"));
            }
            context = Some(rest);
            id = None;
            continue;
        }
        if keyword == "msgid" {
            if id.is_some() && !translated {
                return Err(error(number, "a msgid with no msgstr before it"));
            }
            if rest.is_empty() {
                return Err(error(number, "an empty msgid"));
            }
            id = Some(match context.take() {
                Some(context) => keyed(&context, &rest),
                None => rest,
            });
            translated = false;
            continue;
        }
        if context.is_some() {
            return Err(error(number, "a msgctxt with no msgid after it"));
        }
        let Some(current) = id.clone() else {
            return Err(error(number, "a msgstr with no msgid before it"));
        };
        if rest.is_empty() {
            return Err(error(number, "an empty msgstr"));
        }
        if keyword == "msgstr" {
            if catalog.plain.insert(current, rest).is_some() {
                return Err(error(number, "translated twice"));
            }
        } else if let Some(form) = keyword.strip_prefix("msgstr[").and_then(|form| form.strip_suffix(']')) {
            let Some(form) = Form::from_key(form) else {
                return Err(error(number, "a form that is not one, two, few, many or other"));
            };
            if catalog.forms.insert((current, form), rest).is_some() {
                return Err(error(number, "translated twice"));
            }
        } else {
            return Err(error(number, "neither msgid nor msgstr"));
        }
        translated = true;
    }
    if id.is_some() && !translated {
        return Err(ParseError {
            line: text.lines().count(),
            message: "a msgid with no msgstr after it".to_string(),
        });
    }
    Ok(catalog)
}

/// How a contextual word is keyed: both joined as gettext joins them.
pub(crate) fn keyed(context: &str, english: &str) -> String {
    format!("{context}\u{4}{english}")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Each language's catalog, parsed on first use. A shipped catalog that fails
/// to parse is a bug the tests catch; should one slip through, that language
/// falls back to English instead of breaking.
fn catalog(language: Language) -> Option<&'static Catalog> {
    static CATALOGS: [OnceLock<Option<Catalog>>; Language::ALL.len()] = [const { OnceLock::new() }; Language::ALL.len()];
    let index = Language::ALL.iter().position(|&known| known == language)?;
    CATALOGS[index].get_or_init(|| language.source().and_then(|source| parse(source).ok())).as_ref()
}

#[cfg(not(test))]
mod current {
    use super::Language;
    use std::sync::atomic::{AtomicU8, Ordering};

    static CURRENT: AtomicU8 = AtomicU8::new(0);

    pub fn get() -> Language {
        Language::ALL.get(CURRENT.load(Ordering::Relaxed) as usize).copied().unwrap_or(Language::English)
    }

    pub fn set(language: Language) {
        let index = Language::ALL.iter().position(|&known| known == language).unwrap_or(0);
        CURRENT.store(index as u8, Ordering::Relaxed);
    }
}

/// Under test, per thread: tests run in parallel, and one trying a language
/// must not change another's words.
#[cfg(test)]
mod current {
    use super::Language;
    use std::cell::Cell;

    thread_local! {
        static CURRENT: Cell<Language> = const { Cell::new(Language::English) };
    }

    pub fn get() -> Language {
        CURRENT.with(Cell::get)
    }

    pub fn set(language: Language) {
        CURRENT.with(|current| current.set(language));
    }
}

/// The current UI language.
pub fn language() -> Language {
    current::get()
}

/// Use `language` from now on.
pub fn set_language(language: Language) {
    current::set(language);
}

/// Apply F11's Language: a specific one, or None for the environment's.
pub fn apply(choice: Option<Language>) {
    set_language(choice.unwrap_or_else(detect));
}

/// `english` in the current language, or unchanged if untranslated.
pub fn tr(english: &'static str) -> &'static str {
    let language = language();
    if language == Language::English {
        return english;
    }
    catalog(language).and_then(|catalog| catalog.plain.get(english)).map_or(english, String::as_str)
}

/// `english` as meant in `context` - one word can be two in another language -
/// or unchanged.
pub fn tr_context(context: &'static str, english: &'static str) -> &'static str {
    let language = language();
    if language == Language::English {
        return english;
    }
    catalog(language).and_then(|catalog| catalog.plain.get(&keyed(context, english))).map_or(english, String::as_str)
}

/// The form of `one` (the singular English, which is its key) for `count`, or
/// English's own when the current language lacks it.
pub fn tr_count(one: &'static str, other: &'static str, count: u64) -> &'static str {
    let language = language();
    let english = if count == 1 { one } else { other };
    if language == Language::English {
        return english;
    }
    let Some(catalog) = catalog(language) else {
        return english;
    };
    let form = language.plural(count);
    catalog.forms.get(&(one.to_string(), form)).or_else(|| catalog.forms.get(&(one.to_string(), Form::Other))).map_or(english, String::as_str)
}

/// `template` with each `{name}` replaced by its value. A name without a value
/// stays as written, as does a brace without a name.
pub fn fill(template: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let value = after.find('}').and_then(|close| values.iter().find(|(name, _)| *name == &after[..close]).map(|(_, value)| (close, value)));
        match value {
            Some((close, value)) => {
                use std::fmt::Write;
                let _ = write!(out, "{value}");
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A sentence in the current language: `t!("Theme")` as a `&'static str`, and
/// `t!("Cannot open {name}: {e}", name, e = error)` filled in as a `String` - a
/// bare name standing for the variable of that name, as in `format!`.
macro_rules! t {
    (@value $name:ident = $value:expr) => {
        $value
    };
    (@value $name:ident) => {
        $name
    };
    ($text:literal) => {
        $crate::i18n::tr($text)
    };
    ($text:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {
        $crate::i18n::fill($crate::i18n::tr($text), &[$((stringify!($name), &t!(@value $name $(= $value)?) as &dyn std::fmt::Display)),+])
    };
}

/// A word other languages say differently in different places: `tc!("job",
/// "Copy")` names a job, where the F5 label is `t!("Copy")`.
macro_rules! tc {
    ($context:literal, $text:literal) => {
        $crate::i18n::tr_context($context, $text)
    };
}

/// A counted sentence in the form the language gives that count: `tn!(count,
/// "Renamed {count} file", "Renamed {count} files", count)`. The singular
/// English is the key the forms are found by.
macro_rules! tn {
    ($count:expr, $one:literal, $other:literal) => {
        $crate::i18n::tr_count($one, $other, ($count) as u64)
    };
    ($count:expr, $one:literal, $other:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {
        $crate::i18n::fill($crate::i18n::tr_count($one, $other, ($count) as u64), &[$((stringify!($name), &t!(@value $name $(= $value)?) as &dyn std::fmt::Display)),+])
    };
}

#[cfg(test)]
mod tests;
