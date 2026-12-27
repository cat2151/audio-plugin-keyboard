//! The history pane, keyed and clicked headless over day files in a scratch directory.
use super::*;
use crate::keyboard::{history_window, phrase::Looper};
use crate::{
    chain_settings::Settings as Patch,
    engine::phrase::Command,
    history::{self, Entry, Kind, Pin},
    smf::model::Event,
    workspace::tests::scratch,
};
use std::{path::Path, time::Duration};

const DAYS: [&str; 2] = ["2026-12-08", "2026-12-09"];
/// 4/4 at 120 BPM.
const MEASURE: Duration = Duration::from_secs(2);
const HISTORY_SIZE: egui::Vec2 = egui::vec2(560.0, 420.0);

fn note(tick: u64, status: u8, pitch: u8, velocity: u8) -> Event {
    Event {
        tick,
        delta: 0,
        status,
        meta_type: 0,
        data: vec![pitch, velocity],
    }
}

/// One quarter note of `pitch` at 120 BPM.
fn entry(kind: Kind, container: &str, pitch: u8) -> Entry {
    Entry {
        kind,
        container: container.into(),
        patch: Patch::default(),
        tempo: 500_000,
        length: 480,
        events: vec![note(0, 0x90, pitch, 100), note(480, 0x80, pitch, 0)],
    }
}

/// Two days of two entries each: 12-08 #1 C4 and #2 a kick on Drums, 12-09 #1 D4 and #2 a take
/// of E4.
pub(super) fn days(name: &str) -> std::path::PathBuf {
    let dir = scratch(name);
    for date in DAYS {
        let _ = std::fs::remove_file(history::day_path(&dir, date));
    }
    let _ = std::fs::remove_file(history::pins_path(&dir));
    let entries = [
        (DAYS[0], entry(Kind::Phrase, "Init Saw", 60)),
        (DAYS[0], entry(Kind::Phrase, "Drums", 36)),
        (DAYS[1], entry(Kind::Phrase, "Init Saw", 62)),
        (DAYS[1], entry(Kind::Take, "Init Saw", 64)),
    ];
    for (date, entry) in entries {
        history::append(&history::day_path(&dir, date), &entry).unwrap();
    }
    dir
}

/// A keyboard over the history in `dir`, with its history pane opened by Ctrl+J, and a
/// context the pane is drawn in on its own.
pub(super) fn opened(dir: &Path) -> (egui::Context, Session, egui::Context) {
    let (ctx, mut s) = open();
    s.keep_history_in(dir.to_owned());
    run(&ctx, &mut s, tap(Key::J, Modifiers::CTRL).to_vec(), true);
    assert!(s.history.is_some(), "Ctrl+J opens the history pane");
    let window = egui::Context::default();
    draw(&window, &mut s, vec![]);
    (ctx, s, window)
}

/// One frame of the history pane on its own.
fn draw(ctx: &egui::Context, s: &mut Session, events: Vec<egui::Event>) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, HISTORY_SIZE)),
            ..Default::default()
        },
        |ui| history_window::test_ui(ui, s),
    );
    output.textures_delta.clear();
    output
}

/// Each key pressed and released in the focused history pane.
pub(super) fn keys(window: &egui::Context, s: &mut Session, keys: &[(Key, Modifiers)]) {
    let events = keys.iter().flat_map(|&(k, m)| tap(k, m)).collect();
    draw(window, s, events);
}

pub(super) fn plain(k: Key) -> (Key, Modifiers) {
    (k, Modifiers::NONE)
}

fn click(window: &egui::Context, s: &mut Session, at: egui::Pos2) {
    draw(window, s, pointer(at, Some(true)));
    draw(window, s, pointer(at, Some(false)));
}

fn rect(window: &egui::Context, key: impl std::hash::Hash + std::fmt::Debug) -> egui::Rect {
    window
        .data(|d| d.get_temp(egui::Id::unique(key)))
        .expect("drawn")
}

/// The listed `(date, number, pinned)` and the selected index.
fn listed(s: &Session) -> (Vec<(String, u64, bool)>, usize) {
    let (rows, selected, _) = history_window::listed(s).unwrap();
    (rows, selected)
}

fn row(date: &str, number: u64, pinned: bool) -> (String, u64, bool) {
    (date.into(), number, pinned)
}

/// The audition commands sent since the last call, with their containers.
fn auditions(s: &mut Session) -> Vec<(usize, Command)> {
    s.take_sent()
        .into_iter()
        .filter_map(|(i, sent)| match sent {
            Sent::Audition(c) => Some((i, c)),
            _ => None,
        })
        .collect()
}

/// The pitches a Play starts.
fn played(command: &Command) -> Vec<u8> {
    match command {
        Command::Play { notes, .. } => notes.iter().filter(|n| n.2 > 0).map(|n| n.1).collect(),
        other => panic!("not a Play: {other:?}"),
    }
}

fn rewind(s: &mut Session, by: Duration) {
    s.clock = s.clock.checked_sub(by).unwrap();
}

pub(super) fn pins(dir: &Path) -> Vec<Pin> {
    history::read_pins(&history::pins_path(dir)).unwrap()
}

pub(super) fn pin(date: &str, number: u64) -> Pin {
    Pin {
        date: date.into(),
        number,
    }
}

#[test]
fn days_are_listed_newest_first_under_their_headings() {
    let dir = days("history-window-days");
    let (_, mut s, window) = opened(&dir);
    let output = draw(&window, &mut s, vec![]);
    assert_eq!(
        listed(&s),
        (
            vec![
                row(DAYS[1], 2, false),
                row(DAYS[1], 1, false),
                row(DAYS[0], 2, false),
                row(DAYS[0], 1, false),
            ],
            0
        )
    );
    let texts = texts(&output);
    let y = |text: &str| {
        let found = texts.iter().filter(|(t, _)| t == text);
        found.map(|(_, r)| r.top()).collect::<Vec<_>>()
    };
    let (newer, older) = (y(DAYS[1]), y(DAYS[0]));
    assert_eq!((newer.len(), older.len()), (1, 1), "one heading per day");
    assert!(newer[0] < older[0], "the newer day is above");
    assert!(y("Pinned").is_empty(), "no Pinned section without pins");
    // Number, length, container and the button of each row.
    for text in ["#2", " 0:00", "Drums", "loop"] {
        assert!(!y(text).is_empty(), "{text} is drawn");
    }
    // The mini piano roll: gray 30 under the notes in blue.
    let fills: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) => Some(r.fill),
            _ => None,
        })
        .collect();
    assert!(fills.contains(&egui::Color32::from_gray(30)));
    assert!(fills.contains(&egui::Color32::from_rgb(0x66, 0xd9, 0xef)));
}

#[test]
fn arrows_select_and_space_auditions_until_pressed_again() {
    let dir = days("history-window-audition");
    let (_, mut s, window) = opened(&dir);
    keys(&window, &mut s, &[plain(Key::ArrowDown)]);
    assert_eq!(listed(&s).1, 1);
    assert!(
        auditions(&mut s).is_empty(),
        "selecting alone plays nothing"
    );
    keys(&window, &mut s, &[plain(Key::Space)]);
    let sent = auditions(&mut s);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(played(&sent[0].1), [62], "12-09 #1 plays");
    assert!(history_window::listed(&s).unwrap().2);
    assert!(history_window::title(&s).ends_with("· #1"));
    // Browsing while listening moves the listening along.
    keys(&window, &mut s, &[plain(Key::ArrowDown)]);
    let sent = auditions(&mut s);
    assert_eq!(played(&sent.last().unwrap().1), [36]);
    // No Drums container here, so the kick plays on the selected one.
    assert_eq!(sent.last().unwrap().0, 0);
    keys(&window, &mut s, &[plain(Key::Space)]);
    assert_eq!(auditions(&mut s), [(0, Command::Stop)]);
    assert!(!history_window::listed(&s).unwrap().2);
    assert_eq!(history_window::title(&s), crate::i18n::t("pane_history"));
}

#[test]
fn an_audition_goes_on_to_the_next_entry_after_a_silent_measure_and_stops_after_the_last() {
    let dir = days("history-window-advance");
    let (ctx, mut s, window) = opened(&dir);
    // 12-08 #2, then 12-09 #1 and #2 in the order they were played.
    keys(
        &window,
        &mut s,
        &[plain(Key::ArrowDown), plain(Key::ArrowDown)],
    );
    keys(&window, &mut s, &[plain(Key::Space)]);
    let clock = s.clock;
    let first = auditions(&mut s);
    assert_eq!(played(&first.last().unwrap().1), [36]);
    rewind(&mut s, Duration::from_millis(700));
    run(&ctx, &mut s, vec![], true);
    assert!(history_window::title(&s).ends_with("#2 to #1 wait 2"));
    assert!(auditions(&mut s).is_empty());
    // A quarter note and a measure at 120 BPM.
    rewind(&mut s, Duration::from_millis(1900));
    run(&ctx, &mut s, vec![], true);
    let next = auditions(&mut s);
    assert_eq!(next[0], (0, Command::Stop));
    assert_eq!(played(&next[1].1), [62]);
    let Command::Play { start, .. } = &next[1].1 else {
        unreachable!()
    };
    let Command::Play { start: was, .. } = &first.last().unwrap().1 else {
        unreachable!()
    };
    // On time on the session's clock, which the test moved back.
    let at = |instant: &std::time::Instant, clock| instant.duration_since(clock);
    assert_eq!(
        at(start, s.clock),
        at(was, clock) + Duration::from_millis(2500)
    );
    rewind(&mut s, Duration::from_millis(2500));
    run(&ctx, &mut s, vec![], true);
    assert_eq!(played(&auditions(&mut s)[1].1), [64]);
    // The last one has no measure after it.
    rewind(&mut s, Duration::from_millis(600));
    run(&ctx, &mut s, vec![], true);
    assert_eq!(auditions(&mut s), [(0, Command::Stop)]);
    assert!(!history_window::auditioning(&s));
}

#[test]
fn p_pins_a_row_into_the_pinned_section_and_ctrl_arrows_reorder_the_pins() {
    let dir = days("history-window-pins");
    let (_, mut s, window) = opened(&dir);
    keys(&window, &mut s, &[plain(Key::ArrowDown), plain(Key::P)]);
    assert_eq!(listed(&s).0[0], row(DAYS[1], 1, true));
    assert_eq!(listed(&s).1, 0, "the pinned row stays selected");
    assert_eq!(pins(&dir), [pin(DAYS[1], 1)]);
    let output = draw(&window, &mut s, vec![]);
    let texts = texts(&output);
    let tops = |text: &str| {
        let found = texts.iter().filter(|(t, _)| t == text);
        found.map(|(_, r)| r.top()).collect::<Vec<_>>()
    };
    // The pinned row shows its day; the day's heading follows the Pinned section.
    let (pinned, day) = (tops("Pinned"), tops(DAYS[1]));
    assert_eq!((pinned.len(), day.len()), (1, 2));
    assert!(day.iter().all(|&y| pinned[0] < y));
    // 12-08 #2 goes after it.
    keys(
        &window,
        &mut s,
        &[plain(Key::ArrowDown), plain(Key::ArrowDown)],
    );
    assert_eq!(listed(&s).0[2], row(DAYS[0], 2, false));
    keys(&window, &mut s, &[plain(Key::P)]);
    assert_eq!(
        listed(&s).0[..2],
        [row(DAYS[1], 1, true), row(DAYS[0], 2, true)]
    );
    assert_eq!(listed(&s).1, 1);
    keys(&window, &mut s, &[(Key::ArrowUp, Modifiers::CTRL)]);
    assert_eq!(
        listed(&s).0[..2],
        [row(DAYS[0], 2, true), row(DAYS[1], 1, true)]
    );
    assert_eq!(listed(&s).1, 0, "the moved row stays selected");
    assert_eq!(pins(&dir), [pin(DAYS[0], 2), pin(DAYS[1], 1)]);
    // Nothing above the first, and an unpinned row does not move.
    keys(&window, &mut s, &[(Key::ArrowUp, Modifiers::CTRL)]);
    keys(
        &window,
        &mut s,
        &[plain(Key::ArrowDown), plain(Key::ArrowDown)],
    );
    keys(&window, &mut s, &[(Key::ArrowUp, Modifiers::CTRL)]);
    assert_eq!(pins(&dir), [pin(DAYS[0], 2), pin(DAYS[1], 1)]);
    // P on a pinned row unpins it back under its day.
    keys(
        &window,
        &mut s,
        &[plain(Key::ArrowUp), plain(Key::ArrowUp), plain(Key::P)],
    );
    assert_eq!(pins(&dir), [pin(DAYS[1], 1)]);
    assert_eq!(listed(&s).0[listed(&s).1], row(DAYS[0], 2, false));
    // The pins are read back when the window opens again.
    let (_, s, _) = opened(&dir);
    assert_eq!(listed(&s).0[0], row(DAYS[1], 1, true));
}

#[test]
fn enter_makes_the_selected_row_the_loop_of_the_selected_container() {
    let dir = days("history-window-loop");
    let (ctx, mut s, window) = opened(&dir);
    keys(&window, &mut s, &[plain(Key::ArrowDown), plain(Key::Enter)]);
    let sent: Vec<_> = s.take_sent();
    let plays: Vec<_> = sent
        .iter()
        .filter_map(|(i, x)| match x {
            Sent::Phrase(c @ Command::Play { .. }) => Some((*i, c.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(plays.len(), 1, "{sent:?}");
    assert_eq!((plays[0].0, played(&plays[0].1)), (0, vec![62]));
    let Command::Play { length, .. } = &plays[0].1 else {
        unreachable!()
    };
    assert_eq!(*length, MEASURE);
    assert!(matches!(s.sounds[0].looper, Looper::Looping { .. }));
    assert!(s.phrase_loop, "the phrase loop switch is on");
    let ons: Vec<_> = s.sounds[0]
        .loop_events
        .iter()
        .filter(|e| crate::recording::note_on(e))
        .map(|e| (e.tick, e.data[0]))
        .collect();
    assert_eq!(ons, [(0, 62)]);
    // The next one replaces it; the one from the history is not added to it again.
    keys(&window, &mut s, &[plain(Key::ArrowUp)]);
    draw(&window, &mut s, vec![]);
    let at = rect(&window, ("history-loop", 0usize)).center();
    click(&window, &mut s, at);
    run(&ctx, &mut s, vec![], true);
    assert!(s.take_entries().iter().all(|e| e.kind != Kind::Loop));
    let ons = s.sounds[0]
        .loop_events
        .iter()
        .filter(|e| crate::recording::note_on(e));
    assert_eq!(ons.map(|e| e.data[0]).collect::<Vec<_>>(), [64]);
}

#[test]
fn choosing_a_container_lists_only_its_rows() {
    let dir = days("history-window-filter");
    let (_, mut s, window) = opened(&dir);
    let choose = |s: &mut Session, option: &str| {
        click(&window, s, rect(&window, "history-filter").center());
        draw(&window, s, vec![]);
        let at = rect(&window, ("history-filter-option", option.to_owned())).center();
        click(&window, s, at);
        draw(&window, s, vec![]);
    };
    choose(&mut s, "Drums");
    assert_eq!(listed(&s), (vec![row(DAYS[0], 2, false)], 0));
    choose(&mut s, "全container");
    assert_eq!(listed(&s).0.len(), 4);
}

mod languages;
mod pane;
