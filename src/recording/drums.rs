//! The four lanes of a drum container, as General MIDI pitches.

pub const NOTES: [u8; 4] = [36, 38, 42, 39];
pub const NAMES: [&str; 4] = ["Kick", "Snare", "Hi-Hat", "Percussion"];
/// The pitch each row's instrument plays, whatever the row's note (the editor's default output).
pub const OUTPUT: u8 = 60;
