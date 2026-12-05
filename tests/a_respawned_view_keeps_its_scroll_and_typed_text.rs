//! Hot respawn: a changed `ViewDefs` entry rebuilds its roots and carries what a person entered.

#![cfg(feature = "views")]

use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;
use bevy::ui::Selected;
use bevy_gooey::*;
use serde_json::{Value, json};

use crate::view_support::{app, frames, view};

fn def(title: &str) -> Value {
    json!({
        "version": 1,
        "root": { "widget": "column", "children": [
            { "widget": "heading", "text": { "Glyph": title } },
            { "widget": "list", "id": "pane", "props": { "rows": 3.0 }, "children": [
                { "widget": "label", "text": { "Glyph": "row" } }
            ] },
            { "widget": "text_input", "id": "name", "text": { "Glyph": "Name" } },
            { "widget": "split", "id": "divide", "children": [
                { "widget": "label", "text": { "Glyph": "left" } },
                { "widget": "label", "text": { "Glyph": "right" } }
            ] },
            { "widget": "button", "id": "pick", "text": { "Glyph": "Pick" } },
            { "widget": "section", "id": "more", "props": { "open": false }, "text": { "Glyph": "More" },
              "children": [ { "widget": "label", "text": { "Glyph": "inside" } } ] }
        ] }
    })
}

fn node(app: &mut App, id: &str) -> Entity {
    let mut query = app.world_mut().query::<(Entity, &ViewNodeOrigin)>();
    query
        .iter(app.world())
        .find(|(_, origin)| origin.id.as_deref() == Some(id))
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("no node with the id {id}"))
}

fn started() -> App {
    let mut app = app();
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

#[test]
fn a_respawned_view_keeps_its_scroll_and_typed_text() {
    let mut app = started();
    let (pane, name) = (node(&mut app, "pane"), node(&mut app, "name"));
    app.world_mut()
        .entity_mut(pane)
        .insert(ScrollPosition(Vec2::new(0.0, 40.0)));
    app.world_mut()
        .entity_mut(name)
        .insert(TextInputValue("typed".into()));
    frames(&mut app, 2);

    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def("Two")));
    frames(&mut app, 3);

    let (new_pane, new_name) = (node(&mut app, "pane"), node(&mut app, "name"));
    assert_ne!(new_pane, pane, "the view was respawned");
    assert_ne!(new_name, name);
    assert_eq!(
        app.world().get::<ScrollPosition>(new_pane).map(|s| s.0),
        Some(Vec2::new(0.0, 40.0))
    );
    assert_eq!(
        app.world()
            .get::<TextInputValue>(new_name)
            .map(|v| v.0.as_str()),
        Some("typed")
    );
}

#[test]
fn a_respawn_carries_the_split_the_selection_the_open_section_and_the_focus_to_the_same_id() {
    let mut app = started();
    let (divide, pick, more, name) = (
        node(&mut app, "divide"),
        node(&mut app, "pick"),
        node(&mut app, "more"),
        node(&mut app, "name"),
    );
    app.world_mut()
        .entity_mut(divide)
        .insert(SplitFraction(0.3));
    app.world_mut().entity_mut(pick).insert(Selected);
    app.world_mut().entity_mut(more).insert(SectionOpen(true));
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(name, FocusCause::Navigated);
    frames(&mut app, 2);

    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def("Two")));
    frames(&mut app, 3);

    let (divide, pick, more, name_now) = (
        node(&mut app, "divide"),
        node(&mut app, "pick"),
        node(&mut app, "more"),
        node(&mut app, "name"),
    );
    assert_eq!(
        app.world().get::<SplitFraction>(divide),
        Some(&SplitFraction(0.3))
    );
    assert!(app.world().get::<Selected>(pick).is_some());
    assert_eq!(
        app.world().get::<SectionOpen>(more),
        Some(&SectionOpen(true))
    );
    // The text row hands focus to its field, a child of the node.
    let mut focused = app.world().resource::<InputFocus>().get();
    while let Some(entity) = focused {
        if entity == name_now {
            break;
        }
        focused = app.world().get::<ChildOf>(entity).map(ChildOf::parent);
    }
    assert_eq!(
        focused,
        Some(name_now),
        "focus moves into the new node of the same id"
    );
    assert_ne!(name_now, name);
}

#[test]
fn a_respawn_waits_while_a_hold_is_in_progress_and_then_happens() {
    let mut app = app();
    // With motion off a hold unwinds at once; on, it unwinds over a fraction of a second.
    app.insert_resource(MotionSettings::default());
    let mut hold_def = def("One");
    hold_def["root"]["children"]
        .as_array_mut()
        .expect("children")
        .push(
            json!({ "widget": "hold_button", "id": "danger", "props": { "seconds": 2.0 },
                "text": { "Glyph": "Delete" } }),
        );
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(hold_def.clone()));
    app.world_mut().spawn(ViewRoot {
        view: "tools".into(),
    });
    frames(&mut app, 3);
    let danger = node(&mut app, "danger");
    let heading = {
        let mut query = app.world_mut().query::<(Entity, &ViewNodeOrigin)>();
        query
            .iter(app.world())
            .find(|(_, origin)| origin.path == "root.children[0]")
            .map(|(entity, _)| entity)
            .expect("heading")
    };
    app.world_mut().entity_mut(danger).insert(HoldProgress(0.5));

    hold_def["root"]["children"][0]["text"] = json!({ "Glyph": "Two" });
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(hold_def));
    frames(&mut app, 3);
    assert!(
        app.world().get_entity(heading).is_ok(),
        "nothing is respawned while a hold is in progress"
    );

    app.world_mut().entity_mut(danger).insert(HoldProgress(0.0));
    frames(&mut app, 3);
    assert!(
        app.world().get_entity(heading).is_err(),
        "the respawn happens once the hold has ended"
    );
}

#[test]
fn a_changed_view_that_check_refuses_leaves_the_view_as_it_was() {
    let mut app = started();
    let name = node(&mut app, "name");
    let mut broken = def("Two");
    broken["root"]["children"][0]["widget"] = json!("headin");
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(broken));
    frames(&mut app, 3);
    assert_eq!(
        node(&mut app, "name"),
        name,
        "the old tree is still the one drawn"
    );

    // A later good definition respawns it.
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("tools".into(), view(def("Three")));
    frames(&mut app, 3);
    assert_ne!(node(&mut app, "name"), name);
}
