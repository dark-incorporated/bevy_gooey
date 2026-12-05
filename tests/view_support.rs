//! The headless window and the helpers every view test shares.

#![cfg(feature = "views")]

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::WgpuSettings;
use bevy::window::WindowResolution;
use bevy::winit::WinitPlugin;
use bevy_gooey::*;

/// A headless app with gooey's plugins, the view plugin and motion off.
pub fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    resolution: WindowResolution::new(1280, 720).with_scale_factor_override(1.0),
                    ..default()
                }),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: WgpuSettings {
                    backends: None,
                    ..default()
                }
                .into(),
                ..default()
            })
            .disable::<WinitPlugin>(),
        GooeyPlugins,
        GooeyViewPlugin,
    ))
    .insert_resource(MotionSettings::off());
    app.world_mut().spawn(Camera2d);
    app
}

/// Run `n` frames.
pub fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// A view read from JSON.
pub fn view(json: serde_json::Value) -> ViewDef {
    match serde_json::from_value(json) {
        Ok(def) => def,
        Err(error) => panic!("the test's view is not a ViewDef: {error}"),
    }
}

/// Every entity with a [`ViewNodeOrigin`], by path.
pub fn by_path(app: &mut App) -> std::collections::BTreeMap<String, Entity> {
    let mut query = app.world_mut().query::<(Entity, &ViewNodeOrigin)>();
    query
        .iter(app.world())
        .map(|(entity, origin)| (origin.path.clone(), entity))
        .collect()
}
