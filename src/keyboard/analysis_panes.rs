//! The oscilloscope, Lissajous and spectrum panes: cat-plugin-player's panels over what the
//! analysis of the output last showed, drawn again while one is open.
use super::{Session, dock::Pane};
use crate::{lissajous, scope, scope::Scope, spectrum};
use eframe::egui;
use std::{sync::Arc, time::Duration};

/// How soon an open pane is drawn again, as in cat-plugin-player.
const REDRAW: Duration = Duration::from_millis(50);
/// How soon the oscilloscope is drawn again while it has a waveform, as in cat-plugin-player.
const SCOPE_REDRAW: Duration = Duration::from_micros(16_667);
/// The correlation bar under the Lissajous plot.
const CORRELATION: f32 = 28.0;
/// The panes that read the analysis.
const PANES: [Pane; 3] = [Pane::Oscilloscope, Pane::Lissajous, Pane::Spectrum];
pub(super) const OSCILLOSCOPE: egui::Vec2 = egui::vec2(440.0, 200.0);
pub(super) const LISSAJOUS: egui::Vec2 = egui::vec2(260.0, 300.0);
pub(super) const SPECTRUM: egui::Vec2 = egui::vec2(440.0, 220.0);
const BACKGROUND: egui::Color32 = egui::Color32::from_rgb(15, 20, 24);
/// L and R.
const CHANNELS: [egui::Color32; 2] = [egui::Color32::LIGHT_GREEN, egui::Color32::LIGHT_BLUE];

/// What the analysis last showed, taken once a frame.
#[derive(Default)]
pub(super) struct Seen {
    scope: Option<Arc<scope::Display>>,
    lissajous: Option<Arc<lissajous::Display>>,
    spectrum: Option<Arc<spectrum::Display>>,
    /// The analysis runs.
    running: bool,
}

impl Session {
    /// A pane that shows the analysis of the output is open; the caller keeps the analysis
    /// running meanwhile.
    pub fn analyzing(&self) -> bool {
        PANES.into_iter().any(|pane| self.dock.has(pane))
    }

    /// The analysis the panes draw from now on; none while it is stopped.
    pub fn see_analysis(&mut self, scope: Option<&Scope>) {
        self.analysis = Seen {
            scope: scope.and_then(Scope::display),
            lissajous: scope.and_then(Scope::lissajous),
            spectrum: scope.and_then(Scope::spectrum),
            running: scope.is_some(),
        };
    }
}

/// cat-plugin-player's `scope_contents` without its menu: its default 4 cycles, the similarity
/// trigger and no guides.
pub(super) fn oscilloscope(ui: &mut egui::Ui, s: &Session) {
    let frame = s.analysis.scope.as_deref();
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
    response.on_hover_text("Oscilloscope | Output\nL: green, R: blue");
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BACKGROUND);
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        egui::Stroke::new(1.0_f32, egui::Color32::DARK_GRAY),
    );
    let Some(frame) = frame.filter(|f| f.samples.len() > 1) else {
        redraw(ui, REDRAW);
        return;
    };
    let n = frame.samples.len();
    let x = |j: usize| {
        let at = j as f64 / (n - 1) as f64 + frame.shift_samples / n as f64;
        rect.left() + rect.width() * at as f32
    };
    let peak = display_peak(&frame.samples);
    for (ch, color) in CHANNELS.into_iter().enumerate() {
        let points = (frame.samples.iter().enumerate())
            .map(|(i, s)| {
                let y = normalized_amplitude(s[ch], peak) * rect.height() * 0.4;
                egui::pos2(x(i), rect.center().y - y)
            })
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(1.0_f32, color)));
    }
    redraw(ui, SCOPE_REDRAW);
}

pub(super) fn lissajous(ui: &mut egui::Ui, s: &Session) {
    let seen = &s.analysis;
    let height = ui.available_height() - CORRELATION - ui.spacing().item_spacing.y;
    let frame = seen.lissajous.as_deref();
    crate::lissajous_ui::panel(ui, frame, seen.running, height.max(0.0), false);
    crate::correlation_ui::panel(ui, frame.and_then(|f| f.correlation), false);
    redraw(ui, REDRAW);
}

pub(super) fn spectrum(ui: &mut egui::Ui, s: &Session) {
    let seen = &s.analysis;
    let height = ui.available_height();
    crate::spectrum_ui::panel(ui, seen.spectrum.as_deref(), seen.running, height, false);
    redraw(ui, REDRAW);
}

/// The main window takes the analysis, so it is the one drawn again, also for a pane in a
/// window of its own.
fn redraw(ui: &egui::Ui, after: Duration) {
    (ui.ctx()).request_repaint_after_for(after, egui::ViewportId::ROOT);
}

/// One peak for both channels, so the stereo balance shows.
fn display_peak(samples: &[[f32; 2]]) -> f32 {
    (samples.iter().flatten())
        .filter(|v| v.is_finite())
        .map(|v| v.abs())
        .fold(0.0, f32::max)
}

fn normalized_amplitude(sample: f32, peak: f32) -> f32 {
    if peak > 0.0 && sample.is_finite() {
        sample / peak
    } else {
        0.0
    }
}
