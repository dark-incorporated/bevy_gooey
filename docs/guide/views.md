# Views

A view is a screen written as data: a tree of the catalogue's widgets, their props, their words and the classes a style sheet styles them by.
It is read from JSON or YAML (or any serde format), checked, and spawned as ordinary gooey widgets.
A tool can then change a panel without a rebuild of the program.
The module is behind the `views` feature, which brings in `serde_json` for the props.

```rust
fn chrome(mut defs: ResMut<ViewDefs>, mut commands: Commands) -> Result {
    let def: ViewDef = serde_json::from_str(r#"{
        "version": 1,
        "root": { "widget": "panel", "class": "tools", "children": [
            { "widget": "heading", "text": { "Glyph": "Tools" } },
            { "widget": "button", "id": "run", "text": { "Glyph": "Run" } }
        ] }
    }"#)?;
    defs.0.insert("tools".into(), def);
    commands.spawn(ViewRoot { view: "tools".into() });
    Ok(())
}
```

Add `GooeyViewPlugin` beside `GooeyPlugins`.
It is not part of `GooeyPlugins`, because a host that does not read views should not pay for them.

## The shape of a view

- **`ViewDef { version, root }`.** `version` is `VIEW_VERSION`; another number is refused.
- **`ViewNode`.** `widget` names a catalogue constructor by its function name (`row`, `label`, `toggle`).
  `props` are its arguments as a map, `text` its words, `id` the node's name (unique in the view, in the `class` form: lower case, digits and dashes), `class` the `StyleClass` names, `mark` the unit marks the host registered, and `children` the nodes below it.
- **`ViewText`.** `{"Glyph": "Run"}` is the words as written.
  `{"Word": "tools.title"}` is a word looked up in `ViewWords`, which is where a language lives.
- **`ViewRoot { view }`.** The entity that mounts a view.
  The view's root node is its only child, so a rebuilt view keeps the mount.

Every spawned node carries `ViewNodeOrigin { view, path }`.
The path is where the node is in the file, such as `root.children[1]`, which is also how a problem names it.

## A view is checked before it is spawned

`check(&def, &registry, &words)` returns every `ViewProblem { path, message, nearest, valid }`; an empty list means the view can be spawned.
The spawner calls it first and, if anything is wrong, logs each problem and spawns nothing: a half-built screen is never shown.
The path is the one the tool shows the author, and the answer carries what a correction needs:

- an unknown **widget** names the five nearest registered names (`buton` → `button`) and lists all valid ones;
- an unknown **prop** is named by its own path (`root.children[1].props.gapp`), because the props structs refuse fields they do not know;
- an unknown **word** gives the nearest words and the words of the same area (`tools.titel` → `tools.title`);
- a bad `id`, `class` or `mark`, a repeated `id`, a text on a widget that takes none (and the reverse), and a path that is not written as a path are refused at their own path.

A binding is a path, not an expression.
`{"Bind": "a + b"}` is refused with "a binding is a path: add a source or a verb in Rust".

## Sources and paths

A view shows data by naming a source, never by computing.
`app.add_view_source("tools_state", |tools: Res<Tools>| json!({ "title": tools.title, "items": tools.items }))` registers a system that answers a `serde_json::Value`.
A source id is one identifier, `<area>_<name>`.

A binding is a path: `<root>(.<field>|[<index>])*`.
The root is a source id, or `item` inside a `for` (the innermost item).
`tools_state.items[0].name` reads the first item's name.
Literal values exist only in `props`, `with` and `{"Glyph": ..}`.
Bindings exist only in `{"Bind": ..}`, `{"Format": {args}}`, `when`, `for`, `key`, `anchor`, `value`, `options`, `mark_bind`, `class_by` and a verb's `bind`.

Each frame, in `ViewSet::Bind` in `Update`, the sources the live views name run once.
A view whose source answered a different value, or whose words changed, is patched in place:

- **Text.** `{"Bind": path}` and `{"Format": {"word": k, "args": {name: path}}}` write the node's own `Text`, or the first `Text` below it that is not a view node, on the same entity.
- **`when`.** A bool path: the node is spawned while it is true and despawned when it is not, and it comes back in its own place among its siblings.
- **`for` and `key`.** A list path: the node is the container and its `children` are the template, repeated once per item.
  `key` is `item.<field>`, the item's identity: a kept key keeps its entities, a new key spawns, a gone key despawns, and the order follows the list.
  Each repeated node carries the key in `ViewNodeOrigin::item_key`.
- **`class_by`.** `{"path": p, "cases": {"ok": "good", "bad": "alarm"}}`: the node's classes are its literal `class` plus the case for the bound value.
  A value with no case adds none and is logged once.
- **`mark_bind`.** A data mark name to a path: the mark is set from the value when it changes.
- **`anchor`.** A path to an entity (its `Entity::to_bits` as a number): the node rides it as a `WorldAnchor`, and loses it when the path answers nothing.

A path that answers nothing at run time draws the stub `⟨tools_state.items[2].name⟩`, so it shows in a still, and is logged once per path.
It never panics and never draws an empty string.

## Words

`ViewWords` maps `area.key` to text and the host fills it.
A change to it re-resolves every `Word` and `Format` text.
A word with plural forms is stored as `<key>.one` and `<key>.other`; `{"Format": {"word": k, "args": {"count": path}}}` takes `.one` when the count is 1 and `.other` otherwise, when the word has no text of its own.
`check` compares each `Format` argument with the word's `{placeholder}`s in both directions: an argument the word does not use and a placeholder with no argument are both problems.

## What check also requires

- A node with `when`, `on_press` or `on_change`, and each child of a node with `for`, needs an `id`, because it comes and goes and its id names it.
- A node with `for` needs a `key`.
- A path whose root is not a registered source (the nearest ones are named), or `item` outside a `for`, is refused.

## Verbs and inputs

What a button does stays Rust.
`app.add_view_verb("tools_open", |In(call): In<ViewCall>, mut tools: ResMut<Tools>| { ...; Ok(()) })` registers a system that takes a `ViewCall { node, args }` and answers `Result<(), String>`.
A verb id is `<area>_<name>`.

```yaml
- widget: button
  id: row
  text: !Bind item.name
  on_press:
    verb: tools_open
    with: { mode: edit }
    bind: { item_id: item.id }
```

`on_press` fires on gooey's `Activate`, and `on_change` on gooey's `ValueChange` (every one, the non-final ones included).
The args are the action's `with` merged with its resolved `bind`, and for `on_change` also `value`, the new value as JSON, and `is_final`, a JSON bool: the `is_final` of the `ValueChange` that fired the verb.
A slider says `false` for each step of a drag and `true` once at its end (a click on its rail is final on release); a toggle's change is `true`.
A verb that wants only the last change returns early when `is_final` is `false`; it does not read the source for it, and a slider-driven row writes once a drag, not once a pixel.
A press verb's args have no `is_final`.
An `Err` is logged with `warn!`, naming the view, the node's path and the verb; the node stays wired.

An input widget (`text_input`, `text_area`, `text_area_fill`, `number_field`, `slider`, `toggle`, `choice`) may bind a `value` path.
The value is shown when the source's value changes, never while the person types, so a typed character is not overwritten until the source says something different.
`check` refuses an unknown verb (the nearest names are listed), a `value` on a widget that is not an input, a `value` with no `on_change`, and a `with` or `bind` key called `is_final` on an `on_change`, which the engine's argument would shadow.

## Hot respawn and the state it carries

Changing a view's entry in `ViewDefs` respawns every `ViewRoot` of it.
A definition that fails `check` is logged and refused, and the view stays as it was.
A respawn waits while a drag or a hold is in progress, then happens.

The respawn carries the state a person entered, by node `id` (and, in a `for`, by item key).
It copies each carried component to the new node of the same `id`.
The focus goes to the new node that holds the old focus's `id`.
A node that binds a `value` carries nothing: its source says what it shows.
The scrollers a widget builds for itself under a node with an `id` (a `list`'s inner `ListView`) are carried too, each keyed by its widget's node and its index among the widget's scrollers in tree order.

Every `derive(Component)` and `derive(Resource)` type in this crate is classified by `tests/every_gooey_state_is_classified.rs`, which fails when a new one is not.
The classes:

| Class | Meaning | Types |
| --- | --- | --- |
| Carried | Person-entered state on a node. It is copied to the new node of the same id. | `ScrollPosition`, `Selected`, `Checked`, `SliderValue`, `InputFocus`, `TextInputValue`, `SplitFraction`, `TabsValue`, `SectionOpen`, `ChoiceValue`, `ToggleGroupValue`, `NumberValue`, `RadialValue`, `ColorValue`, `BindingValue`, `CardSelection`, `ComboValue`, `TableSort`, `TableSelection`, `TableCursor`, `TableWidths` |
| Waits | A gesture in progress. The respawn waits until it ends. | `DragState`, `HoldState`, `HoldProgress` |
| Owned | State the node's own widget holds and rebuilds. A respawn resets it. | `ComboListOpen`, `ComboField`, `Dialog`, `Capturing`, `CommandPalette`, `TextEditing`, `SplitSaved`, `SplitGrab`, `CodeEditor`, `CodeFind`, `ColorPicker`, `MenuOpen`, `NumberGrab` |
| Outlives | A resource. It is not on a node, so a respawn does not touch it. | every other `derive(Resource)` type |
| Not state | Look, wiring or a cache. Nothing a person entered. | every other `derive(Component)` type |

`CARRIED_STATE` lists the names in the Carried row, and a test holds it to this table.

## The registry

`ViewRegistry::gooey()` holds the catalogue's constructors that a view can carry the arguments of: the layout parts (`screen`, `panel`, `row`, `column`, `row_with`, `button_box_with`, `placed`, `sized`, ...), the words (`heading`, `label`, `button`, `chip`, `tag`, ...), the value widgets (`toggle`, `slider`, `choice`, `select`, `text_input`, `number_field`, `color_field`, `binding`, `meter`, `led`, ...) and the containers (`section`, `split`, `list`, `context_menu`).
`widget_names()` lists them.
A constructor that needs a Rust value (a picture handle, a table's rows, a list of cards) is not in it: the host registers its own widget over the data it has.

```rust
registry.text_widget("score", |commands, props: &ScoreProps, ctx| {
    commands.insert(label(format!("{}: {}", ctx.text(), props.points)));
});
registry.mark::<Dimmed>("dimmed");
```

`widget` registers a widget that takes no text, `text_widget` one that must have it.
The props struct is any `Deserialize` type; give it `#[serde(deny_unknown_fields)]` so a misspelt prop is refused.
`slot(name, fn)` says which entity inside a container receives the view's children: a section's body, a split's panes (one child each), a list's rows.
A widget with no slot holds its children itself.

Five registrations say in a view what once needed a mark or a host widget:

- **`context_menu`** is a menu panel; its children are the view's `menu_item`s, `check_item`s, `radio_item`s and `separator`s.
  It takes no props.
  Open it as any context menu is opened: put `ContextMenu(entity)` on the thing it belongs to.
- **`button_box_with`** is a `button_box` with the props of `row_with`: `gap`, `align`, `wrap`, `justify`, `direction` and `shrink`.
  A card that is a button, a picture over three lines stretched a card wide, is `props: { direction: Column, align: Stretch }`.
- **`text_input` takes a `hint` prop**, a word key: the muted words the field shows while it is empty.
  `check` refuses a key that is not in `ViewWords` and names the nearest ones; a changed word is written to the same field.
- **`label` takes a `role` prop**: `Label` (the default), `ButtonText`, `ChipText`, `TabText` or `MenuText`.
  A card's name is `role: ButtonText`, so it follows the card's state; any other role is refused with the valid ones.
- **`choice` and `select` take `options` from a source**: a path to a list of strings, as the node's own field beside `value`.
  The options are `props.options` (a literal list) or `options` (the binding), never both and never neither, and `check` refuses a path whose source is not registered.
  When the list changes the option nodes are replaced on the same entity, a select's filter list follows, and a value past the new last option is pulled back to it with no `ValueChange`.
  A choice with bound options starts on its first option; bind `value` to start elsewhere.

```yaml
- widget: choice
  id: uses
  text: !Word new_map.uses
  options: project_state.maps
  value: new_map_state.uses
  on_change: { verb: new_map_uses }
```

A host registers its own widgets the same way: `registry.word_prop("my_field", "hint", |commands, text| { ... })` makes a prop a word, and `registry.options("my_choice", |world, entity, options| { ... })` lets a node of it bind `options`.
A host's own registry is inserted before the plugin; if none is there the plugin inserts `ViewRegistry::gooey()`.

## Style comes from the sheet

A view carries class names, never colours or sizes.
The nodes are styled by the host's `StyleSheet` ([style sheets](style-sheets.md)), and `class` is inserted after the widget so the sheet sees the node as the widget made it.
