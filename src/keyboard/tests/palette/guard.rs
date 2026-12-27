//! What the palette keeps from running: held notes, IME input, dialogs, and a candidate whose
//! target changed, keyed headless.
use super::*;

fn enter() -> Vec<egui::Event> {
    tap(Key::Enter, Modifiers::NONE).to_vec()
}

#[test]
fn holding_z_while_opening_sends_its_note_off() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    run(&ctx, &mut s, ctrl_shift_p(), true);
    assert!(is_open(&ctx));
    assert_eq!(words(&mut s), [word(60, 80), word(60, 0)]);
    // Z let go inside the palette sounds nothing more.
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(words(&mut s).is_empty());
}

#[test]
fn ime_preedit_enter_runs_nothing() {
    let (ctx, mut s) = open();
    search(&ctx, &mut s, "rec");
    // The text being composed still lists Record.
    let preedit = egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "o".into(),
        active_range_chars: None,
    });
    run(&ctx, &mut s, [vec![preedit], enter()].concat(), true);
    run(&ctx, &mut s, vec![], true);
    assert!(is_open(&ctx));
    assert!(!s.armed());
    assert!(lists(&ctx, &s, "Record"));
    // An Enter of its own while still composing.
    run(&ctx, &mut s, enter(), true);
    run(&ctx, &mut s, vec![], true);
    assert!(is_open(&ctx));
    assert!(!s.armed());
    let commit = egui::Event::Ime(egui::ImeEvent::Commit("o".into()));
    run(&ctx, &mut s, [vec![commit], enter()].concat(), true);
    run(&ctx, &mut s, vec![], true);
    assert!(is_open(&ctx));
    assert!(!s.armed());
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    // Typed in the frame of the Enter: the rows listed before it are not what was asked for.
    run(&ctx, &mut s, ctrl_shift_p(), true);
    let typed = egui::Event::Text("record".into());
    run(&ctx, &mut s, [vec![typed], enter()].concat(), true);
    run(&ctx, &mut s, vec![], true);
    assert!(is_open(&ctx));
    assert_eq!(command_palette::query(&ctx), "record");
    assert!(!s.armed());
}

#[test]
fn the_new_container_dialog_and_the_finder_keep_the_palette_closed() {
    let (ctx, mut s) = open();
    let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
    run(&ctx, &mut s, tap(Key::N, ctrl_shift).to_vec(), true);
    assert!(s.new_sound.is_some());
    run(&ctx, &mut s, ctrl_shift_p(), true);
    assert!(!is_open(&ctx));
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.new_sound.is_none());

    // A candidate of another pane chosen before the dialog came up neither opens its pane
    // nor runs once the dialog is gone.
    choose(&ctx, &mut s, "next setting");
    sounds::ask(&mut s);
    run(&ctx, &mut s, vec![], true);
    assert!(!s.dock.has(Pane::Settings) && !is_open(&ctx));
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, vec![], true);
    assert!(!s.dock.has(Pane::Settings) && !is_open(&ctx));

    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, tap(Key::F6, ctrl_shift).to_vec(), true);
    assert!(s.dock.finding());
    run(&ctx, &mut s, ctrl_shift_p(), true);
    assert!(!is_open(&ctx));
    assert!(s.dock.finding());
}

#[test]
fn another_container_selected_before_dispatch_reopens_instead() {
    let (ctx, mut s) = open();
    sounds::create(&mut s, false);
    assert_eq!((s.selected, s.containers()), (1, 2));
    choose(&ctx, &mut s, "record");
    s.selected = 0;
    run(&ctx, &mut s, vec![], true);
    assert!(!s.armed());
    assert!(is_open(&ctx));
    assert_eq!(command_palette::query(&ctx), "record");
}

#[test]
fn a_changed_inventory_frame_ignores_enter() {
    let (ctx, mut s) = open();
    search(&ctx, &mut s, "rec");
    assert!(lists(&ctx, &s, "Record") && !lists(&ctx, &s, "Stop recording"));
    let at = s.clock.elapsed();
    play::arm(&mut s, at);
    // The rows change under the Enter: the first is no longer what was there.
    run(&ctx, &mut s, enter(), true);
    run(&ctx, &mut s, vec![], true);
    assert!(is_open(&ctx));
    assert!(s.armed());
    run(&ctx, &mut s, enter(), true);
    run(&ctx, &mut s, vec![], true);
    assert!(!is_open(&ctx));
    assert!(!s.armed());
}

#[test]
fn a_close_request_frame_does_not_open() {
    let (ctx, mut s) = open();
    let mut closing = egui::RawInput {
        events: ctrl_shift_p(),
        focused: true,
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
        ..Default::default()
    };
    let close = egui::ViewportInfo {
        events: vec![egui::ViewportEvent::Close],
        ..Default::default()
    };
    closing.viewports.insert(egui::ViewportId::ROOT, close);
    let mut output = ctx.run_ui(closing, |ui| frame(ui, &mut s));
    output.textures_delta.clear();
    assert!(!is_open(&ctx));
    run(&ctx, &mut s, ctrl_shift_p(), true);
    assert!(is_open(&ctx));
}
