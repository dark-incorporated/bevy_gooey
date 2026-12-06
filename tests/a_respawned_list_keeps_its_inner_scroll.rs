//! Hot respawn: a `list` keeps its scroll on an inner `ListView` child with no node id, and a
//! respawn carries it to the rebuilt list's scroller.

#![cfg(feature = "views")]

use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::{Value, json};

use crate::view_support::{app, frames, view};

#[derive(Resource)]
struct Tools(Value);

const ROWS: usize = 40;

fn rows() -> Vec<Value> {
    (0..ROWS)
        .map(|_| json!({ "widget": "label", "text": { "Glyph": "row" } }))
        .collect()
}

fn def(title: &str) -> Value {
    json!({
        "version": 1,
        "root": { "widget": "column", "children": [
            { "widget": "heading", "text": { "Glyph": title } },
            { "widget": "list", "id": "pane", "props": { "rows": 3.0 }, "children": rows() },
            { "widget": "column", "for": "tools_state.items", "key": "item.id", "children": [
                { "widget": "list", "id": "inner", "props": { "rows": 3.0 }, "children": rows() }
            ] },
            { "widget": "label", "id": "plain", "text": { "Glyph": "no scroller" } }
        ] }
    })
}

fn started() -> App {
    let mut app = app();
    app.insert_resource(Tools(json!({ "items": [{ "id": "a" }, { "id": "b" }] })));
    app.add_view_source("tools_state", |tools: Res<Tools>| tools.0.clone());
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def("One")));
    app.world_mut().spawn(ViewRoot {
        view: "tools".into(),
    });
    frames(&mut app, 3);
    app
}

/// The list widgets with this id (one per `for` item), with the item's key.
fn lists(app: &mut App, id: &str) -> Vec<(Option<String>, Entity)> {
    let mut query = app.world_mut().query::<(Entity, &ViewNodeOrigin)>();
    let mut found: Vec<_> = query
        .iter(app.world())
        .filter(|(_, origin)| origin.id.as_deref() == Some(id))
        .map(|(entity, origin)| (origin.item_key.clone(), entity))
        .collect();
    found.sort();
    found
}

/// The `ListView` scrollers under `list`, in tree order.
fn scrollers(app: &App, list: Entity) -> Vec<Entity> {
    let world = app.world();
    let mut found = Vec::new();
    let mut stack = vec![list];
    while let Some(entity) = stack.pop() {
        if world.get::<ListView>(entity).is_some() {
            found.push(entity);
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    found
}

fn only_scroller(app: &App, list: Entity) -> Entity {
    let found = scrollers(app, list);
    assert_eq!(found.len(), 1, "a list has one scroller");
    found[0]
}

fn set_scroll(app: &mut App, scroller: Entity, y: f32) {
    app.world_mut()
        .entity_mut(scroller)
        .insert(ScrollPosition(Vec2::new(0.0, y)));
}

fn scroll_of(app: &App, scroller: Entity) -> Option<Vec2> {
    app.world().get::<ScrollPosition>(scroller).map(|s| s.0)
}

#[test]
fn a_respawn_puts_a_lists_inner_scroll_on_the_rebuilt_scroller() {
    let mut app = started();
    let pane = lists(&mut app, "pane")[0].1;
    let scroller = only_scroller(&app, pane);
    assert_ne!(scroller, pane, "the scroller is an inner child with no id");
    set_scroll(&mut app, scroller, 23.0);
    frames(&mut app, 2);

    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def("Two")));
    frames(&mut app, 3);

    let new_pane = lists(&mut app, "pane")[0].1;
    assert_ne!(new_pane, pane, "the view was respawned");
    let new_scroller = only_scroller(&app, new_pane);
    assert_eq!(scroll_of(&app, new_scroller), Some(Vec2::new(0.0, 23.0)));
}

#[test]
fn each_item_of_a_for_keeps_its_own_lists_scroll() {
    let mut app = started();
    let inner = lists(&mut app, "inner");
    assert_eq!(inner.len(), 2);
    for (offset, (_, list)) in [11.0, 37.0].into_iter().zip(&inner) {
        let scroller = only_scroller(&app, *list);
        set_scroll(&mut app, scroller, offset);
    }
    frames(&mut app, 2);

    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def("Two")));
    frames(&mut app, 3);

    let rebuilt = lists(&mut app, "inner");
    assert_eq!(rebuilt.len(), 2);
    for ((key, new_list), (old_key, offset)) in rebuilt
        .iter()
        .zip([(inner[0].0.clone(), 11.0), (inner[1].0.clone(), 37.0)])
    {
        assert_eq!(*key, old_key);
        let scroller = only_scroller(&app, *new_list);
        assert_eq!(
            scroll_of(&app, scroller),
            Some(Vec2::new(0.0, offset)),
            "item {key:?}"
        );
    }
}

#[test]
fn a_widget_with_no_inner_scroller_is_carried_as_before() {
    let mut app = started();
    let plain = lists(&mut app, "plain")[0].1;
    assert!(scrollers(&app, plain).is_empty());
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def("Two")));
    frames(&mut app, 3);
    let new_plain = lists(&mut app, "plain")[0].1;
    assert_ne!(new_plain, plain);
    assert!(scrollers(&app, new_plain).is_empty());
    assert_eq!(scroll_of(&app, new_plain), Some(Vec2::ZERO));
}
