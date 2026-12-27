//! Simple and Full: the keyboard pane with every control, or without recording, the phrase
//! loop and the containers.
use super::{Session, arpeggio, macros, phrase, play};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    /// Plays the selected container; takes, Loops and other containers are out of reach.
    #[default]
    Simple,
    Full,
}

/// The palette candidates that show each view; they have no keys and run by their id.
pub(super) const SIMPLE: &str = "simple-view";
pub(super) const FULL: &str = "full-view";

/// Shows `view`. Simple has no Stop and no phrase loop switch, so going there ends a take as
/// Stop does and stops every Loop, and the Macros sweep again with auto sweep on; Full has no
/// Macro rows, no repeat and no arpeggio, so going there stops them.
pub(super) fn set(s: &mut Session, view: View) {
    match view {
        View::Simple => {
            if s.armed() {
                play::end(s, s.clock.elapsed());
            }
            phrase::stop_all(s);
        }
        View::Full => {
            macros::stop(s);
            super::repeat::off(s);
        }
    }
    s.view = view;
    arpeggio::follow(s);
    s.effect_keys.leave();
    if view == View::Simple {
        macros::resume(s);
    }
}

/// Runs the palette candidate `id` when it is one of the views; `false` otherwise.
pub(super) fn run(s: &mut Session, id: &str) -> bool {
    let view = match id {
        SIMPLE => View::Simple,
        FULL => View::Full,
        _ => return false,
    };
    set(s, view);
    true
}
