use super::*;
use crate::keyboard::dock::Pane;
use crate::workspace::tests::scratch;

const PIANO: &str = "[root]\nrow = [{ view = \"keyboard\" }, { view = \"piano\" }]\n";

/// An empty history directory in a scratch directory.
fn directory(name: &str) -> PathBuf {
    let directory = scratch(name).join(DIRECTORY);
    let _ = fs::remove_dir_all(&directory);
    directory
}

#[test]
fn sequence_breaks_timestamp_ties_and_duplicates_keep_the_first_file() {
    let directory = directory("layout-history-sequence");
    let stamp = "2026-05-08_17-32-00";
    save_text(&directory, stamp, "[root]\nview = 'keyboard'\n", None).unwrap();
    save_text(&directory, stamp, PIANO, None).unwrap();
    save_text(
        &directory,
        "2026-05-08_17-32-01",
        "# same\n[root]\nview = \"keyboard\"\n",
        None,
    )
    .unwrap();
    let names: Vec<_> = (entries(&directory).unwrap().into_iter())
        .map(|entry| entry.timestamp)
        .collect();
    assert_eq!(names, [format!("{stamp}_002"), format!("{stamp}_001")]);
}

#[test]
fn naming_a_duplicate_changes_the_oldest_file_and_preserves_its_layout_text() {
    let directory = directory("layout-history-name");
    let first = "2026-05-08_17-32-00";
    let later = "2026-05-08_17-32-01";
    let text = "# keep this\n[root]\nview = 'keyboard' # and this\n";
    save_text(&directory, first, text, None).unwrap();
    save_text(&directory, later, text, Some("普段の \"作業\"")).unwrap();
    let saved = entries(&directory).unwrap();
    assert_eq!(saved.len(), 1);
    let entry = &saved[0];
    assert_eq!(entry.timestamp, format!("{first}_001"));
    assert_eq!(entry.name(), Some("普段の \"作業\""));
    set_pinned(&directory, entry, true).unwrap();
    save_text(&directory, later, text, None).unwrap();
    rename(&directory, entry, "別の名前").unwrap();
    let updated = fs::read_to_string(&entry.path).unwrap();
    assert!(updated.ends_with(text));
    let saved = entries(&directory).unwrap();
    assert!(saved[0].pinned());
    assert_eq!(saved[0].name(), Some("別の名前"));
    rename(&directory, entry, "").unwrap();
    set_pinned(&directory, entry, false).unwrap();
    let saved = entries(&directory).unwrap();
    assert_eq!((saved[0].name(), saved[0].pinned()), (None, false));
}

#[cfg(windows)]
#[test]
fn a_file_another_process_holds_for_a_moment_is_still_named() {
    use std::os::windows::fs::OpenOptionsExt;
    let directory = directory("layout-history-held");
    let piano = file::read(PIANO).unwrap();
    save(&directory, &piano).unwrap();
    let path = entries(&directory).unwrap().remove(0).path;
    // Shared for reading and writing, not for deleting.
    let held = (fs::OpenOptions::new().read(true).share_mode(3))
        .open(&path)
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(held);
    });
    name_layout(&directory, &piano, "弾く").unwrap();
    release.join().unwrap();
    assert_eq!(entries(&directory).unwrap()[0].name(), Some("弾く"));
}

#[test]
fn a_snapshot_with_name_and_pinned_reads_as_its_layout() {
    let directory = directory("layout-history-read");
    save_text(&directory, "2026-05-08_17-32-00", PIANO, Some("弾く")).unwrap();
    set_pinned(&directory, &entries(&directory).unwrap()[0], true).unwrap();
    let saved = entries(&directory).unwrap();
    let text = fs::read_to_string(&saved[0].path).unwrap();
    assert!(file::read(&text).is_err(), "{text}");
    let snapshot = saved[0].snapshot.as_ref().unwrap();
    assert_eq!(
        (snapshot.name.as_deref(), snapshot.pinned),
        (Some("弾く"), true)
    );
    let layout = snapshot.layout().unwrap();
    assert_eq!(layout.panes(), [Pane::Keyboard, Pane::Piano]);
}

#[test]
fn naming_a_kept_layout_reuses_its_file_and_finds_it_as_the_original() {
    let directory = directory("layout-history-original");
    let piano = file::read(PIANO).unwrap();
    save(&directory, &piano).unwrap();
    name_layout(&directory, &piano, "弾く").unwrap();
    let saved = entries(&directory).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].name(), Some("弾く"));
    let found = original_entry(&saved, &piano).map(|entry| &entry.path);
    assert_eq!(found, Some(&saved[0].path));
    assert!(original_entry(&saved, &Layout::default()).is_none());
}
