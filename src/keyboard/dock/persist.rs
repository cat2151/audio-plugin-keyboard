//! Keeps the layout equal to `layout-auto.toml`: written when it changed, at each poll and at
//! exit, and an edit of the file applied at the next poll. While the file does not read,
//! nothing is written, so its text stays until it is fixed.
use super::{Layout, file};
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
    /// The file in `dir`, and the layout it holds: the keyboard alone when it is absent or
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
    format!("{NAME}: {error}。直前の配置のままです")
}

/// Applies an edit of the file and writes what changed, once a `POLL`; the window draws again
/// by then without input, so an edit is applied while it is idle.
pub(super) fn follow(ctx: &egui::Context, s: &mut Session) {
    let Some(file) = s.layout_file.as_mut() else {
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
    fn move_main(&mut self, ctx: &egui::Context, rect: egui::Rect) {
        let root = egui::ViewportId::ROOT;
        ctx.send_viewport_cmd_to(root, egui::ViewportCommand::OuterPosition(rect.min));
        ctx.send_viewport_cmd_to(root, egui::ViewportCommand::InnerSize(rect.size()));
        self.seen.insert(root, rect);
        self.main_hold = MAIN_HOLD;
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
