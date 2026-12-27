//! The palette's rows in Japanese and in English, their words taken from the catalogs.
use super::super::{history::days, languages::drawn};
use super::*;
use crate::i18n::{self, text_in, with_language};
use crate::keyboard::dock::Host;
use std::collections::BTreeSet;

/// The rows the palette lists for `query` over a keyboard with a history, and the texts drawn.
fn searched(language: &'static str, query: &str) -> (Vec<String>, Vec<String>) {
    with_language(language, || {
        let dir = days(&format!("palette-languages-{language}"));
        let (ctx, mut s) = open();
        s.keep_history_in(dir);
        search(&ctx, &mut s, query);
        (listed(&ctx, &s), drawn(&ctx, &mut s))
    })
}

fn japanese(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}'))
}

#[test]
fn palette_speaks_both_languages() {
    let pin = "cmd_toggle_pin";
    let screen = text_in("ja", "palette_history");
    let (rows, shown) = searched("ja", "pin");
    let row = format!("{screen}: {} / {}", text_in("en", pin), text_in("ja", pin));
    assert_eq!(row, "History: Pin / unpin / ピン留め・解除");
    assert_eq!(rows[0], row);
    assert!(shown.contains(&row), "{shown:?}");

    let (rows, shown) = searched("en", "pin");
    let row = format!(
        "{}: {}",
        text_in("en", "palette_history"),
        text_in("en", pin)
    );
    assert_eq!(row, "History: Pin / unpin");
    assert_eq!(rows[0], row);
    assert!(shown.contains(&row), "{shown:?}");
    assert!(
        !shown.iter().any(|t| t.contains(text_in("ja", pin))),
        "{shown:?}"
    );

    let (rows, _) = searched("en", "");
    assert!(
        !rows.is_empty() && !rows.iter().any(|r| japanese(r)),
        "{rows:?}"
    );
    let (rows, _) = searched("en", "help");
    assert!(rows.contains(&"Keyboard: Help".to_owned()), "{rows:?}");
    let (rows, _) = searched("ja", "help");
    assert!(
        rows.contains(&"Keyboard: Help / ヘルプ".to_owned()),
        "{rows:?}"
    );
    let (rows, _) = searched("ja", "試聴");
    assert!(
        rows.contains(&"History: Audition / 試聴".to_owned()),
        "{rows:?}"
    );
}

#[test]
fn every_palette_row_comes_from_the_catalog() {
    let catalog: BTreeSet<_> = i18n::keys()
        .filter(|k| k.starts_with("cmd_") || k.starts_with("palette_"))
        .filter(|k| !matches!(*k, "palette_unreadable" | "palette_unsaved"))
        .collect();
    for language in ["ja", "en"] {
        with_language(language, || {
            let mut used = BTreeSet::new();
            for (_ctx, s) in [open(), open_simple()] {
                for command in palette::every(&s, Host::Main) {
                    let (row, screen, key) = command.parts();
                    let name = match language {
                        "ja" => format!("{} / {}", text_in("en", key), text_in("ja", key)),
                        _ => text_in("en", key).to_owned(),
                    };
                    assert_eq!(row, format!("{}: {name}", text_in(language, screen)));
                    assert!(language == "ja" || !japanese(&row), "{row}");
                    used.extend([screen, key]);
                }
            }
            assert_eq!(used, catalog);
        });
    }
}
