//! An `on_change` verb is called with `is_final` beside `value`: the `is_final` of the
//! `ValueChange` that fired it, so a verb that wants only the end of a drag can say so.

#![cfg(feature = "views")]

use bevy::camera::NormalizedRenderTarget;
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::window::{PrimaryWindow, WindowRef};
use bevy_gooey::*;
use serde_json::{Value, json};

use crate::view_support::{app, frames, view};

/// Logical px a drag moves the slider's thumb.
const DRAG_PX: f32 = 40.0;
/// Frames run after each pointer event so layout, picking and the verb settle.
const SETTLE_FRAMES: usize = 4;

#[derive(Resource, Default)]
struct Calls(Vec<ViewCall>);

fn log(In(call): In<ViewCall>, mut calls: ResMut<Calls>) -> Result<(), String> {
    calls.0.push(call);
    Ok(())
}

fn panel_app() -> App {
    let mut app = app();
    app.init_resource::<Calls>();
    app.add_view_source("audio_state", || json!({ "volume": 0.5, "mute": false }));
    app.add_view_verb("audio_set", log);
    app.add_view_verb("audio_press", log);
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "audio".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "column", "children": [
                { "widget": "slider", "id": "volume", "text": { "Glyph": "Volume" },
                  "props": { "value": 0.5, "min": 0.0, "max": 1.0 },
                  "value": "audio_state.volume",
                  "on_change": { "verb": "audio_set", "with": { "field": "volume" } } },
                { "widget": "toggle", "id": "mute", "text": { "Glyph": "Mute" },
                  "value": "audio_state.mute",
                  "on_change": { "verb": "audio_set", "with": { "field": "mute" } } },
                { "widget": "button", "id": "reset", "text": { "Glyph": "Reset" },
                  "on_press": { "verb": "audio_press", "with": { "field": "reset" } } }
            ] }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "audio".into(),
    });
    frames(&mut app, SETTLE_FRAMES);
    app
}

fn node(app: &mut App, id: &str) -> Entity {
    let mut query = app.world_mut().query::<(Entity, &ViewNodeOrigin)>();
    query
        .iter(app.world())
        .find(|(_, origin)| origin.id.as_deref() == Some(id))
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("no node with the id {id}"))
}

fn centre(app: &App, entity: Entity) -> Vec2 {
    app.world()
        .get::<UiGlobalTransform>(entity)
        .unwrap_or_else(|| panic!("{entity} is not placed"))
        .translation
}

fn pointer(app: &mut App, at: Vec2, action: PointerAction) {
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap_or_else(|error| panic!("no primary window: {error}"));
    let target = WindowRef::Entity(window)
        .normalize(None)
        .map(NormalizedRenderTarget::Window)
        .unwrap_or_else(|| panic!("the window does not normalise"));
    app.world_mut().write_message(PointerInput::new(
        PointerId::Mouse,
        Location {
            target,
            position: at,
        },
        action,
    ));
    frames(app, SETTLE_FRAMES);
}

fn finals(app: &App, field: &str) -> Vec<(Value, Value)> {
    app.world()
        .resource::<Calls>()
        .0
        .iter()
        .filter(|call| call.args.get("field") == Some(&json!(field)))
        .map(|call| {
            (
                call.args.get("value").cloned().unwrap_or(Value::Null),
                call.args.get("is_final").cloned().unwrap_or(Value::Null),
            )
        })
        .collect()
}

#[test]
fn a_sliders_drag_calls_the_verb_with_is_final_false_for_each_step_and_true_once_at_the_end() {
    let mut app = panel_app();
    let slider = node(&mut app, "volume");
    let from = centre(&app, slider);
    let to = from + Vec2::new(DRAG_PX, 0.0);
    let half = from.lerp(to, 0.5);
    pointer(&mut app, from, PointerAction::Move { delta: Vec2::ZERO });
    pointer(&mut app, from, PointerAction::Press(PointerButton::Primary));
    pointer(&mut app, half, PointerAction::Move { delta: half - from });
    pointer(&mut app, to, PointerAction::Move { delta: to - half });
    pointer(&mut app, to, PointerAction::Release(PointerButton::Primary));

    let seen = finals(&app, "volume");
    assert!(seen.len() >= 3, "a press and a drag in steps: {seen:?}");
    for (value, is_final) in &seen {
        assert!(value.is_number(), "the value is still passed: {seen:?}");
        assert!(is_final.is_boolean(), "is_final is a JSON bool: {seen:?}");
    }
    let (last, held) = seen.split_last().unwrap_or_else(|| panic!("no call"));
    assert_eq!(last.1, json!(true), "the drag ends final: {seen:?}");
    assert!(
        held.iter().all(|(_, is_final)| *is_final == json!(false)),
        "every step before the end is not final: {seen:?}"
    );
}

#[test]
fn a_toggles_change_calls_the_verb_with_is_final_true() {
    let mut app = panel_app();
    let toggle = node(&mut app, "mute");
    let at = centre(&app, toggle);
    pointer(&mut app, at, PointerAction::Move { delta: Vec2::ZERO });
    pointer(&mut app, at, PointerAction::Press(PointerButton::Primary));
    pointer(&mut app, at, PointerAction::Release(PointerButton::Primary));
    let seen = finals(&app, "mute");
    assert_eq!(seen, [(json!(true), json!(true))], "one final change");
}

#[test]
fn a_press_verbs_arguments_are_unchanged() {
    let mut app = panel_app();
    let button = node(&mut app, "reset");
    app.world_mut()
        .commands()
        .trigger(bevy::ui_widgets::Activate { entity: button });
    frames(&mut app, 2);
    let calls = &app.world().resource::<Calls>().0;
    let press: Vec<_> = calls
        .iter()
        .filter(|call| call.args.get("field") == Some(&json!("reset")))
        .collect();
    assert_eq!(press.len(), 1);
    assert!(
        !press[0].args.contains_key("is_final"),
        "a press carries no is_final: {:?}",
        press[0].args
    );
}
