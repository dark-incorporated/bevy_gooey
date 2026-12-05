//! `button_box_with` takes the props of `row_with`, so a card that is a button (a picture over three
//! lines, stretched a card wide) is said in the view (#140).

#![cfg(feature = "views")]

use crate::view_support::{app, by_path, frames, view};
use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::json;

#[test]
fn a_button_box_with_a_layout_is_a_button_laid_out_by_it() {
    let mut app = app();
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "page".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "button_box_with",
                "props": { "gap": 0.5, "direction": "Column", "align": "Stretch" },
                "children": [
                    { "widget": "fill_text", "text": { "Glyph": "agent_view" } },
                    { "widget": "count_text", "text": { "Glyph": "12 problems" } }
                ] }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "page".into(),
    });
    frames(&mut app, 3);

    let card = by_path(&mut app)["root"];
    let world = app.world();
    assert_eq!(world.get::<Role>(card), Some(&Role::Button));
    assert!(world.get::<bevy::ui_widgets::Button>(card).is_some());
    assert_eq!(
        world.get::<RowLayout>(card),
        Some(&RowLayout {
            align: Some(AlignItems::Stretch),
            direction: Some(FlexDirection::Column),
            ..default()
        })
    );
    assert_eq!(world.get::<LayoutGap>(card), Some(&LayoutGap(0.5)));
    let node = world.get::<Node>(card).expect("a node");
    assert_eq!(node.flex_direction, FlexDirection::Column, "laid out");
    assert_eq!(node.align_items, AlignItems::Stretch);
}

#[test]
fn a_plain_button_box_keeps_its_row() {
    let mut app = app();
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "page".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "button_box", "children": [
                { "widget": "fill_text", "text": { "Glyph": "a" } }
            ] }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "page".into(),
    });
    frames(&mut app, 3);
    let card = by_path(&mut app)["root"];
    assert!(app.world().get::<RowLayout>(card).is_none());
}

#[test]
fn a_button_box_with_an_unknown_prop_is_refused_at_the_prop() {
    let problems = check(
        &view(json!({
            "version": 1,
            "root": { "widget": "button_box_with", "props": { "gap": 1.0, "dirction": "Column" } }
        })),
        &ViewRegistry::gooey(),
        &ViewWords::default(),
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.props.dirction");
}
