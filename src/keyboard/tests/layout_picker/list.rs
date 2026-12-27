//! The kept layouts in the list: chosen again after a restart, named, pinned; a choice that
//! cannot be kept leaves the file alone.
use super::*;
use std::fs;

const NAME: &str = "普段の作業用";

fn open_list(ctx: &egui::Context, s: &mut Session) {
    dock::picker::open(s, None).unwrap();
    run(ctx, s, vec![], true);
}

fn history_dir(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join(layout_history::DIRECTORY)
}

#[test]
fn a_layout_used_before_a_restart_can_be_chosen_again() {
    let dir = directory("layout-picker-restart");
    let (ctx, mut s) = with_piano(&dir);
    dock::open(&mut s, Pane::History, false);
    poll(&ctx, &mut s);
    let used = s.dock.panes();
    assert!(
        used.contains(&Pane::Piano) && used.contains(&Pane::History),
        "{used:?}"
    );
    s.save_layout();

    let (ctx, mut s) = kept(&dir);
    assert_eq!(s.dock.panes(), used);
    dock::reset(&mut s);
    poll(&ctx, &mut s);
    assert_eq!(s.dock.panes(), DEFAULT);
    choose(&ctx, &mut s, "layout history");
    run(&ctx, &mut s, vec![], true);
    assert!(s.picker.active());
    assert_eq!(s.picker.listed(), [(None, false)]);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), used);
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
    poll(&ctx, &mut s);
    assert!(text(&dir).contains("view = \"history\""), "{}", text(&dir));

    let (_, r) = kept(&dir);
    assert_eq!(r.dock.panes(), used);
}

#[test]
fn arrows_preview_escape_restores_and_enter_survives_reopening_the_source() {
    let dir = directory("layout-picker-arrows");
    let (ctx, mut s) = with_piano(&dir);
    let written = text(&dir);
    let before = s.dock.text();

    open_list(&ctx, &mut s);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), DEFAULT);
    key(&ctx, &mut s, Key::Escape);
    assert!(!s.picker.active());
    assert_eq!(s.dock.text(), before);
    assert_eq!(text(&dir), written);
    assert!(!history_dir(&dir).exists());

    // Back on the row it opened with, Enter keeps the layout and keeps nothing.
    open_list(&ctx, &mut s);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowUp);
    assert!(s.picker.active());
    assert_eq!(s.dock.text(), before);
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
    assert_eq!(text(&dir), written);
    assert!(!history_dir(&dir).exists());

    open_list(&ctx, &mut s);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::Enter);
    let (ctx, mut s) = kept(&dir);
    assert_eq!(s.dock.panes(), DEFAULT);
    let entries = layout_history::entries(&history_dir(&dir)).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(fs::read_to_string(&entries[0].path).unwrap(), before);

    open_list(&ctx, &mut s);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), WITH_PIANO);
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
    let (_, mut r) = kept(&dir);
    assert_eq!(r.dock.panes(), WITH_PIANO);
    r.save_layout();
    // The default layout, replaced by the choice, and the piano's layout once.
    assert_eq!(kept_panes(&dir), [DEFAULT.to_vec(), WITH_PIANO.to_vec()]);
}

#[test]
fn naming_the_original_from_the_picker_keeps_it_open_and_reuses_the_archive() {
    let dir = directory("layout-picker-name");
    let (ctx, mut s) = with_piano(&dir);
    let written = text(&dir);
    open_list(&ctx, &mut s);
    key(&ctx, &mut s, Key::F2);
    assert!(s.picker.editing());
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, vec![egui::Event::Text(NAME.into())], true);
    key(&ctx, &mut s, Key::Enter);
    assert!(s.picker.active());
    assert!(!s.picker.editing());
    assert_eq!(s.picker.original_name(), Some(NAME));
    assert_eq!(s.picker.listed(), [(Some(NAME.into()), false)]);
    assert_eq!(text(&dir), written);
    assert_eq!(s.dock.panes(), WITH_PIANO);
    // F2 is the list's: no random patch is asked for.
    assert_eq!(s.take_random(), None);
    let archive = layout_history::entries(&history_dir(&dir)).unwrap()[0]
        .path
        .clone();

    key(&ctx, &mut s, Key::F2);
    run(&ctx, &mut s, vec![], true);
    key(&ctx, &mut s, Key::Escape);
    assert!(s.picker.active());
    assert!(!s.picker.editing());
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
    let entries = layout_history::entries(&history_dir(&dir)).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, archive);
    assert_eq!(entries[0].name(), Some(NAME));

    open_list(&ctx, &mut s);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), WITH_PIANO);
    assert_eq!(s.picker.selected_name(), Some(NAME));
}

#[test]
fn failed_archive_prevents_confirmation_and_cancel_can_still_restore() {
    let dir = directory("layout-picker-blocked");
    let (ctx, mut s) = with_piano(&dir);
    let written = text(&dir);
    open_list(&ctx, &mut s);
    // A file where the kept layouts' directory would be.
    fs::write(history_dir(&dir), "").unwrap();
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::Enter);
    assert!(s.picker.active());
    assert!(s.picker.error().is_some());
    assert_eq!(text(&dir), written);
    key(&ctx, &mut s, Key::Escape);
    assert_eq!(s.dock.panes(), WITH_PIANO);
    fs::remove_file(history_dir(&dir)).unwrap();
}

#[test]
fn confirming_a_preview_keeps_an_external_edit_to_the_active_file() {
    let dir = directory("layout-picker-external");
    let (ctx, mut s) = with_piano(&dir);
    open_list(&ctx, &mut s);
    let edited = format!("# external edit\n{}", text(&dir));
    fs::write(dir.join("layout-auto.toml"), &edited).unwrap();
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::Enter);
    assert!(s.picker.active());
    assert_eq!(text(&dir), edited);
    let error = s.picker.error().unwrap_or_default();
    assert!(error.contains("アプリの外で変更"), "{error}");
}

#[test]
fn a_kept_layout_that_does_not_read_is_listed_with_its_error_and_not_chosen() {
    let dir = directory("layout-picker-broken");
    let (ctx, mut s) = with_piano(&dir);
    let written = text(&dir);
    fs::create_dir_all(history_dir(&dir)).unwrap();
    let broken = "2026-05-01_17-32-00_001";
    fs::write(history_dir(&dir).join(format!("{broken}.toml")), "[root\n").unwrap();
    open_list(&ctx, &mut s);
    assert_eq!(s.picker.listed(), [(None, false)]);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    let error = s.picker.error().unwrap_or_default().to_owned();
    assert!(error.starts_with(broken), "{error}");
    // The default layout of the row before stays on screen, and is not kept.
    assert_eq!(s.dock.panes(), DEFAULT);
    key(&ctx, &mut s, Key::Enter);
    assert!(s.picker.active());
    assert_eq!(text(&dir), written);
    key(&ctx, &mut s, Key::Escape);
    assert_eq!(s.dock.panes(), WITH_PIANO);
}

/// Clicks the pin of the `index`th kept layout from the top.
fn click_pin(ctx: &egui::Context, s: &mut Session, index: usize) {
    let at = pin_at(ctx, s, index);
    run(ctx, s, vec![egui::Event::PointerMoved(at)], true);
    run(ctx, s, pointer(at, Some(true)), true);
    run(ctx, s, pointer(at, Some(false)), true);
}

/// Where the pin of the `index`th kept layout from the top is.
pub(super) fn pin_at(ctx: &egui::Context, s: &mut Session, index: usize) -> egui::Pos2 {
    let output = run(ctx, s, vec![], true);
    let mut pins: Vec<egui::Pos2> = (output.shapes.iter())
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path)
                if path.closed
                    && path.points.len() == 8
                    && path.points[1] - path.points[0] == egui::vec2(8.0, 0.0) =>
            {
                Some(path.points[0] + egui::vec2(4.0, 5.0))
            }
            _ => None,
        })
        .collect();
    pins.sort_by(|a, b| a.y.total_cmp(&b.y));
    pins[index]
}

#[test]
fn pin_buttons_reorder_multiple_entries_and_preserve_the_preview_on_reopen() {
    let dir = directory("layout-picker-pins");
    let (ctx, mut s) = with_piano(&dir);
    let piano = s.dock.text();
    dock::open(&mut s, Pane::History, false);
    poll(&ctx, &mut s);
    let history = s.dock.text();
    dock::reset(&mut s);
    poll(&ctx, &mut s);
    let initial = s.dock.text();
    let written = text(&dir);
    let kept_dir = history_dir(&dir);
    fs::remove_dir_all(&kept_dir).unwrap();
    fs::create_dir_all(&kept_dir).unwrap();
    let archive = |day| kept_dir.join(format!("2026-05-0{day}_17-32-00_001.toml"));
    let old = format!("name = 'Old'\n# layout comment\n{initial}");
    fs::write(archive(1), &old).unwrap();
    fs::write(archive(2), format!("name = 'Preview'\n{piano}")).unwrap();
    fs::write(archive(3), format!("name = 'Recent'\n{history}")).unwrap();
    let listed = |entries: [(&str, bool); 3]| entries.map(|(name, pin)| (Some(name.into()), pin));

    open_list(&ctx, &mut s);
    for _ in 0..3 {
        key(&ctx, &mut s, Key::ArrowDown);
    }
    assert_eq!(s.dock.panes(), WITH_PIANO);
    click_pin(&ctx, &mut s, 2);
    click_pin(&ctx, &mut s, 2);
    let pinned = listed([("Preview", true), ("Old", true), ("Recent", false)]);
    assert_eq!(s.picker.listed(), pinned);
    assert_eq!(s.picker.selected_name(), Some("Preview"));
    assert_eq!(s.dock.panes(), WITH_PIANO);
    assert_eq!(text(&dir), written);
    assert_eq!(
        fs::read_to_string(archive(1)).unwrap(),
        format!("pinned = true\n{old}")
    );

    dock::picker::cancel(&mut s, None);
    let (ctx, mut s) = kept(&dir);
    open_list(&ctx, &mut s);
    assert_eq!(s.picker.listed(), pinned);
    click_pin(&ctx, &mut s, 0);
    assert_eq!(
        s.picker.listed(),
        listed([("Old", true), ("Recent", false), ("Preview", false)])
    );
}

#[test]
fn the_name_button_shows_f2_in_its_tooltip() {
    let dir = directory("layout-picker-name-tooltip");
    let (ctx, mut s) = with_piano(&dir);
    open_list(&ctx, &mut s);
    let output = run(&ctx, &mut s, vec![], true);
    let button = texts(&output).into_iter().find(|(t, _)| t == "名前を編集");
    let at = button.expect("the name button").1.center();
    run(&ctx, &mut s, pointer(at, None), true);
    let shown = (0..120).any(|_| {
        let texts = texts(&run(&ctx, &mut s, vec![], true));
        texts.iter().filter(|(t, _)| t == "名前を編集").count() == 2
            && texts.iter().any(|(t, _)| t == "F2")
    });
    assert!(shown);
}
