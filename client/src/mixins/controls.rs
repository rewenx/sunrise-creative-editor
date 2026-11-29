fn consume_placement_key(
    game: &mut Game<'_>,
    key: winit::keyboard::KeyCode,
    pressed: bool,
    repeat: bool,
) -> core::ops::ControlFlow<bool> {
    if !pressed
        || !sunrise_creative_editor::native_controls::placing()
        || game.mod_mappings_screen_open()
    {
        return core::ops::ControlFlow::Continue(());
    }
    let name = sunrise_client::keybinds::key_name(key);
    use winit::keyboard::KeyCode;
    if name == Some("key.keyboard.slash")
        || matches!(
            key,
            KeyCode::ShiftLeft
                | KeyCode::ShiftRight
                | KeyCode::ControlLeft
                | KeyCode::ControlRight
                | KeyCode::AltLeft
                | KeyCode::AltRight
                | KeyCode::SuperLeft
                | KeyCode::SuperRight
        )
    {
        return core::ops::ControlFlow::Continue(());
    }
    if name.is_some_and(|name| {
        game.settings.keys.translated_mappings(name).any(|mapping| {
            matches!(
                mapping,
                "key.forward"
                    | "key.back"
                    | "key.left"
                    | "key.right"
                    | "key.jump"
                    | "key.sneak"
                    | "key.sprint"
            )
        })
    }) {
        return core::ops::ControlFlow::Continue(());
    }
    if !repeat {
        game.rejected_keys.insert(key);
        if let Some(name) = name {
            let modifiers = u32::from(game.modifiers.shift_key())
                | (u32::from(game.modifiers.control_key()) << 1)
                | (u32::from(game.modifiers.alt_key()) << 2)
                | (u32::from(game.modifiers.super_key()) << 3);
            sunrise_creative_editor::native_controls::placement_key(name, modifiers);
        }
    }
    game.physical_keys.remove(&key);
    core::ops::ControlFlow::Break(true)
}
