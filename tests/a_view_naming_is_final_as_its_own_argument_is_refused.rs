//! `is_final` is passed by the engine to an `on_change` verb, so a `bind` or `with` key of that name
//! would be shadowed: `check` refuses it at its path.

#![cfg(feature = "views")]

use bevy_gooey::*;
use serde_json::json;

use crate::view_support::view;

fn problems_of(action: serde_json::Value, field: &str) -> Vec<ViewProblem> {
    let mut registry = ViewRegistry::gooey();
    registry.source("audio_state");
    registry.verb("audio_set");
    let mut node = json!({
        "widget": "slider", "id": "volume", "text": { "Glyph": "Volume" },
        "props": { "value": 0.5, "min": 0.0, "max": 1.0 },
        "value": "audio_state.volume",
    });
    node[field] = action;
    check(
        &view(json!({ "version": 1, "root": { "widget": "column", "children": [node] } })),
        &registry,
        &ViewWords::default(),
    )
}

#[test]
fn a_with_key_called_is_final_on_an_on_change_is_refused_at_its_path() {
    let problems = problems_of(
        json!({ "verb": "audio_set", "with": { "is_final": true } }),
        "on_change",
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.children[0].on_change.with.is_final");
    assert!(
        problems[0].message.contains("the engine passes it"),
        "{}",
        problems[0].message
    );
}

#[test]
fn a_bind_key_called_is_final_on_an_on_change_is_refused_at_its_path() {
    let problems = problems_of(
        json!({ "verb": "audio_set", "bind": { "is_final": "audio_state.volume" } }),
        "on_change",
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.children[0].on_change.bind.is_final");
}

#[test]
fn an_on_change_with_other_keys_is_accepted() {
    let problems = problems_of(
        json!({ "verb": "audio_set", "with": { "final": true } }),
        "on_change",
    );
    assert!(problems.is_empty(), "{problems:?}");
}
