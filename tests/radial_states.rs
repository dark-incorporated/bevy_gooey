//! A radial's item whose own state a host sets (`Selected`, `InteractionDisabled` on the slice
//! itself, #132): the fill and the label agree on screen. Laid out for real in a headless window.

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::WgpuSettings;
use bevy::ui::{InteractionDisabled, Selected};
use bevy::window::WindowResolution;
use bevy::winit::WinitPlugin;
use bevy_gooey::*;

const ITEMS: [&str; 4] = ["Move", "Turn", "Scale", "Delete"];

/// The editor's skin of #132: a warm accent with a dark `accent_text` over a dark raised surface.
fn editor_skin() -> GooeySkin {
    GooeySkin {
        accent: Color::srgb(0.95, 0.71, 0.30),
        accent_text: Color::srgb(0.075, 0.07, 0.061),
        surface_raised: Color::srgb(0.165, 0.153, 0.134),
        ..GooeySkin::dark()
    }
}

fn app_with(skin: GooeySkin) -> App {
    let mut app = App::new();
    // Colours ease on the real clock unless motion is off (#76): read them landed.
    app.insert_resource(MotionSettings::off());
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
    ))
    .insert_resource(skin)
    .insert_resource(UiScaleSettings {
        reference_short_side: 720.0,
        ..default()
    });
    app.world_mut().spawn(Camera2d);
    app
}

fn settle(app: &mut App) {
    for _ in 0..4 {
        app.update();
    }
}

fn descendants(world: &World, root: Entity) -> Vec<Entity> {
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(children) = world.get::<Children>(entity) {
            for child in children.iter() {
                found.push(child);
                stack.push(child);
            }
        }
    }
    found
}

fn slots(app: &App, radial: Entity) -> Vec<Entity> {
    let mut found: Vec<(usize, Entity)> = descendants(app.world(), radial)
        .into_iter()
        .filter_map(|e| app.world().get::<RadialSlot>(e).map(|s| (s.index(), e)))
        .collect();
    found.sort();
    found.into_iter().map(|(_, e)| e).collect()
}

fn fill_of(app: &App, slot: Entity) -> Color {
    app.world().get::<BackgroundColor>(slot).expect("a fill").0
}

fn label_ink_of(app: &App, slot: Entity) -> Color {
    descendants(app.world(), slot)
        .into_iter()
        .find_map(|e| app.world().get::<TextColor>(e).map(|c| c.0))
        .expect("a label")
}

/// The issue's repro: a wheel highlighting item 0, a host lighting item 1 and disabling item 2.
fn lit_and_disabled_slices(skin: GooeySkin) {
    let mut app = app_with(skin.clone());
    let radial = app.world_mut().spawn(radial(ITEMS, 0)).id();
    settle(&mut app);
    let slots = slots(&app, radial);
    app.world_mut().entity_mut(slots[1]).insert(Selected);
    app.world_mut()
        .entity_mut(slots[2])
        .insert(InteractionDisabled);
    settle(&mut app);

    assert_eq!(fill_of(&app, slots[1]), skin.accent, "a lit slice's fill");
    assert_eq!(
        label_ink_of(&app, slots[1]),
        skin.accent_text,
        "a lit slice's label"
    );
    assert_eq!(
        fill_of(&app, slots[2]),
        skin.surface,
        "a disabled slice's fill"
    );
    assert_eq!(
        label_ink_of(&app, slots[2]),
        skin.text_muted,
        "a disabled slice's label"
    );
    // The others are untouched: a plain slice rests on a button's fill with the body's ink.
    assert_eq!(fill_of(&app, slots[3]), skin.surface_raised);
    assert_eq!(label_ink_of(&app, slots[3]), skin.text);
}

#[test]
fn a_lit_slice_is_the_accent_and_a_disabled_one_the_dim_surface_in_the_default_skin() {
    lit_and_disabled_slices(GooeySkin::dark());
}

#[test]
fn a_lit_slice_is_the_accent_and_a_disabled_one_the_dim_surface_in_the_editors_skin() {
    lit_and_disabled_slices(editor_skin());
}
