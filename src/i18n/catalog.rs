use super::*;

pub(super) const EMBEDDED: [(&str, &str); 2] = [
    ("en", include_str!("../../locales/en.toml")),
    ("ja", include_str!("../../locales/ja.toml")),
];

fn parse(source: &str, name: &str) -> Result<BTreeMap<String, String>, String> {
    toml::from_str(source).map_err(|e| format!("{name}: {e}"))
}

/// Fails unless `messages` has the keys of `reference`, each with the same placeholders.
pub(super) fn validate(
    messages: &BTreeMap<String, String>,
    reference: &BTreeMap<String, String>,
    name: &str,
) -> Result<(), String> {
    if messages.keys().ne(reference.keys()) {
        return Err(format!("{name}: translation keys do not match en.toml"));
    }
    for (key, text) in messages {
        let actual = placeholders(text).map_err(|e| format!("{name}: {key}: {e}"))?;
        let expected = placeholders(&reference[key]).map_err(|e| format!("en.toml: {key}: {e}"))?;
        if actual != expected {
            return Err(format!("{name}: placeholder mismatch: {key}"));
        }
    }
    Ok(())
}

impl Catalog {
    /// Both embedded catalogs, checked against each other, drawing in `language`.
    pub(super) fn embedded(language: &'static str) -> Result<Self, String> {
        let en = parse(EMBEDDED[0].1, "en.toml")?;
        let ja = parse(EMBEDDED[1].1, "ja.toml")?;
        validate(&en, &en, "en.toml")?;
        validate(&ja, &en, "ja.toml")?;
        Ok(Self { language, ja, en })
    }
}
