//! A view is a tree of registered widgets: spawning a `ViewRoot` builds the tree its `ViewDef` names,
//! each node with its classes, its unit marks and its origin (the view, the path and the id).

#![cfg(feature = "views")]

use crate::view_support::{app, by_path, frames, view};
use bevy::prelude::*;
use bevy_gooey::*;
use serde_json::json;

/// A unit mark a host registers.
#[derive(Component, Default)]
struct Urgent;

fn registered(app: &mut App) {
    app.world_mut()
        .resource_mut::<ViewRegistry>()
        .mark::<Urgent>("urgent");
}

#[test]
fn a_view_spawns_the_tree_it_names() {
    let mut app = app();
    registered(&mut app);
    app.world_mut()
        .resource_mut::<ViewWords>()
        .0
        .insert("tools.title".into(), "Tools".into());
    app.world_mut().resource_mut::<ViewDefs>().0.insert(
        "tools".into(),
        view(json!({
            "version": 1,
            "root": {
                "widget": "column", "id": "top", "class": "card  dense", "props": { "gap": 1.0 },
                "children": [
                    { "widget": "heading", "text": { "Word": "tools.title" } },
                    { "widget": "button", "id": "go", "class": "primary", "mark": ["urgent"],
                      "text": { "Glyph": "▸" } }
                ]
            }
        })),
    );
    app.world_mut().spawn(ViewRoot {
        view: "tools".into(),
    });
    frames(&mut app, 2);

    let nodes = by_path(&mut app);
    assert_eq!(
        nodes.keys().map(String::as_str).collect::<Vec<_>>(),
        ["root", "root.children[0]", "root.children[1]"]
    );
    let world = app.world();

    let column = nodes["root"];
    assert_eq!(
        world.get::<StyleClass>(column).unwrap().0,
        ["card", "dense"]
    );
    let origin = world.get::<ViewNodeOrigin>(column).unwrap();
    assert_eq!(origin.view, "tools");
    assert_eq!(origin.id.as_deref(), Some("top"));
    assert_eq!(origin.item_key, None);
    let children = world.get::<Children>(column).unwrap();
    assert_eq!(
        children.len(),
        2,
        "the column's own children are the two nodes"
    );
    assert_eq!(children[0], nodes["root.children[0]"]);
    assert_eq!(children[1], nodes["root.children[1]"]);

    let heading = nodes["root.children[0]"];
    assert_eq!(world.get::<Text>(heading).unwrap().0, "Tools");
    assert!(world.get::<StyleClass>(heading).is_none());

    let button = nodes["root.children[1]"];
    assert_eq!(world.get::<StyleClass>(button).unwrap().0, ["primary"]);
    assert!(
        world.get::<Urgent>(button).is_some(),
        "the unit mark is on the node"
    );
    assert!(world.get::<Urgent>(column).is_none());
    assert_eq!(
        world.get::<ViewNodeOrigin>(button).unwrap().id.as_deref(),
        Some("go")
    );
    let words: Vec<String> = world
        .get::<Children>(button)
        .unwrap()
        .iter()
        .filter_map(|child| world.get::<Text>(child).map(|text| text.0.clone()))
        .collect();
    assert_eq!(words, ["▸"], "a glyph is the button's words");
}

#[test]
fn a_view_reads_as_yaml_with_tagged_words() {
    let yaml = "
version: 1
root:
  widget: row
  props: { gap: 0.5 }
  children:
    - widget: label
      text: !Word tools.title
    - widget: label
      text: !Bind tools_state.name
    - widget: label
      text: !Format { word: tools.count, args: { n: tools_state.total } }
    - widget: label
      text: !Glyph \"▸\"
";
    let def: ViewDef = serde_yaml_ng::from_str(yaml).expect("the YAML is a ViewDef");
    let texts: Vec<&ViewText> = def
        .root
        .children
        .iter()
        .filter_map(|node| node.text.as_ref())
        .collect();
    assert_eq!(texts.len(), 4);
    assert_eq!(texts[0], &ViewText::Word("tools.title".into()));
    assert_eq!(texts[1], &ViewText::Bind("tools_state.name".into()));
    assert_eq!(
        texts[2],
        &ViewText::Format {
            word: "tools.count".into(),
            args: [("n".to_owned(), "tools_state.total".to_owned())].into()
        }
    );
    assert_eq!(texts[3], &ViewText::Glyph("▸".into()));
    let round: ViewDef = serde_yaml_ng::from_str(&serde_yaml_ng::to_string(&def).unwrap()).unwrap();
    assert_eq!(round, def, "a view survives a round trip through YAML");
}

#[test]
fn a_view_with_a_field_it_does_not_know_does_not_parse() {
    let yaml = "
version: 1
root:
  widget: row
  colour: red
";
    let error = serde_yaml_ng::from_str::<ViewDef>(yaml)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("colour"),
        "the error names the field: {error}"
    );
}

#[test]
fn a_view_puts_children_in_the_slot_of_a_container_and_every_node_is_checked() {
    let mut app = app();
    let def = view(json!({
        "version": 1,
        "root": { "widget": "column", "children": [
            { "widget": "section", "id": "opts", "props": { "open": true }, "text": { "Glyph": "Options" },
              "children": [
                { "widget": "toggle", "props": { "on": true }, "text": { "Glyph": "Sound" } },
                { "widget": "slider", "props": { "value": 3.0, "min": 0.0, "max": 10.0 },
                  "text": { "Glyph": "Volume" } },
                { "widget": "choice", "props": { "options": ["a", "b"], "selected": 1 },
                  "text": { "Glyph": "Pick" } },
                { "widget": "text_input", "props": { "value": "hi" }, "text": { "Glyph": "Name" } },
                { "widget": "led", "props": { "state": "Live" }, "text": { "Glyph": "Link" } }
              ] },
            { "widget": "split", "props": { "axis": "Vertical" }, "children": [
                { "widget": "label", "text": { "Glyph": "top" } },
                { "widget": "label", "text": { "Glyph": "bottom" } }
            ] },
            { "widget": "list", "props": { "rows": 3.0 }, "children": [
                { "widget": "list_row" }
            ] },
            { "widget": "placed", "props": { "left": 4.0, "top": 8.0 } },
            { "widget": "sized", "props": { "width": { "Px": 120.0 }, "height": { "Percent": 50.0 } } },
            { "widget": "row_with", "props": { "gap": 0.5, "align": "Center", "wrap": "Wrap" } },
            { "widget": "color_field", "props": { "value": "#ff8800" }, "text": { "Glyph": "Tint" } },
            { "widget": "binding", "props": { "value": { "Key": "Space" } }, "text": { "Glyph": "Jump" } }
        ] }
    }));
    let registry = ViewRegistry::gooey();
    assert_eq!(check(&def, &registry, &ViewWords::default()), []);
    app.world_mut()
        .resource_mut::<ViewDefs>()
        .0
        .insert("mixed".into(), def);
    app.world_mut().spawn(ViewRoot {
        view: "mixed".into(),
    });
    frames(&mut app, 3);

    let nodes = by_path(&mut app);
    let world = app.world();
    let parent_of = |path: &str| world.get::<ChildOf>(nodes[path]).unwrap().parent();
    let role_of = |entity: Entity| *world.get::<Role>(entity).unwrap();

    // A section's children are in its body, a split's in its panes, a list's in its rows.
    let toggle_parent = parent_of("root.children[0].children[0]");
    assert_eq!(role_of(toggle_parent), Role::SectionBody);
    assert_eq!(parent_of("root.children[0].children[4]"), toggle_parent);
    let top = parent_of("root.children[1].children[0]");
    let bottom = parent_of("root.children[1].children[1]");
    assert_eq!(role_of(top), Role::SplitPane);
    assert_eq!(role_of(bottom), Role::SplitPane);
    assert_ne!(top, bottom, "each child of a split is in a pane of its own");
    assert_eq!(
        role_of(parent_of("root.children[2].children[0]")),
        Role::ListRows
    );
    // A widget with no slot holds its children itself.
    assert_eq!(parent_of("root.children[0]"), nodes["root"]);
}
