//! The words on the screen in Japanese or English, chosen once at startup.
//!
//! Both catalogs are embedded and checked against each other before the first frame.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

mod catalog;

struct Catalog {
    language: &'static str,
    ja: BTreeMap<String, String>,
    en: BTreeMap<String, String>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

fn placeholders(text: &str) -> Result<BTreeSet<String>, String> {
    let mut result = BTreeSet::new();
    let mut rest = text;
    while let Some((_, tail)) = rest.split_once("{$") {
        let (name, tail) = tail.split_once('}').ok_or("Unclosed placeholder")?;
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("Invalid placeholder: {name}"));
        }
        result.insert(name.to_owned());
        rest = tail;
    }
    Ok(result)
}

/// Whether a Windows language id is Japanese, whatever its region.
pub fn is_japanese(language: u16) -> bool {
    language & 0x3ff == 0x11
}

fn os_language() -> &'static str {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: takes no arguments and only reads the user's setting.
    if is_japanese(unsafe { GetUserDefaultUILanguage() }) {
        "ja"
    } else {
        "en"
    }
}

/// The language of `--lang ja|en` in `args`, or `default` without it.
pub fn language_argument(args: &[String], default: &'static str) -> Result<&'static str, String> {
    let mut language = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg != "--lang" {
            continue;
        }
        let value = match rest.next().map(String::as_str) {
            Some("ja") => "ja",
            Some("en") => "en",
            _ => return Err("--lang requires ja or en".into()),
        };
        if language.replace(value).is_some() {
            return Err("Specify --lang only once (ja or en)".into());
        }
    }
    Ok(language.unwrap_or(default))
}

/// Chooses the language from `args` or the OS, before anything is drawn.
pub fn initialize(args: &[String]) -> Result<(), String> {
    let catalog = Catalog::embedded(language_argument(args, os_language())?)?;
    CATALOG
        .set(catalog)
        .map_err(|_| "Language already initialized".into())
}

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| {
        #[cfg(test)]
        {
            Catalog::embedded("ja").unwrap()
        }
        #[cfg(not(test))]
        {
            panic!("Translation used before startup")
        }
    })
}

/// The language chosen at startup, `"ja"` or `"en"`.
pub fn language() -> &'static str {
    #[cfg(test)]
    if let Some(language) = OVERRIDE.get() {
        return language;
    }
    catalog().language
}

impl Catalog {
    fn text(&self, language: &str, key: &str) -> &str {
        let messages = if language == "ja" { &self.ja } else { &self.en };
        messages
            .get(key)
            .unwrap_or_else(|| panic!("Missing translation key: {key}"))
    }
}

pub fn t(key: &str) -> &'static str {
    catalog().text(language(), key)
}

/// The English text of `key`, whatever the language.
pub fn english(key: &str) -> &'static str {
    catalog().text("en", key)
}

/// `t(key)` with each `{$name}` replaced by its value, in one pass: a value that looks like a
/// placeholder stays as it is.
pub fn render(key: &str, values: &[(&str, String)]) -> String {
    insert(t(key), values)
}

/// `render(key)` with its `{$error}`: an error from the OS, a plugin or shared code, as it came.
pub fn with_error(key: &str, error: impl std::fmt::Display) -> String {
    render(key, &[("error", error.to_string())])
}

fn insert(text: &str, values: &[(&str, String)]) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some((head, tail)) = rest.split_once("{$") {
        output.push_str(head);
        let (name, tail) = tail.split_once('}').expect("Validated placeholder");
        let value = values.iter().find(|(key, _)| *key == name);
        output.push_str(&value.expect("Missing argument").1);
        rest = tail;
    }
    output.push_str(rest);
    output
}

#[cfg(test)]
thread_local! {
    static OVERRIDE: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with `language` on this thread only, as tests run in parallel.
#[cfg(test)]
pub fn with_language<R>(language: &'static str, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<&'static str>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OVERRIDE.set(self.0);
        }
    }
    let _restore = Restore(OVERRIDE.replace(Some(language)));
    f()
}

/// The text of `key` in `language`, whatever this thread draws in.
#[cfg(test)]
pub fn text_in(language: &str, key: &str) -> &'static str {
    catalog().text(language, key)
}

/// Every key of the catalogs.
#[cfg(test)]
pub fn keys() -> impl Iterator<Item = &'static str> {
    catalog().en.keys().map(String::as_str)
}

#[cfg(test)]
mod tests;
