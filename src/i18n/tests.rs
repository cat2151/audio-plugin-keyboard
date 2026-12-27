use super::*;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

#[test]
fn catalogs_have_identical_keys_and_placeholders() {
    let en = catalog::EMBEDDED[0].1;
    let ja = catalog::EMBEDDED[1].1;
    let en: BTreeMap<String, String> = toml::from_str(en).unwrap();
    let ja: BTreeMap<String, String> = toml::from_str(ja).unwrap();
    assert!(!en.is_empty());
    catalog::validate(&ja, &en, "ja.toml").unwrap();
    catalog::validate(&en, &ja, "en.toml").unwrap();
    for language in ["ja", "en"] {
        Catalog::embedded(language).unwrap();
    }
    // The check itself fails on a missing key and on a changed placeholder.
    let mut missing = ja.clone();
    missing.pop_first();
    assert!(catalog::validate(&missing, &en, "ja.toml").is_err());
    let one = |text: &str| BTreeMap::from([("k".to_owned(), text.to_owned())]);
    assert!(catalog::validate(&one("{$a}"), &one("{$b}"), "ja.toml").is_err());
    assert!(catalog::validate(&one("{$a"), &one("{$a}"), "ja.toml").is_err());
}

#[test]
fn lang_argument_overrides_and_rejects_bad_values() {
    let given = args(&["app", "--lang", "ja", "--other"]);
    assert_eq!(language_argument(&given, "en"), Ok("ja"));
    assert_eq!(
        language_argument(&args(&["app", "--lang", "en"]), "ja"),
        Ok("en")
    );
    assert_eq!(language_argument(&args(&["app"]), "ja"), Ok("ja"));
    for bad in [
        &["app", "--lang"][..],
        &["app", "--lang", "fr"],
        &["app", "--lang", "ja", "--lang", "en"],
    ] {
        assert!(language_argument(&args(bad), "en").is_err(), "{bad:?}");
    }
}

#[test]
fn render_inserts_once() {
    // `render` is `insert` on `t(key)`.
    let text = "a {$x} b {$y}";
    let inserted = insert(text, &[("x", "{$y}".into()), ("y", "2".into())]);
    assert_eq!(inserted, "a {$y} b 2");
    assert_eq!(
        insert(text, &[("y", "2".into()), ("x", "1".into())]),
        "a 1 b 2"
    );
}

#[test]
fn japanese_ui_language_is_0x11() {
    assert!(is_japanese(0x0411));
    assert!(!is_japanese(0x0409));
}

#[test]
fn with_language_switches_this_thread_only() {
    assert_eq!(language(), "ja");
    assert_eq!(t("pane_settings"), text_in("ja", "pane_settings"));
    with_language("en", || {
        assert_eq!(t("pane_settings"), text_in("en", "pane_settings"));
        let other = std::thread::spawn(|| t("pane_settings")).join().unwrap();
        assert_eq!(other, text_in("ja", "pane_settings"));
    });
    assert_eq!(language(), "ja");
    assert_eq!(english("pane_settings"), text_in("en", "pane_settings"));
}
