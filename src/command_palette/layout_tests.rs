use super::*;

fn draw(ctx: &egui::Context, size: egui::Vec2) -> egui::FullOutput {
    crate::egui_frame::headless(ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        },
        |ui| {
            let mut commands = vec![
                Command::literal(
                    "random-patch",
                    "Random patch",
                    "ランダムに音色を選択",
                    "音色",
                    "R",
                    &[(Key::R, Modifiers::NONE)],
                    true
                );
                23
            ];
            commands.push(Command::literal(
                "next-velocity",
                "Next velocity",
                "次のベロシティへ",
                "",
                "V",
                &[(Key::V, Modifiers::NONE)],
                true,
            ));
            let suspended = begin(ctx, commands, true);
            egui::CentralPanel::default().show(ui, |_| {});
            end(ctx, suspended, false);
        },
    ))
}

fn settle(ctx: &egui::Context, size: egui::Vec2, query: &str) -> egui::Rect {
    let mut palette = state(ctx);
    palette.open = true;
    palette.query = query.into();
    save(ctx, palette);
    for _ in 0..6 {
        draw(ctx, size);
    }
    ctx.memory(|m| m.area_rect(id(ctx)).unwrap())
}

#[test]
fn all_24_rows_fit_and_height_recovers_after_filtering_and_reopening() {
    let ctx = egui::Context::default();
    let size = egui::vec2(1200.0, 1000.0);
    let full = settle(&ctx, size, "");
    let query = ctx.read_response(id(&ctx).with("query")).unwrap().rect;
    // 24 normal rows plus their spacing must actually be allocated.
    assert!(full.height() > 24.0 * 20.0, "{full:?}");
    assert!(full.bottom() < size.y && full.top() < 25.0, "{full:?}");
    let output = draw(&ctx, size);
    let rows: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.job.text.contains(" / ")
                    && (text.galley.job.text.starts_with("Keyboard: Random patch")
                        || text.galley.job.text.starts_with("Keyboard: Next velocity")) =>
            {
                Some((shape, text))
            }
            _ => None,
        })
        .collect();
    assert_eq!(rows.len(), 24);
    for (shape, text) in rows {
        let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
        assert!(
            shape.clip_rect.contains_rect(rect),
            "{rect:?} / {:?}",
            shape.clip_rect
        );
    }
    for _ in 0..3 {
        let one = settle(&ctx, size, "velocity");
        assert!(one.height() < full.height() / 2.0, "{one:?}");
        assert_eq!(one.min, full.min);
        assert_eq!(
            ctx.read_response(id(&ctx).with("query")).unwrap().rect,
            query
        );
        let empty = settle(&ctx, size, "no-such-command");
        assert!(empty.height() < full.height() / 2.0);
        assert_eq!(settle(&ctx, size, ""), full);
    }
    save(&ctx, State::default());
    assert_eq!(settle(&ctx, size, ""), full);
}

#[test]
fn list_fills_small_screen_and_recovers_when_screen_grows() {
    let ctx = egui::Context::default();
    let large = egui::vec2(1200.0, 1000.0);
    let full = settle(&ctx, large, "");
    for size in [egui::vec2(900.0, 500.0), egui::vec2(480.0, 320.0)] {
        let limited = settle(&ctx, size, "");
        assert!(limited.bottom() <= size.y, "{limited:?}");
        assert!(limited.bottom() >= size.y - 32.0, "{limited:?}");
        assert!(
            limited.left() >= 0.0 && limited.right() <= size.x,
            "{limited:?}"
        );
        settle(&ctx, size, "velocity");
        assert_eq!(settle(&ctx, size, ""), limited);
    }
    assert_eq!(settle(&ctx, large, ""), full);
}

/// Where the row labelled `label` is painted, and the clip it is painted in.
fn painted(output: &egui::FullOutput, label: &str) -> Option<(egui::Rect, egui::Rect)> {
    output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.job.text == label => Some((
            egui::Rect::from_min_size(text.pos, text.galley.size()),
            shape.clip_rect,
        )),
        _ => None,
    })
}

#[test]
fn moving_the_selection_scrolls_it_into_view() {
    const LAST: &str = "Keyboard: Row 29 / 行 29";
    let rows: Vec<Command> = (0..30)
        .map(|i| {
            let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
            Command::literal(
                leak(format!("row-{i}")),
                leak(format!("Row {i}")),
                leak(format!("行 {i}")),
                "",
                "",
                &[(Key::R, Modifiers::NONE)],
                true,
            )
        })
        .collect();
    let ctx = egui::Context::default();
    let size = egui::vec2(480.0, 320.0);
    let draw = |events: Vec<egui::Event>| {
        crate::egui_frame::headless(ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| {
                let suspended = begin(&ctx, rows.clone(), true);
                egui::CentralPanel::default().show(ui, |_| {});
                end(&ctx, suspended, false);
            },
        ))
    };
    draw(vec![tests::key(Key::P, Modifiers::CTRL | Modifiers::SHIFT)]);
    let mut output = draw(vec![]);
    for _ in 0..4 {
        output = draw(vec![]);
    }
    let hidden = painted(&output, LAST).is_none_or(|(rect, clip)| !clip.contains_rect(rect));
    assert!(hidden, "the last row fits without scrolling");
    draw(vec![tests::key(Key::End, Modifiers::CTRL)]);
    assert_eq!(state(&ctx).selected, 29);
    // The scroll is animated over a few tenths of a second.
    for _ in 0..60 {
        output = draw(vec![]);
    }
    let texts: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    let (rect, clip) = painted(&output, LAST).unwrap_or_else(|| panic!("{texts:?}"));
    assert!(clip.contains_rect(rect), "{rect:?} / {clip:?}");
}

#[test]
fn japanese_function_name_is_painted_and_searchable() {
    let ctx = egui::Context::default();
    let size = egui::vec2(1200.0, 1000.0);
    settle(&ctx, size, "次のベロシティ");
    let output = draw(&ctx, size);
    assert!(output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text)
            if text.galley.job.text == "Keyboard: Next velocity / 次のベロシティへ")
    }));
}
