//! One candidate of the palette, named from the catalog.
use super::search;
use crate::i18n;
use eframe::egui::{Key, Modifiers};

/// The catalog key of the keyboard pane's name, where a command runs unless it is moved.
pub const KEYBOARD: &str = "palette_keyboard";

/// One candidate: what it is called, and the keys that run it.
#[derive(Clone)]
pub struct Command {
    pub(super) id: &'static str,
    /// The catalog key of the pane it runs in.
    pub(super) screen: &'static str,
    /// What it acts on when chosen; a different value before it runs cancels it.
    pub(super) target: Option<String>,
    /// The catalog key of its name, which also tells it from the others when it runs.
    pub(super) key: &'static str,
    /// Its name in English and, in Japanese, beside it.
    name: String,
    pub(super) words: &'static str,
    shortcut: &'static str,
    pub(super) keys: Vec<(Key, Modifiers)>,
    pub(super) enabled: bool,
}

impl Command {
    /// `key` names it in the catalog: in English, and in Japanese beside the English.
    pub fn new(
        id: &'static str,
        key: &'static str,
        words: &'static str,
        shortcut: &'static str,
        keys: &[(Key, Modifiers)],
        enabled: bool,
    ) -> Self {
        let english = i18n::english(key);
        let name = match i18n::language() {
            "ja" => format!("{english} / {}", i18n::t(key)),
            _ => english.into(),
        };
        Self::named(id, key, name, words, shortcut, keys, enabled)
    }

    /// A command named outside the catalog, as the palette's own tests name theirs.
    #[cfg(test)]
    pub(super) fn literal(
        id: &'static str,
        english: &'static str,
        japanese: &'static str,
        words: &'static str,
        shortcut: &'static str,
        keys: &[(Key, Modifiers)],
        enabled: bool,
    ) -> Self {
        let name = format!("{english} / {japanese}");
        Self::named(id, english, name, words, shortcut, keys, enabled)
    }

    fn named(
        id: &'static str,
        key: &'static str,
        name: String,
        words: &'static str,
        shortcut: &'static str,
        keys: &[(Key, Modifiers)],
        enabled: bool,
    ) -> Self {
        Self {
            id,
            screen: KEYBOARD,
            target: None,
            key,
            name,
            words,
            shortcut,
            keys: keys.to_vec(),
            enabled,
        }
    }

    /// The same command in the pane named `screen` in the catalog.
    pub fn in_pane(self, screen: &'static str) -> Self {
        Self { screen, ..self }
    }

    /// The same command acting on `target`.
    pub fn on(self, target: String) -> Self {
        Self {
            target: Some(target),
            ..self
        }
    }

    /// The same command with `key` pressed before its own.
    pub fn after(mut self, key: (Key, Modifiers)) -> Self {
        self.keys.insert(0, key);
        self
    }

    pub fn id(&self) -> &'static str {
        self.id
    }

    /// It can run now; the palette lists only these.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn label(&self) -> String {
        format!("{}: {}", i18n::t(self.screen), self.name)
    }

    /// The row it shows, with the catalog keys of its pane's name and of its own.
    #[cfg(test)]
    pub(crate) fn parts(&self) -> (String, &'static str, &'static str) {
        (self.label(), self.screen, self.key)
    }

    pub(super) fn key_label(&self) -> String {
        self.shortcut.into()
    }

    pub(super) fn identity(&self) -> String {
        // In English, so the history ranks the same rows in either language.
        format!("{}/{}", i18n::english(self.screen), self.id)
    }

    pub(super) fn matches(&self, query: &search::SearchQuery) -> bool {
        let text = format!("{} {} {}", self.label(), self.words, self.shortcut);
        query.matches(&text)
    }
}
