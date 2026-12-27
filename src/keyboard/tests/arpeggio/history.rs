//! What the arpeggio played goes to the history and the repeat, note by note.
use super::*;
use crate::{
    engine::{
        arpeggio::{Arpeggio, Block, Played, Ticks, length},
        phrase,
    },
    history::{Entry, Kind},
};
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;
/// The frames of a callback: 10 ms.
const BLOCK: usize = 480;
/// The triad of Z over the two octaves of a new keyboard.
const TRIAD: [u8; 6] = [48, 52, 55, 60, 64, 67];

/// A session and the audio thread's clock of its lane, both on a time only `pass` moves.
struct Rig {
    ctx: egui::Context,
    s: Session,
    arpeggio: Arpeggio,
    began: Instant,
    frame: u64,
    /// What the repeat was told since it was last looked at.
    repeats: Vec<phrase::Command>,
    /// Every Note On reported.
    ons: Vec<Played>,
}

impl Rig {
    fn new() -> Self {
        let (ctx, s) = on();
        Self {
            ctx,
            s,
            arpeggio: Arpeggio::default(),
            began: Instant::now(),
            frame: 0,
            repeats: vec![],
            ons: vec![],
        }
    }

    fn holding() -> Self {
        let mut rig = Self::new();
        set(&rig.ctx, &mut rig.s, "hold");
        assert!(rig.s.arpeggio.settings.hold);
        rig
    }

    /// One frame of the window, after the caller's order: the reports, then the input.
    fn frame(&mut self, events: Vec<egui::Event>) {
        let now = length(self.frame, RATE);
        self.s.clock = Instant::now().checked_sub(now).unwrap();
        if self.s.arpeggiating().is_some() {
            let mut played = self.arpeggio.played();
            self.ons.extend(played.iter().filter(|n| n.velocity > 0));
            for note in &mut played {
                note.at = self.s.clock + (note.at - self.began);
            }
            self.s.arpeggio_played(played);
        }
        run(&self.ctx, &mut self.s, events, true);
        for (_, sent) in self.s.take_sent() {
            match sent {
                Sent::Arpeggio(command) => self.arpeggio.change(command),
                Sent::Phrase(command) => self.repeats.push(command),
                other => panic!("{other:?}"),
            }
        }
    }

    /// Lets `ms` pass in callbacks, with a frame every 50 ms at most.
    fn pass(&mut self, ms: u64) {
        let mut ticks = Ticks::default();
        for n in 1..=ms / 10 {
            let block = Block {
                frame: self.frame,
                frames: BLOCK,
                rate: RATE,
                now: self.began + length(self.frame, RATE),
            };
            self.arpeggio.block(&block, &mut ticks);
            self.frame += BLOCK as u64;
            if n % 5 == 0 || n == ms / 10 {
                self.frame(vec![]);
            }
        }
    }

    /// Holds `k` for `ms`.
    fn play(&mut self, k: Key, ms: u64) {
        self.frame(vec![press(k)]);
        self.pass(ms);
        self.frame(vec![release(k)]);
        self.pass(20);
    }

    fn escape(&mut self) {
        self.frame(tap(Key::Escape, NONE).to_vec());
        self.pass(20);
    }

    /// The one entry handed over since the last call.
    fn entry(&mut self) -> Entry {
        let mut entries = self.s.take_entries();
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(entries[0].kind, Kind::Phrase);
        entries.remove(0)
    }

    fn none(&mut self) {
        assert!(self.s.take_entries().is_empty());
    }

    fn repeat(&mut self) {
        super::super::float::click_text(
            &self.ctx,
            &mut self.s,
            "repeat",
            egui::PointerButton::Primary,
        );
        assert!(self.s.repeat);
    }
}

/// (tick, pitch) of each Note On.
fn ons(entry: &Entry) -> Vec<(u64, u8)> {
    let e = entry.events.iter().filter(|e| crate::recording::note_on(e));
    e.map(|e| (e.tick, e.data[0])).collect()
}

fn pitches(entry: &Entry) -> Vec<u8> {
    ons(entry).into_iter().map(|(_, pitch)| pitch).collect()
}

/// 125 ms at 120 BPM are 120 ticks; rounding to milliseconds and ticks moves a note by one.
fn assert_spaced(entry: &Entry) {
    for pair in ons(entry).windows(2) {
        let apart = pair[1].0 - pair[0].0;
        assert!(apart.abs_diff(120) <= 1, "{:?}", ons(entry));
    }
}

#[test]
fn chords_played_one_after_another_are_one_entry_of_the_notes_that_sounded() {
    let mut rig = Rig::new();
    rig.play(Key::Z, 1000);
    rig.pass(300);
    rig.play(Key::X, 500);
    rig.none();
    assert!(!rig.s.resting(), "the phrase may go on");
    rig.pass(1800);
    rig.none();
    rig.pass(300);
    let entry = rig.entry();
    let sounded: Vec<u8> = rig.ons.iter().map(|note| note.pitch).collect();
    assert_eq!(pitches(&entry), sounded);
    assert_eq!(sounded[..8], [48, 52, 55, 60, 64, 67, 48, 52]);
    assert_eq!(sounded[8..], [50, 53, 57, 62]);
    // At the times they sounded, the rest between the chords included.
    let first = rig.ons[0].at;
    for ((tick, _), note) in ons(&entry).into_iter().zip(&rig.ons) {
        let exact = (note.at - first).as_secs_f64() * 960.0;
        assert!((tick as f64 - exact).abs() <= 2.0, "{tick} for {exact}");
    }
    // The last note sounded until the key was released.
    assert!(entry.length > ons(&entry).last().unwrap().0 + 90);
    assert!(rig.s.arpeggiating().is_none() && rig.s.resting());
    rig.pass(3000);
    rig.none();
}

#[test]
fn a_held_chord_leaves_its_last_lap_when_the_next_begins_or_it_stops() {
    let mut rig = Rig::holding();
    rig.play(Key::Z, 100);
    // Ten laps of six notes.
    rig.pass(7500);
    rig.none();
    assert!(rig.s.ticking(), "the reports are collected on");
    assert!(rig.s.resting(), "no hand waits for a key");
    rig.play(Key::X, 100);
    rig.pass(100);
    let entry = rig.entry();
    let mut lap = pitches(&entry);
    lap.sort_unstable();
    assert_eq!(lap, TRIAD);
    assert_spaced(&entry);
    assert!((719..=721).contains(&entry.length), "{}", entry.length);

    rig.pass(7500);
    rig.none();
    rig.escape();
    let mut lap = pitches(&rig.entry());
    lap.sort_unstable();
    assert_eq!(lap, [50, 53, 57, 62, 65, 69]);
    assert!(rig.s.arpeggiating().is_none());
    rig.pass(3000);
    rig.none();
}

#[test]
fn less_than_a_lap_is_kept_as_far_as_it_sounded() {
    let mut rig = Rig::holding();
    rig.play(Key::Z, 100);
    // The third note began at 250 ms.
    rig.pass(200);
    rig.escape();
    assert_eq!(pitches(&rig.entry()), [48, 52, 55]);
    // Stopped before the audio thread heard of it, nothing sounded.
    rig.frame([tap(Key::Z, NONE), tap(Key::Escape, NONE)].concat());
    rig.pass(100);
    rig.none();
    assert!(rig.s.arpeggiating().is_none());
}

#[test]
fn a_key_joining_the_chord_or_another_setting_goes_on_with_its_entry() {
    let mut rig = Rig::holding();
    rig.frame(vec![press(Key::Z)]);
    rig.pass(1000);
    rig.frame(vec![press(Key::X)]);
    rig.pass(2000);
    rig.frame(vec![release(Key::Z), release(Key::X)]);
    set(&rig.ctx, &mut rig.s, "1");
    rig.frame(vec![]);
    rig.pass(1000);
    rig.none();
    rig.escape();
    let mut lap = pitches(&rig.entry());
    lap.sort_unstable();
    assert_eq!(lap, [48, 50, 52, 53, 55, 57]);
}

#[test]
fn closing_the_pane_and_switching_hold_end_the_entry() {
    let mut rig = Rig::new();
    rig.frame(vec![press(Key::Z)]);
    rig.pass(490);
    set(&rig.ctx, &mut rig.s, "hold");
    rig.frame(vec![]);
    rig.pass(200);
    // What sounded before `hold` is an entry of its own.
    assert_eq!(pitches(&rig.entry()), [48, 52, 55, 60]);
    rig.pass(700);
    rig.none();
    button(&rig.ctx, &mut rig.s);
    rig.frame(vec![]);
    rig.pass(20);
    assert!(!rig.s.dock.has(Pane::Arpeggio));
    assert_eq!(pitches(&rig.entry()).len(), 6);
}

#[test]
fn the_repeat_plays_the_arpeggio_again_note_by_note() {
    let mut rig = Rig::new();
    rig.repeat();
    rig.play(Key::Z, 700);
    assert!(rig.repeats.is_empty());
    rig.pass(2100);
    let [phrase::Command::Play { notes, .. }] = rig.repeats.as_slice() else {
        panic!("{:?}", rig.repeats);
    };
    let ons: Vec<_> = notes.iter().filter(|note| note.2 > 0).collect();
    assert_eq!(ons.iter().map(|note| note.1).collect::<Vec<_>>(), TRIAD);
    for (n, note) in ons.iter().enumerate() {
        let exact = Duration::from_millis(125 * n as u64);
        assert!(note.0.abs_diff(exact) <= Duration::from_millis(1));
    }
}

#[test]
fn nothing_repeats_over_a_held_arpeggio() {
    let mut rig = Rig::holding();
    rig.repeat();
    rig.play(Key::Z, 100);
    rig.pass(3000);
    rig.play(Key::X, 100);
    rig.pass(3000);
    // Switched off and on again there is a phrase to repeat, but the chord goes on.
    for _ in 0..2 {
        super::super::float::click_text(
            &rig.ctx,
            &mut rig.s,
            "repeat",
            egui::PointerButton::Primary,
        );
        rig.frame(vec![]);
    }
    assert!(rig.s.repeat && rig.s.last_phrase.is_some());
    rig.escape();
    rig.pass(3000);
    assert!(rig.repeats.is_empty(), "{:?}", rig.repeats);
}

#[test]
fn a_phrase_that_ends_under_hold_does_not_repeat_over_the_chord() {
    let mut rig = Rig::new();
    rig.repeat();
    rig.play(Key::Z, 500);
    set(&rig.ctx, &mut rig.s, "hold");
    // The first held note ends the phrase before it.
    rig.play(Key::X, 100);
    assert_eq!(pitches(&rig.entry())[..4], TRIAD[..4]);
    rig.pass(3000);
    assert!(rig.repeats.is_empty(), "{:?}", rig.repeats);
}

#[test]
fn exit_keeps_what_sounded() {
    for hold in [false, true] {
        let mut rig = if hold { Rig::holding() } else { Rig::new() };
        rig.frame(vec![press(Key::Z)]);
        rig.pass(320);
        rig.s.finish();
        let entry = rig.entry();
        assert_eq!(pitches(&entry), [48, 52, 55], "hold {hold}");
        // The note still sounding ends there: about 70 of its 125 ms, and
        // more on a busy machine, whose clock goes on between the frames.
        let last = entry.length - ons(&entry)[2].0;
        assert!((60..120).contains(&last), "hold {hold}: {last}");
    }
}

#[test]
fn reports_that_begin_with_a_note_off_or_miss_one_leave_no_note_sounding() {
    let (_, mut s) = on();
    let clock = s.clock;
    let note = |ms, pitch, velocity| Played {
        at: clock + Duration::from_millis(ms),
        pitch,
        velocity,
        chord: None,
        steps: 0,
    };
    s.arpeggio.reports.from = Some(0);
    s.arpeggio_played(vec![
        note(0, 40, 0),
        note(10, 60, 80),
        note(135, 64, 80),
        note(260, 64, 0),
    ]);
    assert!(s.arpeggiating().is_none());
    s.finish();
    let entries = s.take_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(pitches(&entries[0]), [60, 64]);
    assert!((239..=241).contains(&entries[0].length));
}

#[test]
#[ignore = "requires installed Surge XT and default audio output; emits audio"]
fn the_running_stream_leaves_its_spacing_in_the_history() {
    crate::native_test::native(streamed);
}

/// Plays `events` and lets `time` pass as the app does: the reports, the frame, what it sent.
fn stream(
    engine: &mut crate::engine::Engine,
    ctx: &egui::Context,
    s: &mut Session,
    events: Vec<egui::Event>,
    time: Duration,
) {
    let until = Instant::now() + time;
    let mut events = Some(events);
    while events.is_some() || Instant::now() < until {
        engine.pump();
        if let Some(container) = s.arpeggiating() {
            s.arpeggio_played(engine.arpeggio_played(container));
        }
        run(ctx, s, events.take().unwrap_or_default(), true);
        for (lane, sent) in s.take_sent() {
            match sent {
                Sent::Arpeggio(command) => engine.arpeggio(lane, command),
                other => panic!("{other:?}"),
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

fn streamed() {
    use crate::engine::{Engine, Output};
    let output = Output::open_default().unwrap();
    let mut engine = Engine::start(&output, None, Default::default()).unwrap();
    assert_eq!(engine.open(&Default::default()).unwrap(), 0);
    for hold in [false, true] {
        let (ctx, mut s) = on();
        s.arpeggio.settings.hold = hold;
        let ms = Duration::from_millis;
        stream(&mut engine, &ctx, &mut s, vec![press(Key::Z)], ms(3000));
        let escape = tap(Key::Escape, NONE).to_vec();
        let end = [vec![release(Key::Z)], escape].concat();
        stream(&mut engine, &ctx, &mut s, end, ms(2300));
        let entries = s.take_entries();
        assert_eq!(entries.len(), 1, "hold {hold}");
        let at = ons(&entries[0]);
        // 0.96 ticks a millisecond.
        let apart: Vec<f64> = (at.windows(2))
            .map(|pair| (pair[1].0 - pair[0].0) as f64 / 0.96)
            .collect();
        println!("hold {hold}, ms between the notes: {apart:.1?}");
        assert!(at.len() >= if hold { 6 } else { 23 }, "{at:?}");
        assert!(apart.iter().all(|apart| (apart - 125.0).abs() <= 2.0));
    }
}
