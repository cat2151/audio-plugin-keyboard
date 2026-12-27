use super::*;

pub(super) fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

pub(super) fn commands() -> Vec<Command> {
    vec![
        Command::literal(
            "random-patch",
            "Random patch",
            "ランダムに音色を選択",
            "音色 ランダム",
            "R",
            &[(Key::R, Modifiers::NONE)],
            true,
        ),
        Command::literal(
            "next-velocity",
            "Next velocity",
            "次のベロシティへ",
            "ベロシティ",
            "V",
            &[(Key::V, Modifiers::NONE)],
            true,
        ),
        Command::literal(
            "disabled-action",
            "Disabled action",
            "無効な操作",
            "無効",
            "S",
            &[(Key::S, Modifiers::NONE)],
            false,
        ),
    ]
}

pub(super) fn frame(ctx: &egui::Context, events: Vec<Event>, allowed: bool) -> Vec<Event> {
    let mut background = Vec::new();
    let _ = crate::egui_frame::headless(ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            let input = begin(ctx, commands(), allowed);
            background = ctx.input(|i| i.events.clone());
            egui::CentralPanel::default().show(ui, |ui| {
                ui.label("Background");
            });
            end(ctx, input, false);
        },
    ));
    background
}

pub(super) fn open(ctx: &egui::Context) {
    frame(
        ctx,
        vec![key(Key::P, Modifiers::CTRL | Modifiers::SHIFT)],
        true,
    );
    frame(ctx, vec![], true);
    assert!(state(ctx).open);
}

#[test]
fn search_accepts_multiple_words_case_and_japanese() {
    let commands = commands();
    let mut query = search::SearchQuery::default();
    query.update("PATCH random");
    assert!(commands[0].matches(&query));
    query.update("音色 ランダム");
    assert!(commands[0].matches(&query));
    query.update("velocity");
    assert!(!commands[0].matches(&query));
    query.update("Keyboard velocity");
    assert!(commands[1].matches(&query));
    query.update("  ");
    assert!(commands.iter().all(|c| c.matches(&query)));
}

#[test]
fn search_and_escape_are_isolated_and_restore_focus() {
    let ctx = egui::Context::default();
    let original = egui::Id::unique("original-filter");
    ctx.memory_mut(|m| m.request_focus(original));
    open(&ctx);
    assert!(
        frame(
            &ctx,
            vec![
                Event::Text("random".into()),
                key(Key::Space, Modifiers::NONE)
            ],
            true
        )
        .is_empty()
    );
    assert_eq!(state(&ctx).query, "random");
    assert!(frame(&ctx, vec![key(Key::Escape, Modifiers::NONE)], true).is_empty());
    assert!(!state(&ctx).open);
    assert_eq!(ctx.memory(|m| m.focused()), Some(original));
    assert!(frame(&ctx, vec![], true).is_empty());
}

#[test]
fn filtered_enter_dispatches_once_on_next_frame_without_enter_leaking() {
    let ctx = egui::Context::default();
    open(&ctx);
    frame(&ctx, vec![Event::Text("velocity".into())], true);
    assert!(frame(&ctx, vec![key(Key::Enter, Modifiers::NONE)], true).is_empty());
    assert!(!state(&ctx).open);
    assert_eq!(state(&ctx).pending, Some("Next velocity"));
    let events = frame(&ctx, vec![], true);
    assert!(matches!(
        events.as_slice(),
        [Event::Key {
            key: Key::V,
            pressed: true,
            ..
        }]
    ));
    assert!(frame(&ctx, vec![], true).is_empty());
}

#[test]
fn unavailable_commands_are_absent_from_results_count_and_navigation() {
    let ctx = egui::Context::default();
    open(&ctx);
    frame(&ctx, vec![key(Key::ArrowDown, Modifiers::NONE)], true);
    frame(&ctx, vec![key(Key::ArrowDown, Modifiers::NONE)], true);
    assert_eq!(state(&ctx).selected, 1);
    frame(&ctx, vec![Event::Text("disabled".into())], true);
    assert_eq!(state(&ctx).query, "disabled");
    assert!(filter(&commands(), &state(&ctx)).is_empty());
    frame(&ctx, vec![key(Key::Enter, Modifiers::NONE)], true);
    assert!(state(&ctx).open);
    assert_eq!(state(&ctx).pending, None);
}

#[test]
fn page_and_ctrl_home_end_navigate_without_changing_the_query() {
    let ctx = egui::Context::default();
    open(&ctx);
    for (key_code, modifiers, selected) in [
        (Key::PageDown, Modifiers::NONE, 1),
        (Key::PageUp, Modifiers::NONE, 0),
        (Key::End, Modifiers::CTRL, 1),
        (Key::Home, Modifiers::CTRL, 0),
    ] {
        assert!(frame(&ctx, vec![key(key_code, modifiers)], true).is_empty());
        assert_eq!(state(&ctx).selected, selected);
        assert!(state(&ctx).query.is_empty());
        assert!(state(&ctx).open);
    }
}

#[test]
fn ime_enter_and_same_frame_text_do_not_run_a_command() {
    let ctx = egui::Context::default();
    open(&ctx);
    frame(
        &ctx,
        vec![
            Event::Ime(egui::ImeEvent::Preedit {
                text: "音".into(),
                active_range_chars: None,
            }),
            key(Key::Enter, Modifiers::NONE),
        ],
        true,
    );
    assert!(state(&ctx).open);
    frame(
        &ctx,
        vec![
            Event::Ime(egui::ImeEvent::Commit("音色".into())),
            key(Key::Enter, Modifiers::NONE),
        ],
        true,
    );
    assert!(state(&ctx).open);
    assert_eq!(state(&ctx).pending, None);
    frame(&ctx, vec![key(Key::Escape, Modifiers::NONE)], true);
    open(&ctx);
    frame(
        &ctx,
        vec![
            Event::Text("velocity".into()),
            key(Key::Enter, Modifiers::NONE),
        ],
        true,
    );
    assert!(state(&ctx).open);
    assert_eq!(state(&ctx).query, "velocity");
}

#[test]
fn modal_owner_blocks_opening_and_invalidates_pending_actions() {
    let ctx = egui::Context::default();
    frame(
        &ctx,
        vec![key(Key::P, Modifiers::CTRL | Modifiers::SHIFT)],
        false,
    );
    assert!(!state(&ctx).open);
    let mut release = key(Key::P, Modifiers::CTRL | Modifiers::SHIFT);
    if let Event::Key { pressed, .. } = &mut release {
        *pressed = false;
    }
    frame(&ctx, vec![release], false);
    open(&ctx);
    frame(&ctx, vec![key(Key::Enter, Modifiers::NONE)], true);
    assert!(state(&ctx).pending.is_some());
    assert!(frame(&ctx, vec![], false).is_empty());
    assert!(state(&ctx).pending.is_none());
}

#[test]
fn dispatch_revalidates_current_command_availability() {
    let ctx = egui::Context::default();
    save(
        &ctx,
        State {
            pending: Some("Disabled action"),
            pending_screen: super::KEYBOARD,
            ..Default::default()
        },
    );
    assert!(frame(&ctx, vec![], true).is_empty());
    assert!(state(&ctx).pending.is_none());
}

#[test]
fn extra_layout_pass_does_not_dispatch_early_or_replay_enter() {
    let ctx = egui::Context::default();
    ctx.options_mut(|options| options.max_passes = 2.try_into().unwrap());
    open(&ctx);
    frame(&ctx, vec![Event::Text("velocity".into())], true);
    let mut passes = 0;
    let _ = crate::egui_frame::headless(ctx.run_ui(
        egui::RawInput {
            events: vec![key(Key::Enter, Modifiers::NONE)],
            ..Default::default()
        },
        |ui| {
            let input = begin(&ctx, commands(), true);
            assert!(ctx.input(|i| i.events.is_empty()));
            egui::CentralPanel::default().show(ui, |_| {});
            end(&ctx, input, false);
            passes += 1;
            if passes == 1 {
                ctx.request_discard("palette regression");
            }
        },
    ));
    assert_eq!(passes, 2);
    assert_eq!(state(&ctx).pending, Some("Next velocity"));
    assert!(matches!(
        frame(&ctx, vec![], true).as_slice(),
        [Event::Key { key: Key::V, .. }]
    ));
    assert!(frame(&ctx, vec![], true).is_empty());
}

#[test]
fn pointer_and_scroll_are_suspended_while_palette_owns_input() {
    let ctx = egui::Context::default();
    open(&ctx);
    let _ = crate::egui_frame::headless(ctx.run_pass(
        egui::RawInput {
            events: vec![Event::PointerButton {
                pos: egui::pos2(10.0, 10.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ctx| {
            let input = begin(ctx, commands(), true);
            assert!(!ctx.input(|i| i.pointer.any_pressed()));
            assert!(ctx.input(|i| i.events.is_empty()));
            end(ctx, input, false);
        },
    ));
}

#[test]
fn modified_keys_are_injected_with_their_modifiers() {
    let ctx = egui::Context::default();
    let commands = || {
        vec![Command::literal(
            "next-velocity",
            "Next velocity",
            "次のベロシティへ",
            "ベロシティ",
            "Ctrl+V",
            &[(Key::V, Modifiers::CTRL)],
            true,
        )]
    };
    let frame = |events| {
        let mut background = Vec::new();
        let _ = crate::egui_frame::headless(ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let input = begin(&ctx, commands(), true);
                background = ctx.input(|i| i.events.clone());
                egui::CentralPanel::default().show(ui, |_| {});
                end(&ctx, input, false);
            },
        ));
        background
    };
    frame(vec![key(Key::P, Modifiers::CTRL | Modifiers::SHIFT)]);
    frame(vec![]);
    assert!(state(&ctx).open);
    assert!(frame(vec![key(Key::Enter, Modifiers::NONE)]).is_empty());
    assert!(matches!(
        frame(vec![]).as_slice(),
        [Event::Key {
            key: Key::V,
            pressed: true,
            modifiers: Modifiers::CTRL,
            ..
        }]
    ));
}
