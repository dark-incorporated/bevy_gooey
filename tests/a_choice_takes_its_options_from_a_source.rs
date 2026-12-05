//! `choice` and `select` take their options from a source: an `options` path to a list of strings
//! (#140).

#![cfg(feature = "views")]

use crate::view_support::{app, by_path, frames, view};
use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::{Value, json};

#[derive(Resource)]
struct Project(Value);

fn project_app(widget: &str) -> (App, Entity) {
    let mut app = app();
    app.insert_resource(Project(json!({ "maps": ["Keep", "Dungeon", "Docks"] })));
    app.add_view_source("project_state", |project: Res<Project>| project.0.clone());
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "dialog".into(),
        view(json!({
            "version": 1,
            "root": { "widget": widget, "id": "uses", "options": "project_state.maps",
                      "text": { "Glyph": "Uses pieces from" } }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "dialog".into(),
    });
    frames(&mut app, 3);
    let choice = by_path(&mut app)["root"];
    (app, choice)
}

/// The words of the options, in order, and which of them is shown.
fn options_of(app: &mut App, choice: Entity) -> Vec<(String, bool)> {
    let mut query = app.world_mut().query::<(&Role, &Text, &Visibility)>();
    let world = app.world();
    let cell = world
        .get::<Children>(choice)
        .into_iter()
        .flatten()
        .flat_map(|&child| world.get::<Children>(child).into_iter().flatten())
        .copied()
        .find(|&grand| world.get::<Role>(grand) == Some(&Role::ChoiceCell))
        .expect("the choice has its option cell");
    let order: Vec<Entity> = world
        .get::<Children>(cell)
        .into_iter()
        .flatten()
        .copied()
        .collect();
    order
        .into_iter()
        .map(|option| {
            let (role, text, visibility) = query.get(app.world(), option).unwrap();
            assert_eq!(*role, Role::ChoiceOption);
            (text.0.clone(), *visibility != Visibility::Hidden)
        })
        .collect()
}

#[test]
fn a_choice_shows_the_options_its_source_lists_and_follows_them() {
    let (mut app, choice) = project_app("choice");
    assert_eq!(
        app.world().get::<ChoiceCount>(choice),
        Some(&ChoiceCount(3))
    );
    assert_eq!(
        options_of(&mut app, choice),
        [
            ("Keep".into(), true),
            ("Dungeon".into(), false),
            ("Docks".into(), false)
        ]
    );

    app.world_mut().entity_mut(choice).insert(ChoiceValue(2));
    app.world_mut().resource_mut::<Project>().0 = json!({ "maps": ["Keep", "Docks"] });
    frames(&mut app, 3);
    assert_eq!(
        app.world().get::<ChoiceCount>(choice),
        Some(&ChoiceCount(2))
    );
    assert_eq!(
        app.world().get::<ChoiceValue>(choice),
        Some(&ChoiceValue(1)),
        "a value past the end is pulled back to the last"
    );
    assert_eq!(
        options_of(&mut app, choice),
        [("Keep".into(), false), ("Docks".into(), true)]
    );
}

#[test]
fn a_select_keeps_its_filter_list_in_step_with_its_source() {
    let (mut app, select) = project_app("select");
    assert_eq!(
        app.world().get::<Select>(select).map(Select::options),
        Some(&["Keep".to_owned(), "Dungeon".into(), "Docks".into()][..])
    );
    app.world_mut().resource_mut::<Project>().0 = json!({ "maps": ["Docks"] });
    frames(&mut app, 3);
    assert_eq!(
        app.world().get::<Select>(select).map(Select::options),
        Some(&["Docks".to_owned()][..])
    );
    assert_eq!(
        app.world().get::<ChoiceCount>(select),
        Some(&ChoiceCount(1))
    );
}

fn problems_of(node: Value) -> Vec<ViewProblem> {
    let mut registry = ViewRegistry::gooey();
    registry.source("project_state");
    check(
        &view(json!({ "version": 1, "root": node })),
        &registry,
        &ViewWords::default(),
    )
}

#[test]
fn the_options_are_literal_or_bound_never_both_and_never_neither() {
    let both = problems_of(json!({
        "widget": "choice", "options": "project_state.maps",
        "props": { "options": ["a"] }, "text": { "Glyph": "x" }
    }));
    assert_eq!(both.len(), 1, "{both:?}");
    assert_eq!(both[0].path, "root.options");

    let neither = problems_of(json!({ "widget": "select", "text": { "Glyph": "x" } }));
    assert_eq!(neither.len(), 1, "{neither:?}");
    assert_eq!(neither[0].path, "root.props.options");

    let literal = problems_of(json!({
        "widget": "choice", "props": { "options": ["a", "b"] }, "text": { "Glyph": "x" }
    }));
    assert!(literal.is_empty(), "{literal:?}");
}

#[test]
fn an_options_path_must_be_a_path_to_a_known_source_on_a_widget_that_takes_options() {
    let unknown = problems_of(json!({
        "widget": "choice", "options": "project_stat.maps", "text": { "Glyph": "x" }
    }));
    assert_eq!(unknown.len(), 1, "{unknown:?}");
    assert_eq!(unknown[0].path, "root.options");
    assert_eq!(unknown[0].nearest[0], "project_state");

    let expression = problems_of(json!({
        "widget": "choice", "options": "a + b", "text": { "Glyph": "x" }
    }));
    assert_eq!(expression.len(), 1, "{expression:?}");
    assert!(expression[0].message.contains("a binding is a path"));

    let elsewhere = problems_of(json!({
        "widget": "label", "options": "project_state.maps", "text": { "Glyph": "x" }
    }));
    assert_eq!(elsewhere.len(), 1, "{elsewhere:?}");
    assert_eq!(elsewhere[0].path, "root.options");
}
