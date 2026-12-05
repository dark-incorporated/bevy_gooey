//! A `hint` prop on `text_input` names a word: the muted words a field shows while it is empty (#140).

#![cfg(feature = "views")]

use crate::view_support::{app, by_path, frames, view};
use bevy_gooey::*;
use serde_json::json;

fn def() -> ViewDef {
    view(json!({
        "version": 1,
        "root": { "widget": "text_input", "props": { "hint": "page.name_hint" },
                  "text": { "Glyph": "Name" } }
    }))
}

#[test]
fn a_text_input_shows_the_word_its_hint_names_and_follows_a_new_one() {
    let mut app = app();
    app.world_mut()
        .resource_mut::<ViewWords>()
        .0
        .insert("page.name_hint".into(), "Enter a name".into());
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("page".into(), def());
    app.world_mut().spawn(ViewRoot {
        view: "page".into(),
    });
    frames(&mut app, 3);

    let field = by_path(&mut app)["root"];
    assert_eq!(
        app.world().get::<TextHint>(field),
        Some(&TextHint("Enter a name".into()))
    );

    app.world_mut()
        .resource_mut::<ViewWords>()
        .0
        .insert("page.name_hint".into(), "Nom".into());
    frames(&mut app, 2);
    assert_eq!(
        app.world().get::<TextHint>(field),
        Some(&TextHint("Nom".into())),
        "a changed word is written to the same field"
    );
}

#[test]
fn a_text_input_without_a_hint_has_none() {
    let mut app = app();
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "page".into(),
        view(json!({
            "version": 1,
            "root": { "widget": "text_input", "text": { "Glyph": "Name" } }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "page".into(),
    });
    frames(&mut app, 3);
    let field = by_path(&mut app)["root"];
    assert!(app.world().get::<TextHint>(field).is_none());
}

#[test]
fn a_hint_that_names_no_word_is_refused_at_the_prop() {
    let mut words = ViewWords::default();
    words.0.insert("page.name".into(), "Name".into());
    let problems = check(
        &view(json!({
            "version": 1,
            "root": { "widget": "text_input", "props": { "hint": "page.nam" },
                      "text": { "Glyph": "Name" } }
        })),
        &ViewRegistry::gooey(),
        &words,
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.props.hint");
    assert_eq!(problems[0].nearest, ["page.name"]);
}

#[test]
fn a_hint_on_a_widget_that_takes_none_is_refused() {
    let problems = check(
        &view(json!({
            "version": 1,
            "root": { "widget": "number_field", "props": { "hint": "page.name" },
                      "text": { "Glyph": "Speed" } }
        })),
        &ViewRegistry::gooey(),
        &ViewWords::default(),
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].path, "root.props.hint");
}
