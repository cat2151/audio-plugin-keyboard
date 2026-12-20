//! A lane's chains: one instrument, or the drum container's four rows, each row's chain
//! playing only its row's note.
use crate::recording::drums::{NOTES, OUTPUT};

/// Chains one lane sums: a drum container's rows.
pub const LAYERS: usize = NOTES.len();

/// Writes into `out` the words of `words` that the chain of drum row `row` plays: its row's
/// notes at the row's output pitch, and every word that is not a note; returns how many.
pub fn route(words: &[u32], row: usize, out: &mut [u32]) -> usize {
    let mut count = 0;
    for &word in words {
        if count == out.len() {
            break;
        }
        let routed = match (word >> 20) & 0xf {
            // Note Off, Note On, polyphonic pressure.
            0x8..=0xa => ((word >> 8) & 0x7f == u32::from(NOTES[row]))
                .then_some(word & !0x7f00 | u32::from(OUTPUT) << 8),
            _ => Some(word),
        };
        if let Some(routed) = routed {
            out[count] = routed;
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::keys::word;

    #[test]
    fn a_rows_chain_hears_its_note_at_its_output_pitch_and_every_controller() {
        let cc1 = 0x20B0_0140;
        let words = [word(36, 90), cc1, word(42, 80), word(36, 0)];
        let mut out = [0u32; 8];
        let n = route(&words, 0, &mut out);
        assert_eq!(out[..n], [word(60, 90), cc1, word(60, 0)]);
        let n = route(&words, 2, &mut out);
        assert_eq!(out[..n], [cc1, word(60, 80)]);
        let n = route(&words, 1, &mut out);
        assert_eq!(out[..n], [cc1]);
    }
}
