use super::*;
use crate::engine::keys::Keys;

/// A stream of one lane, rendered block after block.
struct Stream {
    keys: Keys,
    rate: u32,
    frame: u64,
    began: Instant,
    /// Every word with the frame it falls on.
    words: Vec<(u64, u32)>,
}

impl Stream {
    fn new(rate: u32) -> Self {
        Self {
            keys: Keys::default(),
            rate,
            frame: 0,
            began: Instant::now(),
            words: vec![],
        }
    }

    fn play(&mut self, steps: &[(u8, u8)], ms: u16) {
        self.play_chord(steps, ms, None);
    }

    fn play_chord(&mut self, steps: &[(u8, u8)], ms: u16, chord: Option<u32>) {
        self.keys.arpeggio.change(Command::Play {
            steps: steps.to_vec(),
            ms,
            chord,
        });
    }

    /// One block whose callback begins `late` after its frame's own time.
    fn block(&mut self, frames: usize, late: Duration) {
        let block = Block {
            frame: self.frame,
            frames,
            rate: self.rate,
            now: self.began + length(self.frame, self.rate) + late,
        };
        let mut out = [0; 128];
        let mut ticks = Ticks::default();
        let count = self.keys.block(&block, &mut out, &mut ticks);
        let mut end = 0;
        for (part, words) in ticks.cut(&out[..count], frames) {
            assert_eq!(part.start, end, "the parts follow each other");
            assert!(part.end > part.start, "an empty part");
            end = part.end;
            let at = self.frame + part.start as u64;
            self.words.extend(words.iter().map(|&word| (at, word)));
        }
        assert_eq!(end, frames, "the parts cover the block");
        self.frame += frames as u64;
    }

    fn run(&mut self, block: usize, until: u64) {
        while self.frame < until {
            self.block(block, Duration::ZERO);
        }
    }

    /// The frame and pitch of each Note On.
    fn ons(&self) -> Vec<(u64, u8)> {
        (self.words.iter())
            .filter(|(_, word)| word >> 20 == 0x209)
            .map(|&(at, word)| (at, (word >> 8) as u8))
            .collect()
    }

    /// Every note ends on the frame the next begins, its Note Off first; returns the pitch
    /// left sounding.
    fn assert_legato(&self) -> Option<u8> {
        let mut sounding: Option<(u8, u64)> = None;
        let mut ended = None;
        for &(at, word) in &self.words {
            let pitch = (word >> 8) as u8;
            if word >> 20 == 0x209 {
                assert_eq!(sounding, None, "{pitch} overlaps at {at}");
                assert!(ended.is_none_or(|end| end == at), "silence before {at}");
                sounding = Some((pitch, at));
            } else {
                let (on, _) = sounding.take().expect("a Note Off without its Note On");
                assert_eq!(on, pitch);
                ended = Some(at);
            }
        }
        sounding.map(|(pitch, _)| pitch)
    }
}

const CHORD: [(u8, u8); 3] = [(60, 100), (64, 90), (67, 80)];

#[test]
fn notes_fall_on_the_same_frames_whatever_the_block() {
    for block in [1, 64, 480, 1024] {
        let mut s = Stream::new(48_000);
        s.play(&CHORD, 125);
        s.run(block, 48_000);
        let expected: Vec<_> = (0..)
            .map(|n| (n * 6000, CHORD[n as usize % 3].0))
            .take_while(|&(at, _)| at < s.frame)
            .collect();
        assert_eq!(s.ons(), expected, "blocks of {block}");
        assert!(s.assert_legato().is_some());
    }
}

#[test]
fn ten_thousand_notes_of_an_uneven_length_do_not_drift() {
    let mut s = Stream::new(44_100);
    s.play(&CHORD, 35);
    s.run(441, 10_000 * 44_100 * 35 / 1000);
    let ons = s.ons();
    assert!(ons.len() >= 10_000, "{}", ons.len());
    for (n, &(at, pitch)) in ons.iter().enumerate() {
        let exact = n as f64 * 35.0 * 44_100.0 / 1000.0;
        assert!((at as f64 - exact).abs() <= 1.0, "note {n} at {at}");
        assert_eq!(pitch, CHORD[n % 3].0);
    }
}

#[test]
fn a_change_takes_effect_at_the_next_note_and_keeps_the_place() {
    let mut s = Stream::new(48_000);
    s.play(&CHORD, 125);
    s.run(480, 7200);
    // The second note sounds on until the third step of the new chord.
    s.play(&[(50, 100), (53, 100), (57, 100), (62, 100)], 125);
    s.run(480, 19_200);
    // A shorter lap than the place reached begins again.
    s.play(&[(40, 100), (45, 100)], 125);
    s.run(480, 31_200);
    // Another length counts from the note it begins with.
    s.play(&[(40, 100), (45, 100)], 50);
    s.run(480, 42_000);
    let expected = [
        (0, 60),
        (6000, 64),
        (12_000, 57),
        (18_000, 62),
        (24_000, 40),
        (30_000, 45),
        (36_000, 40),
        (38_400, 45),
        (40_800, 40),
    ];
    assert_eq!(s.ons(), expected);
    assert_eq!(s.assert_legato(), Some(40));
}

#[test]
fn a_stop_releases_the_note_and_the_next_start_is_immediate() {
    for stop in [
        Command::Stop,
        Command::Play {
            steps: vec![],
            ms: 125,
            chord: None,
        },
    ] {
        let mut s = Stream::new(48_000);
        s.play(&CHORD, 125);
        s.run(480, 7200);
        s.keys.arpeggio.change(stop);
        s.run(480, 48_000);
        assert_eq!(s.words.last(), Some(&(7200, word(64, 0))));
        assert_eq!(s.words.len(), 4, "{:x?}", s.words);
        assert_eq!(s.assert_legato(), None);
        s.play(&CHORD, 125);
        s.block(480, Duration::ZERO);
        assert_eq!(s.ons().last(), Some(&(48_000, 60)));
    }
}

#[test]
fn a_stop_does_not_cut_a_key_pressed_in_the_same_block() {
    let mut s = Stream::new(48_000);
    s.play(&CHORD, 125);
    s.run(480, 480);
    s.words.clear();
    s.keys.arpeggio.change(Command::Stop);
    s.keys.words.push_back(word(60, 70));
    // Started again in that block too, the arpeggio comes after the key.
    s.play(&[(72, 100)], 125);
    s.block(480, Duration::ZERO);
    let expected = [word(60, 0), word(60, 70), word(72, 100)].map(|word| (480, word));
    assert_eq!(s.words, expected);
}

#[test]
fn several_notes_in_one_block_all_sound_in_turn() {
    let mut s = Stream::new(8_000);
    s.play(&CHORD, 30);
    // 240 frames a note.
    s.block(1024, Duration::ZERO);
    let expected = [(0, 60), (240, 64), (480, 67), (720, 60), (960, 64)];
    assert_eq!(s.ons(), expected);
    assert_eq!(s.assert_legato(), Some(64));
}

#[test]
fn notes_beyond_one_blocks_words_wait_for_the_next_block() {
    let mut s = Stream::new(1_000);
    s.play(&CHORD, 1);
    // A note per frame, more than one block has words for.
    s.block(100, Duration::ZERO);
    let fitted = s.ons().len();
    assert!(fitted < 100, "{fitted}");
    s.run(1, 400);
    let pitches: Vec<u8> = s.ons().iter().map(|&(_, pitch)| pitch).collect();
    let expected: Vec<u8> = (0..pitches.len()).map(|n| CHORD[n % 3].0).collect();
    assert_eq!(pitches, expected, "none is left out");
    assert_eq!(
        s.ons().last(),
        Some(&(s.frame - 1, *pitches.last().unwrap()))
    );
}

#[test]
fn a_note_whose_block_went_by_plays_late_and_the_next_on_time() {
    let mut s = Stream::new(48_000);
    s.play(&CHORD, 125);
    s.run(480, 5760);
    // The UI thread held the lock for the block of frame 6000.
    s.frame += 480;
    s.run(480, 12_480);
    assert_eq!(s.ons(), [(0, 60), (6240, 64), (12_000, 67)]);
}

/// The reports are the words that went out, at their frames' times.
fn assert_reported(s: &mut Stream) {
    let played = s.keys.arpeggio.played();
    assert_eq!(played.len(), s.words.len());
    for (played, &(at, sent)) in played.iter().zip(&s.words) {
        assert_eq!(word(played.pitch, played.velocity), sent);
        assert_eq!(played.at, s.began + length(at, s.rate));
    }
}

#[test]
fn the_reports_match_the_words_whatever_the_callbacks_jitter() {
    let mut s = Stream::new(48_000);
    s.play(&CHORD, 35);
    s.block(480, Duration::ZERO);
    for n in 0..200 {
        s.block(480, Duration::from_millis(n * 7 % 20));
    }
    s.keys.arpeggio.change(Command::Stop);
    s.block(480, Duration::from_millis(9));
    assert!(s.words.len() > 100);
    assert_reported(&mut s);
    assert!(s.keys.arpeggio.played().is_empty(), "handed over once");
}

#[test]
fn the_reported_times_catch_up_with_a_stream_that_stood_still() {
    let mut s = Stream::new(48_000);
    s.play(&CHORD, 125);
    s.run(480, 5760);
    let stood = Duration::from_secs(5);
    s.block(480, stood);
    let played = s.keys.arpeggio.played();
    let at = played.last().unwrap().at;
    assert_eq!(at, s.began + stood + length(6000, 48_000));
}

#[test]
fn each_reported_note_tells_the_lap_it_came_from() {
    let mut s = Stream::new(48_000);
    s.play_chord(&CHORD, 125, Some(1));
    s.run(480, 7200);
    // It waits for the next note, so the one sounding is not of it.
    s.play_chord(&CHORD[..2], 125, Some(2));
    s.run(480, 14_400);
    s.play_chord(&CHORD, 125, None);
    s.run(480, 19_200);
    let played = s.keys.arpeggio.played();
    let of = |on: bool| (played.iter()).filter(move |note| (note.velocity > 0) == on);
    let laps: Vec<_> = of(true).map(|note| (note.chord, note.steps)).collect();
    assert_eq!(laps, [(Some(1), 3), (Some(1), 3), (Some(2), 2), (None, 3)]);
    assert!(of(false).all(|note| (note.chord, note.steps) == (None, 0)));
}

#[test]
fn reports_nobody_collects_keep_the_latest() {
    let mut s = Stream::new(48_000);
    s.play(&CHORD, 1);
    s.run(480, 48_000);
    let played = s.keys.arpeggio.played();
    assert_eq!(played.len(), REPORTS);
    let last = played.last().unwrap();
    assert_eq!(word(last.pitch, last.velocity), s.words.last().unwrap().1);
}
