//! The list a layout is chosen from, in a window of its own: ↑↓ show the selected layout in
//! every window at once, Enter keeps it, Esc and the window's close button bring back the
//! layout the list opened with. Meanwhile the panes take no input and nothing is written.
//! Below the layout it opened with come either the presets, or the default one and the kept
//! layouts, the pinned ones first and each group newest first; F2 names the selected one.
use super::{Layout, layout_history};
use crate::i18n::t;
use crate::keyboard::{Session, owner, window};
use eframe::egui;
use layout_history::Entry;
use preset::Preset;
use std::path::Path;

pub(in crate::keyboard) mod preset;
mod switch;
mod view;

use switch::{copy, initial, restored, switch};

/// The palette's candidate that opens the list of the kept layouts.
pub(in crate::keyboard) const ID: &str = "layout-history";
/// The palette's candidate that opens the list of the presets.
pub(in crate::keyboard) const PRESET_ID: &str = "layout-presets";

/// The catalog keys of the list's words.
const TITLE: &str = "help_layout_history";
const PRESET_TITLE: &str = "picker_preset_title";
const ORIGINAL: &str = "picker_original";
const INITIAL: &str = "picker_initial";
const EDIT_NAME: &str = "help_rename";
const PIN: &str = "help_pin";
const UNPIN: &str = "picker_unpin";
const NAME_HINT: &str = "picker_name_hint";
const SAVE_NAME: &str = "picker_save";
const CANCEL_NAME: &str = "picker_cancel";
const NO_FILE: &str = "picker_no_file";

const ORIGINAL_ROW: usize = 0;
const INITIAL_ROW: usize = 1;
/// The row of the first kept layout.
const FIRST_ENTRY: usize = INITIAL_ROW + 1;

/// The list, while it is open.
#[derive(Default)]
pub(in crate::keyboard) struct Picker(Option<Browse>);

struct Browse {
    original: Layout,
    /// Listed instead of the default layout and the kept ones; `entries` is then empty.
    presets: Option<Vec<Preset>>,
    /// The kept layouts in the order listed.
    entries: Vec<Entry>,
    /// The kept layout that holds `original`.
    original_timestamp: Option<String>,
    selected: usize,
    /// The selected row's layout is on screen; a kept layout that does not read is not.
    preview_valid: bool,
    error: Option<String>,
    name_edit: Option<NameEdit>,
    /// The main window owns the list's native window.
    owned: bool,
}

struct NameEdit {
    draft: String,
    /// The time the named layout was kept; absent for one not kept yet.
    timestamp: Option<String>,
    focus: bool,
}

enum Action {
    Browse(Input),
    TogglePin(usize),
    EditName,
    SaveName,
    CancelName,
    Close,
    None,
}

struct Input {
    selected: usize,
    confirm: bool,
    cancel: bool,
}

impl Picker {
    pub(in crate::keyboard) fn active(&self) -> bool {
        self.0.is_some()
    }
}

#[cfg(test)]
impl Picker {
    fn browse(&self) -> &Browse {
        self.0.as_ref().expect("the list is open")
    }

    /// The name and the pin of each kept layout, in the order listed.
    pub(in crate::keyboard) fn listed(&self) -> Vec<(Option<String>, bool)> {
        (self.browse().entries.iter())
            .map(|entry| (entry.name().map(str::to_owned), entry.pinned()))
            .collect()
    }

    pub(in crate::keyboard) fn editing(&self) -> bool {
        self.browse().name_edit.is_some()
    }

    pub(in crate::keyboard) fn error(&self) -> Option<&str> {
        self.browse().error.as_deref()
    }

    pub(in crate::keyboard) fn original_name(&self) -> Option<&str> {
        self.browse().original_name()
    }

    pub(in crate::keyboard) fn selected_name(&self) -> Option<&str> {
        self.browse().selected_name()
    }

    /// The title of the list's window.
    pub(in crate::keyboard) fn title(&self) -> &'static str {
        self.browse().title()
    }
}

/// Runs the palette's candidate `id` when it is one of the lists'.
pub(in crate::keyboard) fn run(s: &mut Session, id: &str) -> bool {
    let opened = match id {
        ID => open(s, None),
        PRESET_ID => preset::load().and_then(|presets| open(s, Some(presets))),
        _ => return false,
    };
    if let Err(error) = opened {
        s.fail(error);
    }
    true
}

/// The palette lists the lists' candidates: the layout file reads and no list is open.
pub(in crate::keyboard) fn can_open(s: &Session) -> bool {
    let file = s.layout_file.as_ref();
    file.is_some_and(|file| file.error.is_empty()) && !s.picker.active()
}

/// Opens the list of `presets`, or of the kept layouts without them, over the layout on
/// screen; the layout file, and the kept layouts when listed, must read.
pub(in crate::keyboard) fn open(
    s: &mut Session,
    presets: Option<Vec<Preset>>,
) -> Result<(), String> {
    let file = s.layout_file.as_ref().ok_or(t(NO_FILE))?;
    if !file.error.is_empty() {
        return Err(file.error.clone());
    }
    let listed = presets.is_none();
    let mut browse = Browse {
        original: copy(&s.dock),
        presets,
        entries: vec![],
        original_timestamp: None,
        selected: ORIGINAL_ROW,
        preview_valid: true,
        error: None,
        name_edit: None,
        owned: false,
    };
    if listed {
        browse.set_entries(layout_history::entries(&file.history_dir())?);
    }
    s.picker.0 = Some(browse);
    Ok(())
}

/// Closes the list and brings back the layout it opened with; `ctx` moves the main window back
/// too, which at exit is not needed.
pub(in crate::keyboard) fn cancel(s: &mut Session, ctx: Option<&egui::Context>) {
    if let Some(browse) = s.picker.0.take()
        && browse.selected != ORIGINAL_ROW
    {
        switch(s, ctx, restored(&browse.original));
    }
}

/// Draws the list and does what it was asked; before the panes are drawn, so they show the
/// layout selected on this frame.
pub(in crate::keyboard) fn show(ctx: &egui::Context, s: &mut Session) {
    let Some(browse) = &mut s.picker.0 else {
        return;
    };
    let title = browse.title();
    let viewport = egui::ViewportId::from_hash_of(title);
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([350.0, 360.0]);
    let (action, native) = ctx.show_viewport_immediate(viewport, builder, |ui, class| {
        let native = class != egui::ViewportClass::EmbeddedWindow;
        let action = if native {
            egui::CentralPanel::default()
                .show(ui, |ui| browse.list(ui, native))
                .inner
        } else {
            egui::Modal::new(viewport.0)
                .show(ui.ctx(), |ui| browse.list(ui, native))
                .inner
        };
        (action, native)
    });
    if native && !browse.owned {
        browse.owned = owner::adopt(window::TITLE, title);
    }
    match action {
        Action::Close => cancel(s, Some(ctx)),
        Action::Browse(input) if input.cancel => cancel(s, Some(ctx)),
        Action::Browse(input) => {
            if input.selected != browse.selected {
                preview(s, ctx, input.selected);
            }
            if input.confirm {
                confirm(s);
            }
        }
        Action::TogglePin(index) => toggle_pin(s, ctx, index),
        Action::EditName => browse.edit_name(),
        Action::SaveName => save_name(s, ctx),
        Action::CancelName => {
            browse.name_edit = None;
            browse.error = None;
        }
        Action::None => {}
    }
}

/// Keeps the layout on screen, and the one the list opened with in the history; the list stays
/// open with the error when either is not written, or when the selected layout does not read.
fn confirm(s: &mut Session) {
    let Some(browse) = &mut s.picker.0 else {
        return;
    };
    if browse.selected == ORIGINAL_ROW {
        s.picker.0 = None;
        return;
    }
    if !browse.preview_valid {
        return;
    }
    let result = match &mut s.layout_file {
        Some(file) => file.confirm(&browse.original, &s.dock),
        None => Err(t(NO_FILE).into()),
    };
    match result {
        Ok(()) => s.picker.0 = None,
        Err(error) => browse.error = Some(error),
    }
}

/// Shows the layout of row `index`; a kept layout that does not read leaves the screen as it
/// was, with its error.
fn preview(s: &mut Session, ctx: &egui::Context, index: usize) {
    let Some(browse) = &mut s.picker.0 else {
        return;
    };
    browse.selected = index;
    let read = match (index, &browse.presets) {
        (ORIGINAL_ROW, _) => Ok(restored(&browse.original)),
        (_, Some(presets)) => presets[index - ORIGINAL_ROW - 1].read(),
        (INITIAL_ROW, None) => Ok(initial()),
        (_, None) => browse.entry_layout(index - FIRST_ENTRY),
    };
    browse.preview_valid = read.is_ok();
    match read {
        Ok(next) => {
            browse.error = None;
            switch(s, Some(ctx), next);
        }
        Err(error) => browse.error = Some(error),
    }
}

/// Names the selected layout as the edit asks; the layout the list opened with is kept with
/// the name.
fn save_name(s: &mut Session, ctx: &egui::Context) {
    let (Some(browse), Some(file)) = (&mut s.picker.0, &s.layout_file) else {
        return;
    };
    let Some(edit) = &browse.name_edit else {
        return;
    };
    let name = edit.draft.trim();
    if name == browse.selected_name().unwrap_or_default() {
        browse.name_edit = None;
        return;
    }
    let directory = file.history_dir();
    let named = match browse.selected.checked_sub(FIRST_ENTRY) {
        Some(index) => layout_history::rename(&directory, &browse.entries[index], name),
        None => layout_history::name_layout(&directory, &browse.original, name),
    };
    match named.and_then(|()| browse.reload(&directory)) {
        Ok(gone) => {
            browse.name_edit = None;
            browse.error = None;
            if gone {
                preview(s, ctx, ORIGINAL_ROW);
            }
        }
        Err(error) => browse.error = Some(error),
    }
}

/// Pins the kept layout of entry `index`, or takes its pin away.
fn toggle_pin(s: &mut Session, ctx: &egui::Context, index: usize) {
    let (Some(browse), Some(file)) = (&mut s.picker.0, &s.layout_file) else {
        return;
    };
    let directory = file.history_dir();
    let entry = &browse.entries[index];
    let pinned = layout_history::set_pinned(&directory, entry, !entry.pinned());
    match pinned.and_then(|()| browse.reload(&directory)) {
        Ok(gone) => {
            if browse.preview_valid {
                browse.error = None;
            }
            if gone {
                preview(s, ctx, ORIGINAL_ROW);
            }
        }
        Err(error) => browse.error = Some(error),
    }
}

impl Browse {
    fn title(&self) -> &'static str {
        match self.presets {
            Some(_) => t(PRESET_TITLE),
            None => t(TITLE),
        }
    }

    /// Lists `entries` (newest first), the pinned ones first.
    fn set_entries(&mut self, mut entries: Vec<Entry>) {
        self.original_timestamp = layout_history::original_entry(&entries, &self.original)
            .map(|entry| entry.timestamp.clone());
        entries.sort_by_key(|entry| !entry.pinned());
        self.entries = entries;
    }

    /// Reads the kept layouts again, the same one selected; true when it is gone.
    fn reload(&mut self, directory: &Path) -> Result<bool, String> {
        let entries = layout_history::entries(directory)?;
        let selected = (self.selected.checked_sub(FIRST_ENTRY))
            .map(|index| self.entries[index].timestamp.clone());
        self.set_entries(entries);
        let Some(timestamp) = selected else {
            return Ok(false);
        };
        match (self.entries.iter()).position(|entry| entry.timestamp == timestamp) {
            Some(index) => {
                self.selected = index + FIRST_ENTRY;
                Ok(false)
            }
            None => Ok(true),
        }
    }

    fn entry_layout(&self, index: usize) -> Result<Layout, String> {
        let entry = &self.entries[index];
        (entry.snapshot.as_ref())
            .map_err(Clone::clone)
            .and_then(|snapshot| snapshot.layout())
            .map_err(|error| format!("{}: {error}", entry.timestamp))
    }

    fn original_entry(&self) -> Option<&Entry> {
        let timestamp = self.original_timestamp.as_deref()?;
        self.entries
            .iter()
            .find(|entry| entry.timestamp == timestamp)
    }

    fn original_name(&self) -> Option<&str> {
        self.original_entry()?.name()
    }

    fn selected_entry(&self) -> Option<&Entry> {
        match self.selected.checked_sub(FIRST_ENTRY) {
            Some(index) => self.entries.get(index),
            None if self.selected == ORIGINAL_ROW => self.original_entry(),
            None => None,
        }
    }

    fn selected_name(&self) -> Option<&str> {
        self.selected_entry()?.name()
    }

    /// The layout on the selected row can be named: the one the list opened with, or a kept
    /// one that reads.
    fn can_name(&self) -> bool {
        match self.selected.checked_sub(FIRST_ENTRY) {
            Some(index) => self.entries[index].snapshot.is_ok(),
            None => self.selected == ORIGINAL_ROW,
        }
    }

    fn edit_name(&mut self) {
        self.name_edit = Some(NameEdit {
            draft: self.selected_name().unwrap_or_default().to_owned(),
            timestamp: self.selected_entry().map(|entry| entry.timestamp.clone()),
            focus: true,
        });
        self.error = None;
    }
}
