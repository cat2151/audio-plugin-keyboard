//! The history pane: what was played, by day and newest first, with the pinned entries above
//! in their own order. A row is auditioned, pinned, moved among the pins, or becomes the
//! selected container's Loop.
use super::{
    DIVISION, Sent, Session,
    dock::{self, Pane},
    phrase,
    play::{matches, window_key},
};
use crate::{
    history::{self, Entry, Kind, Pin},
    recording,
    smf::model::Event,
};
use eframe::egui::{self, Key, Modifiers};
use std::path::Path;

mod pins;
mod playback;
mod rows;

use pins::{move_pin, pin};
use playback::{Playing, audition, stop};
pub(super) use playback::{advance, auditioning, title};

pub(super) const TITLE: &str = "History";

/// One entry of a day file.
pub(super) struct Row {
    pub(super) date: String,
    pub(super) number: u64,
    pub(super) entry: Entry,
}

impl Row {
    fn pin(&self) -> Pin {
        Pin {
            date: self.date.clone(),
            number: self.number,
        }
    }
}

/// The open history pane.
#[derive(Default)]
pub(super) struct Browser {
    /// Every entry, in the order it was played.
    rows: Vec<Row>,
    /// In the order the Pinned section shows them.
    pins: Vec<Pin>,
    /// Only the entries played on the container of this name.
    container: Option<String>,
    /// Indices into `rows` as listed: the pinned ones first, then the others newest first.
    shown: Vec<usize>,
    /// How many of `shown` are pinned.
    pinned: usize,
    /// Index into `shown`.
    selected: usize,
    /// Scroll the selected row into view on the next draw.
    reveal: bool,
    playing: Option<Playing>,
}

/// Reads every day file and the pins; a file that cannot be read is left out and reported.
fn read(dir: &Path) -> (Vec<Row>, Vec<Pin>, Option<String>) {
    crate::startup::mark(crate::startup::Stage::HistoryRead);
    let mut error = None;
    let mut rows = vec![];
    match history::days(dir) {
        Ok(days) => {
            for date in days {
                match history::read(&history::day_path(dir, &date)) {
                    Ok(entries) => rows.extend(entries.into_iter().map(|(number, entry)| Row {
                        date: date.clone(),
                        number,
                        entry,
                    })),
                    Err(e) => error = Some(e),
                }
            }
        }
        Err(e) => error = Some(e),
    }
    let pins = history::read_pins(&history::pins_path(dir)).unwrap_or_else(|e| {
        error = Some(e);
        vec![]
    });
    (rows, pins, error)
}

/// Lists the rows the filter lets through, keeping the selected row selected.
fn refresh(b: &mut Browser) {
    let kept = b.shown.get(b.selected).copied();
    let passes = |r: &Row| b.container.as_ref().is_none_or(|c| r.entry.container == *c);
    let pinned: Vec<usize> = b
        .pins
        .iter()
        .filter_map(|p| {
            b.rows
                .iter()
                .position(|r| r.date == p.date && r.number == p.number)
        })
        .filter(|&i| passes(&b.rows[i]))
        .collect();
    let others: Vec<usize> = (0..b.rows.len())
        .rev()
        .filter(|&i| passes(&b.rows[i]) && !pinned.contains(&i))
        .collect();
    b.pinned = pinned.len();
    b.shown = pinned.into_iter().chain(others).collect();
    b.selected = kept
        .and_then(|k| b.shown.iter().position(|&i| i == k))
        .unwrap_or(0);
}

/// Reads the history when its pane appears, and stops the audition when it goes.
pub(super) fn follow(s: &mut Session) {
    match (s.dock.has(Pane::History), s.history.is_some()) {
        (true, false) => read_all(s),
        (false, true) => {
            stop(s);
            s.history = None;
        }
        _ => {}
    }
}

/// Lists every entry, the newest selected.
fn read_all(s: &mut Session) {
    let (rows, pins, error) = match &s.history_dir {
        Some(dir) => read(dir),
        None => (vec![], vec![], None),
    };
    if error.is_some() {
        s.error = error;
    }
    let mut b = Browser {
        rows,
        pins,
        ..Browser::default()
    };
    refresh(&mut b);
    s.history = Some(b);
}

/// The selected row is one of the pins, which Ctrl+↑↓ reorder.
pub(super) fn pinned_selected(s: &Session) -> bool {
    s.history.as_ref().is_some_and(|b| b.selected < b.pinned)
}

/// The selected row as `(date, number)`, while the pane is open and lists one.
pub(super) fn selected_row(s: &Session) -> Option<(&str, u64)> {
    let b = s.history.as_ref()?;
    let row = &b.rows[*b.shown.get(b.selected)?];
    Some((&row.date, row.number))
}

/// Closes the pane, stopping the audition.
fn close(s: &mut Session) {
    dock::close(s, Pane::History);
}

/// Lists an entry the app has just added to `date`'s file, selecting it when it is a take.
pub(super) fn kept(s: &mut Session, date: String, number: u64, entry: Entry, pinned: bool) {
    let Some(b) = s.history.as_mut() else {
        return;
    };
    let take = entry.kind == Kind::Take;
    let row = Row {
        date,
        number,
        entry,
    };
    if pinned {
        b.pins.push(row.pin());
    }
    // In played order; a row of today goes last.
    let at = b
        .rows
        .partition_point(|r| (&r.date, r.number) < (&row.date, row.number));
    b.rows.insert(at, row);
    let moved = |i: &mut usize| *i += usize::from(*i >= at);
    b.shown.iter_mut().for_each(moved);
    if let Some(p) = b.playing.as_mut() {
        moved(&mut p.row);
    }
    refresh(b);
    if take && let Some(k) = b.shown.iter().position(|&i| i == at) {
        b.selected = k;
        b.reveal = true;
    }
}

/// The first measure of `events`: notes started in it, cut at its end, and its CC1.
fn first_measure(events: &[Event]) -> Vec<Event> {
    let measure = u64::from(DIVISION) * 4;
    let off = |tick, pitch| Event {
        tick,
        delta: 0,
        status: 0x80,
        meta_type: 0,
        data: vec![pitch, 0],
    };
    let mut on = [false; 128];
    let mut kept = vec![];
    for e in events {
        let pitch = e.data[0] & 0x7f;
        if recording::note_on(e) {
            if e.tick < measure {
                on[usize::from(pitch)] = true;
                kept.push(e.clone());
            }
        } else if recording::note_off(e) {
            if std::mem::take(&mut on[usize::from(pitch)]) {
                kept.push(off(e.tick.min(measure), pitch));
            }
        } else if e.tick < measure {
            kept.push(e.clone());
        }
    }
    kept.extend(
        (0..128u8)
            .filter(|&p| on[usize::from(p)])
            .map(|p| off(measure, p)),
    );
    kept
}

fn select(s: &mut Session, index: usize) {
    let Some(b) = s.history.as_mut() else {
        return;
    };
    if index >= b.shown.len() || index == b.selected {
        return;
    }
    b.selected = index;
    b.reveal = true;
    // Browsing while listening moves the listening along.
    if auditioning(s) {
        audition(s);
    }
}

fn listen(s: &mut Session, index: usize) {
    if let Some(b) = s.history.as_mut().filter(|b| index < b.shown.len()) {
        b.selected = index;
        audition(s);
    }
}

/// The selected row's first measure becomes the selected container's Loop.
fn to_loop(s: &mut Session) {
    let Some(events) = s
        .history
        .as_ref()
        .and_then(|b| b.shown.get(b.selected).map(|&i| &b.rows[i].entry.events))
        .map(|events| first_measure(events))
    else {
        return;
    };
    stop(s);
    phrase::adopt(s, events);
}

fn filter(s: &mut Session, container: Option<String>) {
    let Some(b) = s.history.as_mut() else {
        return;
    };
    if b.container == container {
        return;
    }
    b.container = container;
    refresh(b);
    stop(s);
}

/// Keys of the focused history pane, unless its container filter has them.
pub(super) fn keys(ctx: &egui::Context, s: &mut Session, events: &[egui::Event]) {
    if !rows::owns_keys(ctx) {
        list_keys(s, events);
    }
}

/// The list's keys; the keyboard's window keys work here too.
fn list_keys(s: &mut Session, events: &[egui::Event]) {
    for event in events {
        let &egui::Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } = event
        else {
            continue;
        };
        let Some(selected) = s.history.as_ref().map(|b| b.selected) else {
            return;
        };
        let plain = matches(modifiers, Modifiers::NONE);
        let ctrl = matches(modifiers, Modifiers::CTRL);
        match key {
            Key::ArrowUp if plain => select(s, selected.saturating_sub(1)),
            Key::ArrowDown if plain => select(s, selected + 1),
            Key::ArrowUp | Key::ArrowDown if ctrl => move_pin(s, key == Key::ArrowUp),
            _ if repeat => continue,
            Key::Escape if plain => close(s),
            Key::Space if plain => {
                if auditioning(s) {
                    stop(s);
                } else {
                    audition(s);
                }
            }
            Key::Enter if plain => to_loop(s),
            Key::P if plain => pin(s),
            _ => {
                // Sets `handled` itself.
                window_key(s, key, modifiers);
                continue;
            }
        }
        s.handled = true;
    }
}

/// What a click in the list does.
fn clicked(s: &mut Session, click: Option<rows::Click>) {
    match click {
        Some(rows::Click::Filter(container)) => filter(s, container),
        Some(rows::Click::Loop(i)) => {
            if let Some(b) = s.history.as_mut() {
                b.selected = i;
            }
            to_loop(s);
        }
        Some(rows::Click::Listen(i)) => listen(s, i),
        None => {}
    }
}

/// The list, drawn into the pane.
pub(super) fn pane(ui: &mut egui::Ui, s: &mut Session) {
    let click = rows::list(ui, s);
    clicked(s, click);
}

/// The pane's keys and list drawn into `ui` on their own.
#[cfg(test)]
pub(super) fn test_ui(ui: &mut egui::Ui, s: &mut Session) {
    let ctx = ui.ctx().clone();
    keys(&ctx, s, &ctx.input(|i| i.events.clone()));
    egui::CentralPanel::default().show(ui, |ui| pane(ui, s));
}

/// The listed rows as `(date, number, pinned)`, the selected index, and whether one plays.
#[cfg(test)]
pub(super) type Listed = (Vec<(String, u64, bool)>, usize, bool);

#[cfg(test)]
pub(super) fn listed(s: &Session) -> Option<Listed> {
    let b = s.history.as_ref()?;
    let rows = b.shown.iter().enumerate();
    let rows = rows.map(|(k, &i)| (b.rows[i].date.clone(), b.rows[i].number, k < b.pinned));
    Some((rows.collect(), b.selected, b.playing.is_some()))
}
