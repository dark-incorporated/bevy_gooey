//! `label` takes a `role` prop, so a card's name can be a `ButtonText` in the view (#140).

#![cfg(feature = "views")]

use crate::view_support::{app, by_path, frames, view};
use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::json;

fn roles(widget: serde_json::Value) -> (Option<Role>, Option<Role>) {
    let mut app = app();
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "page".into(),
        view(json!({ "version": 1, "root": { "widget": "column", "children": [widget] } })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "page".into(),
    });
    frames(&mut app, 3);
    let label = by_path(&mut app)["root.children[0]"];
    let world = app.world();
    (
        world.get::<Role>(label).cloned(),
        world.get::<Text>(label).map(|_| Role::Label),
    )
}

#[test]
fn a_label_with_a_role_wears_it() {
    let (role, text) = roles(json!({
        "widget": "label", "props": { "role": "ButtonText" }, "text": { "Glyph": "agent_view" }
    }));
    assert_eq!(role, Some(Role::ButtonText));
    assert!(text.is_some(), "it is still the label's text");
}

#[test]
fn a_label_with_no_role_is_a_label() {
    let (role, _) = roles(json!({ "widget": "label", "text": { "Glyph": "Name" } }));
    assert_eq!(role, Some(Role::Label));
}

#[test]
fn a_role_that_is_not_a_text_role_is_refused_at_the_prop() {
    let problems = check(
        &view(json!({
            "version": 1,
            "root": { "widget": "label", "props": { "role": "Panel" }, "text": { "Glyph": "a" } }
        })),
        &ViewRegistry::gooey(),
        &ViewWords::default(),
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.props");
    assert!(
        problems[0].message.contains("Panel"),
        "{}",
        problems[0].message
    );
}
