//! What a recording session plays and how long a take lasts.
use super::{Modulation, Velocity};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    Free,
    /// Each lap of `measures` 4/4 bars becomes its own take.
    Loop {
        measures: u16,
    },
}

/// Every mode but `Letters` plays the four keyboard rows `z`, `a`, `q`, `1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Note,
    /// Consecutive semitones across all four rows of a kit keyboard.
    Chromatic,
    /// Every row plays root position, each row one octave above the previous.
    Triad,
    Seventh,
    /// Rows play root position, then the first, second and third inversion.
    TriadInversions,
    SeventhInversions,
    /// The keys `c d e f g a b` play the white notes of the note base octave.
    Letters,
}

impl Mode {
    pub const ALL: [Self; 6] = [
        Self::Note,
        Self::Triad,
        Self::Seventh,
        Self::TriadInversions,
        Self::SeventhInversions,
        Self::Letters,
    ];
    /// What a drum container plays: one lane per row or per letter.
    pub const DRUMS: [Self; 2] = [Self::Note, Self::Letters];
    pub const KIT: [Self; 2] = [Self::Note, Self::Chromatic];
    /// Notes each chord pad stacks; `None` plays single notes.
    pub fn chord_notes(self) -> Option<usize> {
        match self {
            Self::Note | Self::Chromatic | Self::Letters => None,
            Self::Triad | Self::TriadInversions => Some(3),
            Self::Seventh | Self::SeventhInversions => Some(4),
        }
    }
    pub fn inversions(self) -> bool {
        matches!(self, Self::TriadInversions | Self::SeventhInversions)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scale {
    MajorPentatonic,
    MinorPentatonic,
}

impl Scale {
    /// Semitones above the tonic of each pad degree.
    pub fn steps(self) -> &'static [u8] {
        match self {
            Self::MajorPentatonic => &[0, 2, 4, 7, 9],
            Self::MinorPentatonic => &[0, 3, 5, 7, 10],
        }
    }
    /// Parent scale whose degrees chord mode stacks in thirds.
    pub fn diatonic(self) -> &'static [u8] {
        match self {
            Self::MajorPentatonic => &[0, 2, 4, 5, 7, 9, 11],
            Self::MinorPentatonic => &[0, 2, 3, 5, 7, 8, 10],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    /// Pitch class 0..12.
    pub tonic: u8,
    pub scale: Scale,
}

impl Default for Key {
    /// C major.
    fn default() -> Self {
        Self {
            tonic: 0,
            scale: Scale::MajorPentatonic,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub range: Range,
    /// Microseconds per quarter note, as in an SMF tempo event.
    pub tempo: u32,
    pub mode: Mode,
    key: Key,
    /// Pitch of `z` in note mode, and the octave of the letters.
    pub note_base: u8,
    /// Root of the `z` chord in chord mode.
    pub chord_base: u8,
    /// Pads play the drum lanes; follows the container, never chosen.
    pub drums: bool,
    pub velocity: Velocity,
    pub modulation: Modulation,
    /// Takes and phrase loops start and end their notes on sixteenths.
    pub quantize: bool,
    /// Chord pads also play the chords that hold a tritone.
    #[serde(default)]
    pub tritones: bool,
}

/// What the pads of one container play, kept per container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voicing {
    pub mode: Mode,
    pub note_base: u8,
    pub chord_base: u8,
    #[serde(default)]
    pub tritones: bool,
}

impl Settings {
    pub fn voicing(&self) -> Voicing {
        Voicing {
            mode: self.mode,
            note_base: self.note_base,
            chord_base: self.chord_base,
            tritones: self.tritones,
        }
    }
    pub fn set_voicing(&mut self, v: Voicing) {
        (self.mode, self.note_base, self.chord_base) = (v.mode, v.note_base, v.chord_base);
        self.tritones = v.tritones;
    }
    /// Bases start on the tonic of octave 4 (notes) and octave 3 (chords).
    pub fn new(key: Key, tempo: u32) -> Self {
        let tonic = key.tonic % 12;
        Self {
            range: Range::Free,
            tempo,
            mode: Mode::Note,
            key: Key { tonic, ..key },
            drums: false,
            note_base: 60 + tonic,
            chord_base: 48 + tonic,
            velocity: Velocity::Range80To127,
            modulation: Modulation::Sweep,
            quantize: false,
            tritones: false,
        }
    }
    /// Semitones above the tonic of each chord pad's root. Without tritones the root of the
    /// diminished triad has no pad.
    pub fn chord_roots(&self) -> Vec<u8> {
        let scale = self.key.scale.diatonic();
        let fifth = |i: usize| (scale[(i + 4) % scale.len()] + 12 - scale[i]) % 12;
        (0..scale.len())
            .filter(|&i| self.tritones || fifth(i) != 6)
            .map(|i| scale[i])
            .collect()
    }
    pub fn key(&self) -> Key {
        self.key
    }
    /// Both bases move to the new tonic within their own octave.
    pub fn set_key(&mut self, key: Key) {
        let tonic = key.tonic % 12;
        self.key = Key { tonic, ..key };
        self.note_base = on_tonic(self.note_base, tonic);
        self.chord_base = on_tonic(self.chord_base, tonic);
    }
}

fn on_tonic(base: u8, tonic: u8) -> u8 {
    let pitch = base / 12 * 12 + tonic;
    if pitch > 127 { pitch - 12 } else { pitch }
}
