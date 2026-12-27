//! The row of what the sound passes, left to right: the instrument, each effect, and `+`.
use super::{EffectEdit, keys};
use crate::{
    catalog::drums::SURGE_ID,
    chain_settings::PluginState,
    command_palette::shortcut_hint,
    i18n::t,
    keyboard::{Browse, Session, browse, panel, window},
};
use eframe::egui::{self, Color32, Rect, text::LayoutJob};

/// Every image is drawn this high, which enlarges none cat-plugin-player saves.
const IMAGE: f32 = 72.0;
const NAME: f32 = 16.0;
const HEIGHT: f32 = IMAGE + NAME;
/// The row in the margin of its pane, as wide as the keyboard's.
pub(in crate::keyboard) const PANE: egui::Vec2 = egui::vec2(window::PANE.x, HEIGHT + 16.0);
/// The least width of a slot, and that of one without an image: `Bypass` and `−` fit over it.
const LEAST: f32 = 108.0;
const ADD: f32 = 28.0;
const ARROW: f32 = 14.0;
/// The buttons over an image.
const BUTTON: f32 = 18.0;
/// The image of a bypassed effect is multiplied by this.
const DARK: Color32 = Color32::from_gray(70);
/// Where a dragged effect lands, and what the keys change.
const AIM: Color32 = Color32::from_rgb(0xe6, 0xdb, 0x74);

/// What the row keeps between frames.
#[derive(Default)]
pub(in crate::keyboard) struct Row {
    /// The effect being dragged.
    drag: Option<usize>,
    /// Scrolls this effect into view on the next draw.
    reveal: Option<usize>,
    /// The container drawn last and how many effects it had.
    seen: Option<(usize, usize)>,
}

impl Row {
    /// Follows the chain about to be drawn: an effect added to it comes into view.
    fn follow(&mut self, container: usize, effects: usize) {
        match self.seen {
            Some((c, before)) if c == container => {
                if effects > before {
                    self.reveal = Some(effects - 1);
                }
            }
            _ => *self = Self::default(),
        }
        self.seen = Some((container, effects));
        self.drag = self.drag.filter(|&from| from < effects);
    }

    pub(super) fn reveal(&mut self, effect: usize) {
        self.reveal = Some(effect);
    }
}

/// What one slot shows.
struct Slot {
    image: Option<egui::TextureHandle>,
    /// Stands in for a missing image.
    title: String,
    /// Under the image; the instrument's name is on the LED instead.
    name: String,
    bypass: bool,
}

impl Slot {
    fn effect(ctx: &egui::Context, effect: &PluginState) -> Self {
        let plugin = &effect.plugin;
        let name = match &effect.preset_name {
            Some(preset) => panel::patch_name(preset),
            None => &plugin.name,
        };
        Self {
            image: plugin_images::texture(ctx, &plugin.format, &plugin.id),
            title: plugin.name.clone(),
            name: name.into(),
            bypass: effect.bypass,
        }
    }

    fn instrument(ctx: &egui::Context, s: &Session) -> Self {
        let sound = s.sound();
        // The drum rows play patches of their own whatever the container's chain is.
        let plugin = (sound.patch.instrument.as_ref())
            .filter(|_| !sound.drums)
            .map(|i| &i.plugin);
        // Init Saw is Surge XT as it opens.
        let (format, id) = plugin.map_or(("CLAP", SURGE_ID), |p| (&p.format, &p.id));
        Self {
            image: (!sound.drums)
                .then(|| plugin_images::texture(ctx, format, id))
                .flatten(),
            title: plugin.map_or_else(|| panel::name(sound), |p| p.name.clone()),
            name: String::new(),
            bypass: false,
        }
    }

    /// Draws the slot, which takes `sense`; `chosen` is the one the keys change.
    fn show(&self, ui: &mut egui::Ui, sense: egui::Sense, chosen: bool) -> egui::Response {
        let image = self.image.as_ref().map(|texture| {
            let size = texture.resolution_vec2();
            (texture.id(), size * (IMAGE / size.y))
        });
        let width = image.map_or(LEAST, |(_, size)| size.x.max(LEAST));
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, HEIGHT), sense);
        let face = Rect::from_min_size(rect.min, egui::vec2(width, IMAGE));
        let visuals = ui.visuals();
        let color = if self.bypass {
            visuals.weak_text_color()
        } else {
            visuals.text_color()
        };
        let p = ui.painter();
        p.rect_filled(face, 3.0, visuals.extreme_bg_color);
        if let Some((id, size)) = image {
            let tint = if self.bypass { DARK } else { Color32::WHITE };
            let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            p.image(id, Rect::from_center_size(face.center(), size), uv, tint);
        } else {
            let font = egui::FontId::proportional(14.0);
            let mut job = LayoutJob::simple(self.title.clone(), font, color, width - 12.0);
            job.halign = egui::Align::Center;
            let text = p.layout_job(job);
            let at = face.center() - egui::vec2(0.0, text.size().y / 2.0);
            p.with_clip_rect(face.intersect(p.clip_rect()))
                .galley(at, text, color);
        }
        let edge = if chosen {
            egui::Stroke::new(3.0_f32, AIM)
        } else if response.contains_pointer() {
            visuals.widgets.hovered.bg_stroke
        } else {
            visuals.widgets.noninteractive.bg_stroke
        };
        p.rect_stroke(face, 3.0, edge, egui::StrokeKind::Inside);
        let font = egui::FontId::proportional(12.0);
        let mut job = LayoutJob::simple_singleline(self.name.clone(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width);
        let text = p.layout_job(job);
        let below = Rect::from_min_max(face.left_bottom(), rect.max);
        p.galley(below.center() - text.size() / 2.0, text, color);
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// `Bypass` and `−` over the image of effect `at` in `rect`, while the pointer is on it; `Bypass`
/// stays lit while it is on. Also returns whether the pointer is on one of them.
fn buttons(ui: &mut egui::Ui, at: usize, rect: Rect, bypass: bool) -> (Option<EffectEdit>, bool) {
    let hovered = ui.rect_contains_pointer(rect);
    let strip = Rect::from_min_size(rect.min, egui::vec2(rect.width(), BUTTON + 4.0)).shrink(2.0);
    let over = egui::UiBuilder::new().id_salt(("effect", at));
    let mut left = ui.new_child(
        over.clone()
            .max_rect(strip)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let mut right = ui.new_child(
        over.max_rect(strip)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let button = |ui: &mut egui::Ui, text: &str, on: bool| {
        ui.spacing_mut().button_padding = egui::vec2(4.0, 0.0);
        let text = egui::RichText::new(text).size(12.0);
        let least = egui::vec2(BUTTON, BUTTON);
        ui.add(egui::Button::new(text).min_size(least).selected(on))
    };
    let (mut edit, mut on) = (None, false);
    if hovered || bypass {
        let name = t("keyboard_effect_bypass");
        let switch =
            button(&mut left, name, bypass).on_hover_ui(|ui| shortcut_hint(ui, name, "Ctrl+X B"));
        on |= switch.contains_pointer();
        if switch.clicked() {
            edit = Some(EffectEdit::Bypass(at));
        }
    }
    if hovered {
        let remove = button(&mut right, "−", false)
            .on_hover_ui(|ui| shortcut_hint(ui, t("keyboard_effect_remove"), "Ctrl+X Delete"));
        on |= remove.contains_pointer();
        if remove.clicked() {
            edit = Some(EffectEdit::Remove(at));
        }
    }
    (edit, on)
}

fn arrow(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ARROW, IMAGE), egui::Sense::hover());
    let color = ui.visuals().weak_text_color();
    let tip = rect.right_center();
    let head = tip - egui::vec2(6.0, 0.0);
    let up = egui::vec2(0.0, 4.0);
    let line = egui::Stroke::new(1.5_f32, color);
    let p = ui.painter();
    p.line_segment([rect.left_center(), head], line);
    let points = vec![head - up, tip, head + up];
    p.add(egui::Shape::convex_polygon(
        points,
        color,
        egui::Stroke::NONE,
    ));
}

/// Moves the dragged effect once it is let go; until then a line marks where it lands.
fn drag(ui: &egui::Ui, row: &mut Row, rects: &[Rect]) -> Option<EffectEdit> {
    let from = row.drag?;
    let (down, pointer) = ui.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
    if !down {
        row.drag = None;
    }
    let x = pointer?.x;
    let to = (rects.iter().enumerate())
        .filter(|(i, r)| *i != from && r.center().x < x)
        .count();
    if to == from {
        return None;
    }
    if !down {
        return Some(EffectEdit::Move { from, to });
    }
    let half = ARROW / 2.0;
    let edge = if to < from {
        rects[to].left() - half
    } else {
        rects[to].right() + half
    };
    let line = egui::Stroke::new(3.0_f32, AIM);
    ui.painter().vline(edge, rects[to].y_range(), line);
    None
}

/// Draws the row for the selected container; what is clicked is asked of the caller.
pub(in crate::keyboard) fn show(ui: &mut egui::Ui, s: &mut Session) {
    let ctx = ui.ctx().clone();
    let instrument = Slot::instrument(&ctx, s);
    let sound = s.sound();
    let (drums, plays) = (sound.drums, sound.patch.instrument.is_some());
    let effects: Vec<_> = (sound.patch.effects.iter())
        .filter(|_| !drums)
        .map(|e| Slot::effect(&ctx, e))
        .collect();
    let container = s.selected;
    s.effect_row.follow(container, effects.len());
    let chosen = s.effect_keys.chosen(effects.len());
    let row = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let face = instrument.show(ui, egui::Sense::click(), false);
        let face = face.on_hover_ui(|ui| shortcut_hint(ui, &panel::name(s.sound()), "Ctrl+T"));
        if face.clicked() {
            browse(s, Browse::Patch);
        }
        if drums {
            return;
        }
        let mut rects = vec![];
        for (at, slot) in effects.iter().enumerate() {
            arrow(ui);
            let face = slot.show(ui, egui::Sense::click_and_drag(), chosen == Some(at));
            rects.push(face.rect);
            let (edit, on_button) = if s.effect_row.drag.is_none() {
                buttons(ui, at, face.rect, slot.bypass)
            } else {
                (None, false)
            };
            if let Some(edit) = edit {
                keys::choose(s, at);
                s.edit_effects(edit);
            }
            if face.drag_started_by(egui::PointerButton::Primary) {
                s.effect_row.drag = Some(at);
            }
            if face.clicked() {
                keys::choose(s, at);
                browse(s, Browse::Effect(at));
            }
            // An open tooltip of the image would keep the button's from opening.
            if on_button {
                continue;
            }
            face.on_hover_ui(|ui| {
                let effect = &s.sound().patch.effects[at];
                shortcut_hint(ui, &effect.plugin.name, "Ctrl+X X");
                if let Some(preset) = &effect.preset_name {
                    ui.label(preset);
                }
            });
        }
        if let Some(edit) = drag(ui, &mut s.effect_row, &rects) {
            s.edit_effects(edit);
        }
        arrow(ui);
        let mut plus = egui::Button::new("+");
        if chosen.is_some() && effects.is_empty() {
            plus = plus.stroke(egui::Stroke::new(3.0_f32, AIM));
        }
        let button = |ui: &mut egui::Ui| ui.add_sized([ADD, IMAGE], plus);
        let add = (ui.add_enabled_ui(plays, button).inner)
            .on_hover_ui(|ui| shortcut_hint(ui, t("keyboard_effect_add"), "Ctrl+X A"))
            .on_disabled_hover_text(t("error_effect_needs_patch"));
        if add.clicked() {
            browse(s, Browse::Effect(effects.len()));
        }
        if let Some(at) = s.effect_row.reveal.take()
            && let Some(&rect) = rects.get(at)
        {
            // The last effect brings `+` with it, for the next one.
            let last = at + 1 == rects.len();
            let rect = if last { rect.union(add.rect) } else { rect };
            ui.scroll_to_rect(rect, None);
        }
    };
    ui.scope(|ui| {
        ui.style_mut().always_scroll_the_only_direction = true;
        egui::ScrollArea::horizontal()
            .id_salt(("effect-row", container))
            .auto_shrink([false, true])
            .show(ui, |ui| ui.horizontal_top(row));
    });
}
