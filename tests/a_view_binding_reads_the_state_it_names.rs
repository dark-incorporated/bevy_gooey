//! The refinements of bindings: `class_by`, the stub for a path that answers nothing, the checks
//! on sources, keys and placeholders.

#![cfg(feature = "views")]

use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::{Value, json};

use crate::view_support::{app, by_path, frames, view};

#[derive(Resource)]
struct Tone(Value);

fn registry() -> ViewRegistry {
    let mut registry = ViewRegistry::gooey();
    registry.source("tools_state");
    registry
}

fn problems(def: Value, words: &[(&str, &str)]) -> Vec<ViewProblem> {
    let mut all = ViewWords::default();
    for (key, text) in words {
        all.0.insert((*key).into(), (*text).into());
    }
    check(&view(def), &registry(), &all)
}

#[test]
fn class_by_gives_each_value_its_own_class_and_an_unknown_one_none() {
    let mut app = app();
    app.insert_resource(Tone(json!({ "tone": "ok" })));
    app.add_view_source("tools_state", |tone: Res<Tone>| tone.0.clone());
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "t".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "row", "class": "plate", "class_by": {
                "path": "tools_state.tone",
                "cases": { "ok": "good", "warn": "careful", "bad": "alarm", "idle": "quiet" }
            } }
        })),
    );
    app.world_mut().spawn(ViewRoot { view: "t".into() });
    frames(&mut app, 3);
    let node = by_path(&mut app)["root"];
    for (value, class) in [
        ("ok", "good"),
        ("warn", "careful"),
        ("bad", "alarm"),
        ("idle", "quiet"),
    ] {
        app.world_mut().resource_mut::<Tone>().0 = json!({ "tone": value });
        frames(&mut app, 2);
        let classes = app.world().get::<StyleClass>(node).unwrap();
        assert_eq!(classes.0, ["plate", class], "{value}");
        assert_eq!(by_path(&mut app)["root"], node, "on the same entity");
    }
    app.world_mut().resource_mut::<Tone>().0 = json!({ "tone": "mystery" });
    frames(&mut app, 2);
    assert_eq!(app.world().get::<StyleClass>(node).unwrap().0, ["plate"]);
}

#[test]
fn a_path_that_answers_nothing_draws_its_stub() {
    let mut app = app();
    app.insert_resource(Tone(json!({})));
    app.add_view_source("tools_state", |tone: Res<Tone>| tone.0.clone());
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "t".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "label", "text": { "Bind": "tools_state.missing[2].name" } }
        })),
    );
    app.world_mut().spawn(ViewRoot { view: "t".into() });
    frames(&mut app, 3);
    let node = by_path(&mut app)["root"];
    assert_eq!(
        app.world().get::<Text>(node).unwrap().0,
        "⟨tools_state.missing[2].name⟩"
    );
    // Once the source answers, the stub goes.
    app.world_mut().resource_mut::<Tone>().0 = json!({ "missing": [0, 0, { "name": "here" }] });
    frames(&mut app, 2);
    assert_eq!(app.world().get::<Text>(node).unwrap().0, "here");
}

#[test]
fn check_refuses_an_unknown_source_with_the_nearest_ones() {
    let found = problems(
        json!({ "version": 1, "root": { "widget": "label", "text": { "Bind": "tools_stat.title" } } }),
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path, "root.text");
    assert_eq!(found[0].nearest, ["tools_state"]);
    assert_eq!(found[0].valid, ["tools_state"]);
}

#[test]
fn check_refuses_a_for_with_no_key_and_an_item_outside_a_for() {
    let found = problems(
        json!({ "version": 1, "root": { "widget": "column", "for": "tools_state.items", "children": [
            { "widget": "label", "id": "row", "text": { "Bind": "item.name" } } ] } }),
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path, "root.key");
    assert!(
        found[0].message.contains("needs a `key`"),
        "{}",
        found[0].message
    );

    let found = problems(
        json!({ "version": 1, "root": { "widget": "label", "text": { "Bind": "item.name" } } }),
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path, "root.text");
    assert!(found[0].message.contains("`item` is only inside a `for`"));
}

#[test]
fn check_wants_an_id_on_a_node_with_when_and_on_what_a_for_repeats() {
    let found = problems(
        json!({ "version": 1, "root": { "widget": "column", "children": [
            { "widget": "label", "when": "tools_state.open", "text": { "Glyph": "x" } },
            { "widget": "column", "id": "list", "for": "tools_state.items", "key": "item.id",
              "children": [ { "widget": "label", "text": { "Bind": "item.name" } } ] }
        ] } }),
        &[],
    );
    let paths: Vec<_> = found.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(
        paths,
        ["root.children[0].id", "root.children[1].children[0].id"],
        "{found:?}"
    );
}

#[test]
fn check_compares_format_arguments_with_the_placeholders_in_both_directions() {
    let def = |args: Value| {
        json!({ "version": 1, "root": { "widget": "label",
            "text": { "Format": { "word": "tools.line", "args": args } } } })
    };
    let words = [("tools.line", "{done} of {all}")];
    assert_eq!(
        problems(
            def(json!({ "done": "tools_state.a", "all": "tools_state.b" })),
            &words
        ),
        []
    );
    let extra = problems(
        def(json!({ "done": "tools_state.a", "all": "tools_state.b", "more": "tools_state.c" })),
        &words,
    );
    assert_eq!(extra.len(), 1, "{extra:?}");
    assert_eq!(extra[0].path, "root.text.args.more");
    let lacking = problems(def(json!({ "done": "tools_state.a" })), &words);
    assert_eq!(lacking.len(), 1, "{lacking:?}");
    assert_eq!(lacking[0].path, "root.text.args");
    assert!(
        lacking[0].message.contains("{all}"),
        "{}",
        lacking[0].message
    );
}

#[derive(Component, serde::Deserialize, Debug, PartialEq)]
struct Level(u32);

#[test]
fn a_data_mark_and_an_anchor_follow_the_paths_they_are_bound_to() {
    let mut app = app();
    let target = app.world_mut().spawn_empty().id();
    app.insert_resource(Tone(json!({ "level": 3, "point": target.to_bits() })));
    app.add_view_source("tools_state", |tone: Res<Tone>| tone.0.clone());
    app.world_mut()
        .resource_mut::<ViewRegistry>()
        .data_mark::<Level>("level");
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "t".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "label", "text": { "Glyph": "x" },
                "mark_bind": { "level": "tools_state.level" }, "anchor": "tools_state.point" }
        })),
    );
    app.world_mut().spawn(ViewRoot { view: "t".into() });
    frames(&mut app, 3);
    let node = by_path(&mut app)["root"];
    assert_eq!(app.world().get::<Level>(node), Some(&Level(3)));
    assert!(app.world().get::<WorldAnchor>(node).is_some());
    assert!(app.world().get::<WorldAnchors>(target).is_some());

    app.world_mut().resource_mut::<Tone>().0 = json!({ "level": 4, "point": null });
    frames(&mut app, 2);
    assert_eq!(
        app.world().get::<Level>(node),
        Some(&Level(4)),
        "patched in place"
    );
    assert!(
        app.world().get::<WorldAnchor>(node).is_none(),
        "no point, no anchor"
    );
}
