fn sce_nightvision(game: &mut Game<'_>) -> core::ops::ControlFlow<()> {
    if !sunrise_creative_editor::native_controls::nightvision() {
        return core::ops::ControlFlow::Continue(());
    }
    let guest = game.remote.is_some() && game.integrated.is_none() && !game.replay.playing();
    game.settings.fullbright_held = guest;
    if let Some(renderer) = game.renderer.as_mut() {
        renderer.fullbright = !guest;
    }
    core::ops::ControlFlow::Break(())
}
