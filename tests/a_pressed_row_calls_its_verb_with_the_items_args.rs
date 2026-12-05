//! Verbs: what a press or a change does stays Rust; the view names it and its arguments.

#![cfg(feature = "views")]

use bevy::prelude::*;
use bevy::ui_widgets::{Activate, ValueChange};
use bevy_gooey::*;
use serde_json::{Map, Value, json};

use crate::view_support::{app, frames, view};

#[derive(Resource)]
struct Tools(Value);

#[derive(Resource, Default)]
struct Calls(Vec<ViewCall>);

fn log(In(call): In<ViewCall>, mut calls: ResMut<Calls>) -> Result<(), String> {
    calls.0.push(call);
    Ok(())
}

fn fails(In(call): In<ViewCall>, mut calls: ResMut<Calls>) -> Result<(), String> {
    calls.0.push(call);
    Err("the tool is gone".into())
}

fn row_of(app: &mut App, key: &str) -> Entity {
    let mut query = app.world_mut().query::<(Entity, &ViewNodeOrigin)>();
    query
        .iter(app.world())
        .find(|(_, origin)| origin.item_key.as_deref() == Some(key))
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("no row with the key {key}"))
}

fn args(pairs: Value) -> Map<String, Value> {
    match pairs {
        Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

fn rows_app(verb: &str) -> App {
    let mut app = app();
    app.init_resource::<Calls>();
    app.insert_resource(Tools(json!({
        "items": [ { "id": "a", "name": "Alpha" }, { "id": "b", "name": "Beta" } ],
    })));
    app.add_view_source("tools_state", |tools: Res<Tools>| tools.0.clone());
    app.add_view_verb("tools_open", log);
    app.add_view_verb("tools_fail", fails);
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "tools".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "column", "children": [
                { "widget": "column", "for": "tools_state.items", "key": "item.id", "children": [
                    { "widget": "button", "id": "row", "text": { "Bind": "item.name" },
                      "on_press": { "verb": verb, "with": { "mode": "edit" },
                                    "bind": { "item_id": "item.id" } } }
                ] }
            ] }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "tools".into(),
    });
    frames(&mut app, 3);
    app
}

#[test]
fn a_pressed_row_calls_its_verb_with_the_items_args() {
    let mut app = rows_app("tools_open");
    let row = row_of(&mut app, "b");
    app.world_mut().commands().trigger(Activate { entity: row });
    frames(&mut app, 2);
    let calls = &app.world().resource::<Calls>().0;
    assert_eq!(calls.len(), 1, "one press, one call");
    assert_eq!(calls[0].node, row);
    assert_eq!(
        calls[0].args,
        args(json!({ "mode": "edit", "item_id": "b" }))
    );
}

#[test]
fn a_verb_that_answers_an_error_is_called_once_and_the_app_goes_on() {
    let mut app = rows_app("tools_fail");
    let row = row_of(&mut app, "a");
    app.world_mut().commands().trigger(Activate { entity: row });
    frames(&mut app, 2);
    assert_eq!(app.world().resource::<Calls>().0.len(), 1);
    app.world_mut().commands().trigger(Activate { entity: row });
    frames(&mut app, 2);
    assert_eq!(
        app.world().resource::<Calls>().0.len(),
        2,
        "still wired after an Err"
    );
}

#[test]
fn a_changed_input_calls_its_verb_with_the_value_and_shows_the_one_it_is_bound_to() {
    let mut app = app();
    app.init_resource::<Calls>();
    app.insert_resource(Tools(json!({ "name": "Ada" })));
    app.add_view_source("tools_state", |tools: Res<Tools>| tools.0.clone());
    app.add_view_verb("tools_set", log);
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "tools".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "text_input", "id": "name", "text": { "Glyph": "Name" },
                "value": "tools_state.name",
                "on_change": { "verb": "tools_set", "with": { "field": "name" } } }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "tools".into(),
    });
    frames(&mut app, 3);
    let node = {
        let mut query = app.world_mut().query::<(Entity, &ViewNodeOrigin)>();
        query.iter(app.world()).map(|(entity, _)| entity).next()
    }
    .expect("the input is spawned");
    assert_eq!(
        app.world()
            .get::<TextInputValue>(node)
            .map(|v| v.0.as_str()),
        Some("Ada"),
        "the bound value is shown"
    );

    app.world_mut().commands().trigger(ValueChange {
        source: node,
        value: String::from("Bo"),
        is_final: true,
    });
    frames(&mut app, 2);
    let calls = &app.world().resource::<Calls>().0;
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].args,
        args(json!({ "field": "name", "value": "Bo", "is_final": true }))
    );

    app.world_mut().resource_mut::<Tools>().0 = json!({ "name": "Cy" });
    frames(&mut app, 2);
    assert_eq!(
        app.world()
            .get::<TextInputValue>(node)
            .map(|v| v.0.as_str()),
        Some("Cy"),
        "a new value from the source is shown"
    );
}

#[test]
fn check_refuses_an_unknown_verb_and_a_value_with_no_on_change() {
    let mut registry = ViewRegistry::gooey();
    registry.source("tools_state");
    registry.verb("tools_open");
    let problems = check(
        &view(json!({
            "version": 1,
            "root": { "widget": "column", "children": [
                { "widget": "button", "id": "a", "text": { "Glyph": "x" },
                  "on_press": { "verb": "tools_opne" } },
                { "widget": "text_input", "id": "b", "text": { "Glyph": "x" },
                  "value": "tools_state.name" },
                { "widget": "label", "id": "c", "text": { "Glyph": "x" },
                  "value": "tools_state.name",
                  "on_change": { "verb": "tools_open" } }
            ] }
        })),
        &registry,
        &ViewWords::default(),
    );
    let unknown = problems
        .iter()
        .find(|p| p.path == "root.children[0].on_press.verb")
        .unwrap_or_else(|| panic!("no unknown-verb problem: {problems:?}"));
    assert_eq!(unknown.nearest[0], "tools_open");
    assert_eq!(unknown.valid, ["tools_open"]);
    let value = problems
        .iter()
        .find(|p| p.path == "root.children[1].on_change")
        .unwrap_or_else(|| panic!("no value-without-on_change problem: {problems:?}"));
    assert!(value.message.contains("`value`"), "{}", value.message);
    let label = problems
        .iter()
        .find(|p| p.path == "root.children[2].value")
        .unwrap_or_else(|| panic!("a label takes no value: {problems:?}"));
    assert!(label.message.contains("label"), "{}", label.message);
    assert_eq!(problems.len(), 3, "{problems:?}");
}
