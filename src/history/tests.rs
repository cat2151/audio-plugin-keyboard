use super::*;
use crate::workspace::tests::{instrument, scratch};

fn event(tick: u64, status: u8, data: [u8; 2]) -> Event {
    Event {
        tick,
        delta: 0,
        status,
        meta_type: 0,
        data: data.to_vec(),
    }
}

fn phrase() -> Entry {
    Entry {
        kind: Kind::Phrase,
        container: "Init Saw".into(),
        patch: Patch::default(),
        tempo: 500_000,
        length: 960,
        events: vec![
            event(0, 0xb0, [1, 0]),
            event(0, 0x90, [60, 80]),
            event(240, 0xb0, [1, 64]),
            event(480, 0x80, [60, 0]),
            event(480, 0x90, [64, 100]),
            event(960, 0x80, [64, 0]),
        ],
    }
}

fn take() -> Entry {
    Entry {
        kind: Kind::Take,
        container: "Bass 2".into(),
        patch: Patch {
            instrument: Some(instrument()),
            ..Patch::default()
        },
        tempo: 400_000,
        // Two bars, silent after the note.
        length: 3840,
        events: vec![event(120, 0x90, [48, 127]), event(600, 0x80, [48, 0])],
    }
}

/// Without the deltas, which the file computes from the ticks.
fn notes(entry: &Entry) -> Vec<(u64, u8, Vec<u8>)> {
    let e = &entry.events;
    e.iter()
        .map(|e| (e.tick, e.status, e.data.clone()))
        .collect()
}

#[test]
fn entries_read_back_numbered_in_the_order_they_were_added() {
    let dir = scratch("history-read-back");
    let path = day_path(&dir, "2026-12-10");
    let _ = std::fs::remove_file(&path);
    assert_eq!(append(&path, &phrase()), Ok(1));
    assert_eq!(append(&path, &take()), Ok(2));
    let read = read(&path).unwrap();
    assert_eq!(read.len(), 2);
    for ((number, got), (want_number, want)) in read.iter().zip([(1, phrase()), (2, take())]) {
        assert_eq!(*number, want_number);
        assert_eq!(got.kind, want.kind);
        assert_eq!(got.container, want.container);
        assert_eq!(got.patch, want.patch);
        assert_eq!(got.tempo, want.tempo);
        assert_eq!(got.length, want.length);
        assert_eq!(notes(got), notes(&want));
    }
    // Other tools see one named track per entry.
    let music = smf::io::load(&path).unwrap();
    let names: Vec<_> = music.tracks.iter().map(|t| t.name().unwrap()).collect();
    assert_eq!(names, ["#1 Phrase", "#2 Take"]);
    assert!(!path.with_extension("mid.tmp").exists());
}

#[test]
fn a_file_that_is_not_a_day_file_is_left_as_it_is() {
    let dir = scratch("history-foreign");
    let path = day_path(&dir, "2026-12-11");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"not a midi file").unwrap();
    assert!(append(&path, &phrase()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"not a midi file");
}

#[test]
fn today_is_a_date() {
    let today = today();
    let parts: Vec<_> = today
        .split('-')
        .map(|p| p.parse::<u16>().unwrap())
        .collect();
    assert_eq!(today.len(), 10);
    assert!(parts[0] >= 2026 && (1..=12).contains(&parts[1]) && (1..=31).contains(&parts[2]));
}

#[test]
fn a_loop_reads_back_as_a_loop_and_its_pin_is_added_once_after_the_others() {
    let dir = scratch("history-pins");
    let path = day_path(&dir, "2026-12-11");
    let pins = pins_path(&dir);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&pins);
    let mut entry = phrase();
    entry.kind = Kind::Loop;
    entry.length = 1920;
    assert_eq!(append(&path, &entry), Ok(1));
    let read = read(&path).unwrap();
    assert_eq!(read[0].1.kind, Kind::Loop);
    assert_eq!(notes(&read[0].1), notes(&entry));
    assert_eq!(read_pins(&pins), Ok(vec![]));
    let at = |date: &str, number| Pin {
        date: date.into(),
        number,
    };
    pin(&pins, at("2026-12-10", 3)).unwrap();
    pin(&pins, at("2026-12-11", 1)).unwrap();
    pin(&pins, at("2026-12-10", 3)).unwrap();
    assert_eq!(
        read_pins(&pins),
        Ok(vec![at("2026-12-10", 3), at("2026-12-11", 1)])
    );
    // A file that does not hold pins is not overwritten.
    std::fs::write(&pins, b"{").unwrap();
    assert!(pin(&pins, at("2026-12-12", 1)).is_err());
    assert_eq!(std::fs::read(&pins).unwrap(), b"{");
}

#[test]
fn days_list_the_day_files_oldest_first() {
    let dir = scratch("history-days");
    let history = directory(&dir);
    std::fs::create_dir_all(&history).unwrap();
    for name in [
        "2026-12-09.mid",
        "2026-12-08.mid",
        "notes.mid",
        "2026-12-10.mid.tmp",
    ] {
        std::fs::write(history.join(name), b"").unwrap();
    }
    let _ = std::fs::remove_file(history.join("2026-12-10.mid"));
    assert_eq!(
        days(&dir),
        Ok(vec!["2026-12-08".into(), "2026-12-09".into()])
    );
    assert_eq!(days(&dir.join("none")), Ok(vec![]));
}
