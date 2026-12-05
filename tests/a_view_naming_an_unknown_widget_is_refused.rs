//! `check` is the gate before anything spawns: it names every problem by its path, and for a name
//! that is not registered it answers the nearest registered names and the valid ones.

#![cfg(feature = "views")]

use crate::view_support::{app, frames, view};
use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::json;

fn problems_of(json: serde_json::Value) -> Vec<ViewProblem> {
    let registry = ViewRegistry::gooey();
    check(&view(json), &registry, &ViewWords::default())
}

#[test]
fn a_view_naming_an_unknown_widget_is_refused() {
    let problems = problems_of(json!({
        "version": 1,
        "root": { "widget": "column", "children": [
            { "widget": "label", "text": { "Glyph": "a" } },
            { "widget": "buton", "text": { "Glyph": "b" } }
        ] }
    }));
    assert_eq!(problems.len(), 1, "{problems:?}");
    let problem = &problems[0];
    assert_eq!(problem.path, "root.children[1].widget");
    assert!(problem.message.contains("buton"), "{}", problem.message);
    assert_eq!(problem.nearest.len(), 5);
    assert_eq!(
        problem.nearest[0], "button",
        "the nearest by edit distance comes first"
    );
    let registry = ViewRegistry::gooey();
    assert_eq!(problem.valid, registry.widget_names());
}

#[test]
fn a_view_with_an_unknown_prop_is_refused_at_the_prop() {
    let problems = problems_of(json!({
        "version": 1,
        "root": { "widget": "column", "children": [
            { "widget": "label", "text": { "Glyph": "a" } },
            { "widget": "row", "props": { "gap": 1.0, "gapp": 2.0 } }
        ] }
    }));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.children[1].props.gapp");
    assert!(
        problems[0].message.contains("gapp"),
        "{}",
        problems[0].message
    );
}

#[test]
fn a_view_with_a_bad_class_a_bad_mark_or_a_repeated_id_is_refused_by_path() {
    let problems = problems_of(json!({
        "version": 1,
        "root": { "widget": "column", "id": "top", "children": [
            { "widget": "row", "class": "Card ok", "mark": ["nope"] },
            { "widget": "row", "id": "top" }
        ] }
    }));
    let paths: Vec<&str> = problems.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "root.children[0].class",
            "root.children[0].mark[0]",
            "root.children[1].id"
        ],
        "{problems:?}"
    );
}

#[test]
fn a_view_with_a_binding_that_looks_like_an_expression_is_refused() {
    let problems = problems_of(json!({
        "version": 1,
        "root": { "widget": "label", "text": { "Bind": "tools_state.count + 1" } }
    }));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.text");
    assert!(
        problems[0]
            .message
            .contains("a binding is a path: add a source or a verb in Rust"),
        "{}",
        problems[0].message
    );
}

#[test]
fn a_view_that_check_refuses_spawns_nothing() {
    let mut app = app();
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "bad".into(),
        view(json!({ "version": 1, "root": { "widget": "buton", "text": { "Glyph": "x" } } })),
    );
    app.world_mut().spawn(ViewRoot { view: "bad".into() });
    frames(&mut app, 2);
    let mut nodes = app.world_mut().query::<&ViewNodeOrigin>();
    assert_eq!(nodes.iter(app.world()).count(), 0);
}

#[test]
fn a_view_binding_a_mark_that_is_not_a_data_mark_is_refused() {
    let problems = problems_of(json!({
        "version": 1,
        "root": { "widget": "row", "mark_bind": { "danger_level": "tools_state.level" } }
    }));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.mark_bind.danger_level");
    assert!(problems[0].valid.is_empty(), "no data mark is registered");
}

#[test]
fn a_view_naming_a_word_that_is_not_there_is_refused_with_the_words_of_its_area() {
    let registry = ViewRegistry::gooey();
    let mut words = ViewWords::default();
    for (key, text) in [
        ("tools.title", "Tools"),
        ("tools.subtitle", "More"),
        ("misc.x", "x"),
    ] {
        words.0.insert(key.into(), text.into());
    }
    let def = view(json!({
        "version": 1,
        "root": { "widget": "heading", "text": { "Word": "tools.titel" } }
    }));
    let problems = check(&def, &registry, &words);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.text");
    assert_eq!(problems[0].nearest[0], "tools.title");
    assert_eq!(problems[0].valid, ["tools.subtitle", "tools.title"]);
}
