//! The UMP words the oscilloscope tests borrowed from cat-plugin-player expect at `crate::seq`.
use crate::engine::keys::word;

/// Note On (group 0); these tests only use channel 0.
pub fn note_on(channel: u8, note: u8, velocity: u8) -> u32 {
    assert_eq!(channel, 0);
    word(note, velocity)
}

/// Note Off (group 0); these tests only use channel 0.
pub fn note_off(channel: u8, note: u8) -> u32 {
    assert_eq!(channel, 0);
    word(note, 0)
}
