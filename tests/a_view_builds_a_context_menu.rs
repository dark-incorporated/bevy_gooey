//! `context_menu` is a registered widget: a menu panel whose children are the view's `menu_item`s
//! and `separator`s (#140).

#![cfg(feature = "views")]

use crate::view_support::{app, by_path, frames, view};
use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::json;

#[test]
fn a_view_builds_a_context_menu_from_its_items() {
    let mut app = app();
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "menus".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "context_menu", "id": "project_menu", "children": [
                { "widget": "menu_item", "text": { "Glyph": "Rename" } },
                { "widget": "separator" },
                { "widget": "menu_item", "text": { "Glyph": "Delete" } }
            ] }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "menus".into(),
    });
    frames(&mut app, 3);

    let nodes = by_path(&mut app);
    let panel = nodes["root"];
    let world = app.world();
    assert!(
        world.get::<MenuPanel>(panel).is_some(),
        "the node is a menu panel"
    );
    assert_eq!(
        world.get::<Role>(panel),
        Some(&Role::MenuPanel),
        "and is styled as one"
    );
    let children: Vec<Entity> = world
        .get::<Children>(panel)
        .map(|children| children.iter().collect())
        .unwrap_or_default();
    assert_eq!(
        children,
        [
            nodes["root.children[0]"],
            nodes["root.children[1]"],
            nodes["root.children[2]"]
        ],
        "the view's children are the panel's own rows, in order"
    );
    assert!(world.get::<MenuItem>(children[0]).is_some());
    assert_eq!(world.get::<Role>(children[1]), Some(&Role::MenuSeparator));
    assert!(world.get::<MenuItem>(children[2]).is_some());
}

#[test]
fn a_context_menu_with_an_unknown_prop_is_refused_at_the_prop() {
    let registry = ViewRegistry::gooey();
    let problems = check(
        &view(json!({
            "version": 1,
            "root": { "widget": "context_menu", "props": { "placement": "Below" }, "children": [] }
        })),
        &registry,
        &ViewWords::default(),
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.props.placement");
}
