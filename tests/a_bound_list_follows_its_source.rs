//! Bindings: a source's change patches the tree in place, by key.

#![cfg(feature = "views")]

use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::{Value, json};

use crate::view_support::{app, by_path, frames, view};

#[derive(Resource)]
struct Tools(Value);

fn tools_app(def: Value) -> App {
    let mut app = app();
    app.insert_resource(Tools(json!({
        "title": "Tools",
        "open": true,
        "items": [
            { "id": "a", "name": "Alpha", "tone": "ok" },
            { "id": "b", "name": "Beta", "tone": "warn" },
            { "id": "c", "name": "Gamma", "tone": "bad" },
        ],
    })));
    app.add_view_source("tools_state", |tools: Res<Tools>| tools.0.clone());
    app.world_mut()
        .resource_mut::<ViewWords>()
        .0
        .insert("tools.title".into(), "Tools".into());
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def));
    app.world_mut().spawn(ViewRoot {
        view: "tools".into(),
    });
    frames(&mut app, 3);
    app
}

fn list_def() -> Value {
    json!({
        "version": 1,
        "root": { "widget": "column", "children": [
            { "widget": "heading", "id": "title", "text": { "Word": "tools.title" } },
            { "widget": "label", "id": "state", "when": "tools_state.open",
              "text": { "Bind": "tools_state.title" } },
            { "widget": "column", "for": "tools_state.items", "key": "item.id", "children": [
                { "widget": "label", "id": "row", "text": { "Bind": "item.name" } }
            ] }
        ] }
    })
}

fn rows(app: &mut App) -> Vec<(Entity, String, Option<String>)> {
    let mut query = app.world_mut().query::<(Entity, &ViewNodeOrigin, &Text)>();
    let mut rows: Vec<_> = query
        .iter(app.world())
        .filter(|(_, origin, _)| origin.path == "root.children[2].children[0]")
        .map(|(entity, origin, text)| (entity, text.0.clone(), origin.item_key.clone()))
        .collect();
    // In the order the container holds them.
    let parent = app
        .world()
        .get::<ChildOf>(rows[0].0)
        .map(ChildOf::parent)
        .unwrap_or(Entity::PLACEHOLDER);
    let order: Vec<Entity> = app
        .world()
        .get::<Children>(parent)
        .map(|children| children.iter().collect())
        .unwrap_or_default();
    rows.sort_by_key(|(entity, _, _)| order.iter().position(|e| e == entity));
    rows
}

fn set_source(app: &mut App, value: Value) {
    app.world_mut().resource_mut::<Tools>().0 = value;
    frames(app, 2);
}

#[test]
fn a_bound_list_follows_its_source() {
    let mut app = tools_app(list_def());
    let before = rows(&mut app);
    let names: Vec<_> = before.iter().map(|(_, text, _)| text.as_str()).collect();
    assert_eq!(names, ["Alpha", "Beta", "Gamma"]);
    assert_eq!(
        before.iter().map(|r| r.2.clone()).collect::<Vec<_>>(),
        [Some("a".into()), Some("b".into()), Some("c".into())]
    );

    // Gamma goes, Beta is renamed.
    set_source(
        &mut app,
        json!({ "title": "Tools", "open": true, "items": [
            { "id": "a", "name": "Alpha", "tone": "ok" },
            { "id": "b", "name": "Beta two", "tone": "warn" },
        ] }),
    );
    let after = rows(&mut app);
    assert_eq!(after.len(), 2, "one row is despawned");
    assert_eq!(after[0].0, before[0].0, "Alpha keeps its entity");
    assert_eq!(after[1].0, before[1].0, "the renamed row keeps its entity");
    assert_eq!(after[1].1, "Beta two", "and its text changed in place");
    assert!(
        app.world().get_entity(before[2].0).is_err(),
        "the row whose key went is despawned"
    );

    // A new key spawns, and order follows the list.
    set_source(
        &mut app,
        json!({ "title": "Tools", "open": true, "items": [
            { "id": "d", "name": "Delta", "tone": "ok" },
            { "id": "b", "name": "Beta two", "tone": "warn" },
            { "id": "a", "name": "Alpha", "tone": "ok" },
        ] }),
    );
    let reordered = rows(&mut app);
    let names: Vec<_> = reordered.iter().map(|(_, text, _)| text.as_str()).collect();
    assert_eq!(names, ["Delta", "Beta two", "Alpha"]);
    assert_eq!(reordered[1].0, before[1].0, "a kept key keeps its entity");
    assert_eq!(reordered[2].0, before[0].0, "also when it moves");
}

#[test]
fn a_node_with_a_false_when_does_not_exist_and_comes_back() {
    let mut app = tools_app(list_def());
    let state = by_path(&mut app)["root.children[1]"];
    set_source(
        &mut app,
        json!({ "title": "Tools", "open": false, "items": [] }),
    );
    assert!(
        app.world().get_entity(state).is_err(),
        "when false despawns it"
    );
    assert!(!by_path(&mut app).contains_key("root.children[1]"));
    set_source(
        &mut app,
        json!({ "title": "Back", "open": true, "items": [] }),
    );
    let paths = by_path(&mut app);
    let again = paths["root.children[1]"];
    let text = app.world().get::<Text>(again).map(|t| t.0.clone());
    assert_eq!(text.as_deref(), Some("Back"));
    // It stands in its own place among its siblings, not at the end.
    let parent = app.world().get::<ChildOf>(again).unwrap().parent();
    let order: Vec<Entity> = app
        .world()
        .get::<Children>(parent)
        .unwrap()
        .iter()
        .collect();
    assert_eq!(order[1], again);
}

#[test]
fn a_words_edit_redraws_a_word_and_a_format() {
    let mut def = list_def();
    def["root"]["children"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "widget": "label", "id": "count",
            "text": { "Format": { "word": "tools.count", "args": { "n": "tools_state.title" } } } }));
    let mut app = tools_app_with_words(def, &[("tools.count", "Now {n}")]);
    let paths = by_path(&mut app);
    let title = paths["root.children[0]"];
    let count = paths["root.children[3]"];
    let text = |app: &App, e: Entity| app.world().get::<Text>(e).unwrap().0.clone();
    assert_eq!(text(&app, title), "Tools");
    assert_eq!(text(&app, count), "Now Tools");
    {
        let mut words = app.world_mut().resource_mut::<ViewWords>();
        words.0.insert("tools.title".into(), "Werkzeuge".into());
        words.0.insert("tools.count".into(), "Jetzt {n}".into());
    }
    frames(&mut app, 2);
    assert_eq!(text(&app, title), "Werkzeuge");
    assert_eq!(text(&app, count), "Jetzt Tools");
    assert_eq!(
        by_path(&mut app)["root.children[0]"],
        title,
        "on the same entity"
    );
}

fn tools_app_with_words(def: Value, words: &[(&str, &str)]) -> App {
    let mut app = app();
    app.insert_resource(Tools(
        json!({ "title": "Tools", "open": true, "items": [] }),
    ));
    app.add_view_source("tools_state", |tools: Res<Tools>| tools.0.clone());
    {
        let mut all = app.world_mut().resource_mut::<ViewWords>();
        all.0.insert("tools.title".into(), "Tools".into());
        for (key, text) in words {
            all.0.insert((*key).into(), (*text).into());
        }
    }
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def));
    app.world_mut().spawn(ViewRoot {
        view: "tools".into(),
    });
    frames(&mut app, 3);
    app
}

#[test]
fn plural_words_pick_one_or_other_by_the_count() {
    let def = json!({
        "version": 1,
        "root": { "widget": "label", "id": "n",
            "text": { "Format": { "word": "tools.items", "args": { "count": "tools_state.count" } } } }
    });
    let mut app = tools_app_with_words(
        def,
        &[
            ("tools.items.one", "{count} tool"),
            ("tools.items.other", "{count} tools"),
        ],
    );
    set_source(&mut app, json!({ "count": 1 }));
    let label = by_path(&mut app)["root"];
    assert_eq!(app.world().get::<Text>(label).unwrap().0, "1 tool");
    set_source(&mut app, json!({ "count": 3 }));
    assert_eq!(app.world().get::<Text>(label).unwrap().0, "3 tools");
}
