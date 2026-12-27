//! Keeps the layout equal to `layout-auto.toml`: written when it changed, at each poll and at
//! exit, and an edit of the file applied at the next poll. While the file does not read,
//! nothing is written, so its text stays until it is fixed.
use super::{Layout, file, layout_history};
use crate::i18n::{render, t};
use crate::keyboard::{Session, history_window};
use crate::workspace;
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(in crate::keyboard) const NAME: &str = "layout-auto.toml";
const POLL: Duration = Duration::from_millis(500);
/// Frames after the main window was asked to move in which it may not have moved yet.
const MAIN_HOLD: u8 = 10;

pub(in crate::keyboard) struct LayoutFile {
    path: PathBuf,
    /// The file's text as last read or written.
    text: Option<String>,
    last: Instant,
    /// Why the file's text is not the layout; empty when it is.
    pub(in crate::keyboard) error: String,
}

impl LayoutFile {
    /// The file in `dir`, and the layout it holds: the default one when it is absent or
    /// does not read.
    pub(in crate::keyboard) fn open(dir: &Path) -> (Self, Layout) {
        let mut file = Self {
            path: dir.join(NAME),
            text: None,
            last: Instant::now(),
            error: String::new(),
        };
        let layout = file.read().unwrap_or_default();
        (file, layout)
    }

    /// Lets the next frame poll without waiting.
    #[cfg(test)]
    pub(in crate::keyboard) fn due(&mut self) {
        self.last = Instant::now().checked_sub(POLL).unwrap_or(self.last);
    }

    /// Writes the layout unless the file does not read.
    pub(in crate::keyboard) fn save(&mut self, layout: &Layout) {
        if !self.error.is_empty() {
            return;
        }
        let text = file::write(layout);
        if self.text.as_ref() != Some(&text) {
            match workspace::replace(&self.path, text.as_bytes()) {
                Ok(()) => self.text = Some(text),
                Err(error) => self.error = message(error),
            }
        }
    }

    /// Where the layouts are kept to be chosen again.
    pub(in crate::keyboard) fn history_dir(&self) -> PathBuf {
        self.path.with_file_name(layout_history::DIRECTORY)
    }

    /// Keeps `layout` in the history before it is replaced; not while the file does not read.
    pub(super) fn archive(&self, layout: &Layout) -> Result<(), String> {
        self.check()?;
        layout_history::save(&self.history_dir(), layout)
    }

    /// Writes `layout`, chosen in the list now, after keeping `original`, the one it
    /// replaces; neither when the file was edited since it was last read or written.
    pub(in crate::keyboard) fn confirm(
        &mut self,
        original: &Layout,
        layout: &Layout,
    ) -> Result<(), String> {
        self.archive(original)?;
        match std::fs::read_to_string(&self.path) {
            Ok(current) if self.text.as_ref() != Some(&current) => {
                return Err(t("layout_changed").into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", self.path.display())),
        }
        self.save(layout);
        self.check()
    }

    /// Keeps the layout in the history and writes it, at exit.
    pub(in crate::keyboard) fn finish(&mut self, layout: &Layout) -> Result<(), String> {
        if !self.error.is_empty() {
            return Ok(());
        }
        let archived = self.archive(layout);
        self.save(layout);
        archived
    }

    fn check(&self) -> Result<(), String> {
        match self.error.is_empty() {
            true => Ok(()),
            false => Err(self.error.clone()),
        }
    }

    /// The file's layout when its text changed since it was last read or written.
    fn read(&mut self) -> Option<Layout> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                self.error = message(error.to_string());
                return None;
            }
        };
        if self.text.as_ref() == Some(&text) {
            return None;
        }
        let read = file::read(&text);
        self.text = Some(text);
        match read {
            Ok(layout) => {
                self.error.clear();
                Some(layout)
            }
            Err(error) => {
                self.error = message(error);
                None
            }
        }
    }
}

fn message(error: String) -> String {
    render("layout_kept", &[("file", NAME.into()), ("error", error)])
}

/// Applies an edit of the file and writes what changed, once a `POLL`; the window draws again
/// by then without input, so an edit is applied while it is idle.
pub(super) fn follow(ctx: &egui::Context, s: &mut Session) {
    // A layout the list shows is not kept, nor replaced by an edit of the file.
    let Some(file) = s.layout_file.as_mut().filter(|_| !s.picker.active()) else {
        return;
    };
    let elapsed = file.last.elapsed();
    if elapsed < POLL {
        ctx.request_repaint_after(POLL - elapsed);
        return;
    }
    file.last = Instant::now();
    ctx.request_repaint_after(POLL);
    if let Some(read) = file.read() {
        // Drawn now, not at the next poll: the frame that read it has drawn the old layout.
        ctx.request_repaint();
        s.dock = read;
        if let Some(main) = s.dock.main {
            s.dock.move_main(ctx, main);
        }
        history_window::follow(s);
    }
    if let Some(file) = s.layout_file.as_mut() {
        file.save(&s.dock);
    }
}

impl Layout {
    /// The text the file gets.
    #[cfg(test)]
    pub(in crate::keyboard) fn text(&self) -> String {
        file::write(self)
    }

    /// Asks the main window to be at `rect`: outer position, inner size.
    pub(super) fn move_main(&mut self, ctx: &egui::Context, rect: egui::Rect) {
        let root = egui::ViewportId::ROOT;
        ctx.send_viewport_cmd_to(root, egui::ViewportCommand::OuterPosition(rect.min));
        ctx.send_viewport_cmd_to(root, egui::ViewportCommand::InnerSize(rect.size()));
        self.seen.insert(root, rect);
        self.main_hold = MAIN_HOLD;
    }

    /// The main window as `see_main` finds a native one at `rect`.
    #[cfg(test)]
    pub(in crate::keyboard) fn see_main_at(&mut self, rect: egui::Rect) {
        self.seen.insert(egui::ViewportId::ROOT, rect);
    }

    /// Remembers where the main window is, in the terms of `seen`.
    pub(super) fn see_main(&mut self, ctx: &egui::Context) {
        if self.main_hold > 0 {
            self.main_hold -= 1;
            return;
        }
        let viewport = ctx.input(|i| i.viewport().clone());
        if let (Some(outer), Some(inner)) = (viewport.outer_rect, viewport.inner_rect) {
            let rect = egui::Rect::from_min_size(outer.min, inner.size());
            self.seen.insert(egui::ViewportId::ROOT, rect);
        }
    }
}
