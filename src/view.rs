//! Views: a panel as a tree of registered widgets, written as data.
//!
//! A [`ViewDef`] is a YAML (or JSON) tree. Each [`ViewNode`] names a widget the host registered in the
//! [`ViewRegistry`] (every constructor of the catalogue, by its function name), the style classes and
//! unit marks of the node, and its words ([`ViewText`]). Spawn a [`ViewRoot`] and the tree of the view
//! it names is built at once, each node carrying a [`ViewNodeOrigin`] that says which node of which
//! view it is.
//!
//! [`check`] is the only gate before anything spawns: it names every problem by its path
//! (`root.children[1].props.gap`) and, for a name that is not registered, the nearest registered
//! names and the valid ones. A view that fails it is refused whole, and the spawner runs it first.
//!
//! The whole module is behind the `views` feature.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use bevy::ecs::system::EntityCommands;
use bevy::ecs::system::SystemId;
use bevy::ecs::world::CommandQueue;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;
use bevy::ui::{Checked, Selected};
use bevy::ui_widgets::{Activate, ValueChange};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::style_sheet::{StyleClass, is_class_name};
use crate::{
    BindingValue, CardSelection, ChoiceValue, ColorValue, ComboValue, DragState, HoldProgress,
    NumberValue, RadialValue, SectionOpen, SplitFraction, TableCursor, TableSelection, TableSort,
    TableWidths, TabsValue, TextInputValue, ToggleGroupValue,
};

mod builtin;

pub use builtin::*;

/// The version of the view format this crate reads. A [`ViewDef`] of another version is refused by
/// [`check`].
pub const VIEW_VERSION: u32 = 1;

/// The root of a path inside a `for`: the item the node is repeated for.
pub const ITEM_ROOT: &str = "item";

/// The key suffix of a word's singular form, picked when `count` is 1.
const PLURAL_ONE: &str = ".one";
/// The key suffix of a word's other forms.
const PLURAL_OTHER: &str = ".other";
/// The argument of a `!Format` that picks between the plural forms.
const PLURAL_ARGUMENT: &str = "count";

/// How many near names [`ViewProblem::nearest`] lists.
pub const NEAREST_NAMES: usize = 5;

/// The message of a binding that is not a path. A binding reads a value; what to compute is Rust.
pub const NOT_A_PATH: &str = "a binding is a path: add a source or a verb in Rust";

/// A panel: the format version, the tree and the feature tags the host reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewDef {
    /// [`VIEW_VERSION`].
    pub version: u32,
    /// The tree.
    pub root: ViewNode,
    /// Feature tags the **host** reads (the editor skips checking a view whose tag is off); this
    /// crate does nothing with them. A declared field because the struct refuses unknown ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
}

/// One node of a view: a registered widget and what it carries.
///
/// Literal values exist only in `props`, `with` and [`ViewText::Glyph`]; bindings exist only in
/// [`ViewText::Bind`], [`ViewText::Format`]'s args, `when`, `for`, `key`, `anchor`, `value`,
/// `mark_bind` and `bind`, and each is a path (`<root>(.<field>|[<index>])*`, `<root>` being `item`
/// inside a `for` or a source id).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewNode {
    /// A registered widget name: the constructor's function name.
    pub widget: String,
    /// `[a-z0-9_]+`, unique in the view. Carries state across a respawn and names the node for tools.
    /// A node that has `on_press`, `on_change` or `when`, or that a `for` repeats, needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// [`StyleClass`] names, space-separated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Registered unit marks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mark: Vec<String>,
    /// Data mark name to the path its value is read from.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mark_bind: BTreeMap<String, String>,
    /// The widget's typed props (its props struct refuses a field it does not know).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub props: Map<String, Value>,
    /// The node's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<ViewText>,
    /// A bool path: the node exists only while it is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// A string value to a class list: a closed choice with no expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_by: Option<ClassBy>,
    /// A list path: this node's children repeat once per item.
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub each: Option<String>,
    /// Required with `for`: `item.<field>`, the item's identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// A path to the world point (an entity) the node rides, as a [`crate::WorldAnchor`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// An input's shown value, as a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// A list path of strings: the options of a `choice` or `select`, shown whenever the source's
    /// list changes. The literal form is `props.options`; a node has one of the two.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<String>,
    /// What pressing the node calls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_press: Option<ViewAction>,
    /// What changing the node's value calls, with `value` added to its args.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_change: Option<ViewAction>,
    /// The node's children.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ViewNode>,
}

/// A node's words. In YAML: `!Word k`, `!Bind p`, `!Format {word, args}`, `!Glyph "▸"`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ViewText {
    /// A word of [`ViewWords`], by its key (`area.key`).
    Word(String),
    /// A value read from a path.
    Bind(String),
    /// A word with `{placeholder}`s, each filled from the path its name maps to in `args`.
    Format {
        /// The word's key in [`ViewWords`].
        word: String,
        /// Placeholder name to path.
        args: BTreeMap<String, String>,
    },
    /// A literal mark that is not a word: an arrow, a bullet.
    Glyph(String),
}

/// A call of a verb: what a press or a change does stays Rust.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewAction {
    /// A registered verb.
    pub verb: String,
    /// Literal arguments.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub with: Map<String, Value>,
    /// Argument name to the path it is read from when the verb is called.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bind: BTreeMap<String, String>,
}

/// A string value to a class list: the node's classes are its literal `class` plus the case for the
/// bound value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassBy {
    /// The path of the string.
    pub path: String,
    /// Value to space-separated classes. A value with no case adds none and is logged once.
    pub cases: BTreeMap<String, String>,
}

/// Mounts a view: spawn one and the tree of [`ViewDefs`]`[view]` is built at once, in an on-add
/// observer, as the entity's single child. The entity is the mount point: give it the `Node` the
/// view lives in (it fills its host by default) and it stays when the view is respawned.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
#[require(Node = mount_node())]
pub struct ViewRoot {
    /// The key of the view in [`ViewDefs`].
    pub view: String,
}

/// The node a [`ViewRoot`] has unless the host gave it one: a column that fills its host.
fn mount_node() -> Node {
    Node {
        width: percent(100.0),
        height: percent(100.0),
        flex_direction: FlexDirection::Column,
        ..default()
    }
}

/// Which node of which view an entity is.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct ViewNodeOrigin {
    /// The view's key in [`ViewDefs`].
    pub view: String,
    /// Where the node is in the view: `root`, `root.children[2]`.
    pub path: String,
    /// The node's `id`.
    pub id: Option<String>,
    /// The key of the item a `for` repeated it for.
    pub item_key: Option<String>,
}

/// The views, by key. The host fills it; a changed entry respawns its roots.
#[derive(Resource, Default, Debug)]
pub struct ViewDefs(pub HashMap<String, ViewDef>);

/// The words, by `area.key`. The host fills it.
#[derive(Resource, Default, Debug)]
pub struct ViewWords(pub HashMap<String, String>);

/// One thing [`check`] refuses, at its path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewProblem {
    /// Where: `root.children[1].props.gap`.
    pub path: String,
    /// What is wrong.
    pub message: String,
    /// For an unknown name: the registered names nearest to it by edit distance, nearest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nearest: Vec<String>,
    /// For an unknown name: every valid name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub valid: Vec<String>,
}

/// What a widget's builder is told about the node it builds.
#[derive(Clone, Debug)]
pub struct ViewSpawnCtx {
    /// The view's key.
    pub view: String,
    /// The node's path in the view.
    pub path: String,
    /// The node's `id`.
    pub id: Option<String>,
    text: String,
}

impl ViewSpawnCtx {
    /// The node's resolved words: the word, the bound value (the stub `⟨path⟩` until its source
    /// answers), the formatted word or the glyph. Empty for a node with no `text`.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Where a node's view children go: the entity inside a widget that holds them, by the child's index.
/// `None` puts the child under the widget's own entity.
pub type ViewSlot = fn(&World, Entity, usize) -> Option<Entity>;

/// Whether a widget takes the node's `text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextRule {
    /// The widget has no words: a `text` on it is a problem.
    Forbidden,
    /// The widget is its words: no `text` is a problem.
    Required,
}

type BuildFn = dyn Fn(&mut EntityCommands, &Map<String, Value>, &ViewSpawnCtx) -> Result<(), String>
    + Send
    + Sync;
type PropsFn = fn(&Map<String, Value>) -> Result<(), String>;

#[derive(Clone)]
struct WidgetEntry {
    text: TextRule,
    props: PropsFn,
    build: Arc<BuildFn>,
    slot: Option<ViewSlot>,
    /// Shows a value on an input widget; none for a widget that is not an input.
    value: Option<ViewValueFn>,
    /// The props that name a word, and what puts the word's text on the widget.
    words: Vec<(String, ViewWordFn)>,
    /// Replaces the options of a widget that takes them (a choice); none for a widget that does not.
    options: Option<ViewOptionsFn>,
}

/// Puts a value on an input widget (its text, its number, its switch), or says why it cannot.
pub type ViewValueFn = fn(&mut EntityCommands, &Value) -> Result<(), String>;

/// Puts the text of a word a prop names on a widget (a field's hint).
pub type ViewWordFn = fn(&mut EntityCommands, &str);

/// Replaces the options of the widget `entity` with `options`, or says why it cannot.
pub type ViewOptionsFn = fn(&mut World, Entity, &[String]) -> Result<(), String>;

/// Inserts a data mark from its JSON value, or says why it cannot.
type DataMarkFn = fn(&mut EntityCommands, &Value) -> Result<(), String>;

struct MarkEntry {
    /// Inserts the unit mark.
    unit: Option<fn(&mut EntityCommands)>,
    /// Inserts the data mark from a value.
    data: Option<DataMarkFn>,
}

#[derive(Clone, Default)]
struct RegistryInner {
    widgets: BTreeMap<String, Arc<WidgetEntry>>,
    marks: BTreeMap<String, Arc<MarkEntry>>,
    sources: BTreeSet<String>,
    verbs: BTreeSet<String>,
}

/// The widgets, marks, sources and verbs a view may name. Cloning it is cheap, so a system can hold
/// one while it edits the world.
#[derive(Resource, Clone, Default)]
pub struct ViewRegistry {
    inner: Arc<RegistryInner>,
}

/// A name a registry takes: `[a-z][a-z0-9_]*`.
fn is_registry_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn parse_props<P: DeserializeOwned>(props: &Map<String, Value>) -> Result<P, String> {
    serde_json::from_value(Value::Object(props.clone())).map_err(|error| error.to_string())
}

impl ViewRegistry {
    /// A registry with every widget of the catalogue under its function name. The
    /// [`GooeyViewPlugin`] inserts this one.
    pub fn gooey() -> Self {
        let mut registry = Self::default();
        builtin::register(&mut registry);
        registry
    }

    fn inner_mut(&mut self) -> &mut RegistryInner {
        Arc::make_mut(&mut self.inner)
    }

    fn add_widget<P: DeserializeOwned + 'static>(
        &mut self,
        name: &str,
        text: TextRule,
        build: fn(&mut EntityCommands, &P, &ViewSpawnCtx),
    ) -> &mut Self {
        if !is_registry_name(name) {
            error!("bevy_gooey: widget `{name}` is not registered: a name is [a-z][a-z0-9_]*");
            return self;
        }
        if self.inner.widgets.contains_key(name) {
            error!("bevy_gooey: widget `{name}` is registered twice; the first stays");
            return self;
        }
        let entry = WidgetEntry {
            text,
            props: |props| parse_props::<P>(props).map(|_| ()),
            build: Arc::new(move |commands, props, ctx| {
                let props = parse_props::<P>(props)?;
                build(commands, &props, ctx);
                Ok(())
            }),
            slot: None,
            value: None,
            words: Vec::new(),
            options: None,
        };
        self.inner_mut()
            .widgets
            .insert(name.to_owned(), Arc::new(entry));
        self
    }

    /// Registers a widget with no words under `name`. `P` is its props struct: give it
    /// `#[serde(deny_unknown_fields)]`, so a prop it does not know is a problem at its path.
    pub fn widget<P: DeserializeOwned + 'static>(
        &mut self,
        name: &str,
        build: fn(&mut EntityCommands, &P, &ViewSpawnCtx),
    ) -> &mut Self {
        self.add_widget(name, TextRule::Forbidden, build)
    }

    /// Registers a widget that is its words (a label, a button): its node needs a `text`, which the
    /// builder reads from [`ViewSpawnCtx::text`].
    pub fn text_widget<P: DeserializeOwned + 'static>(
        &mut self,
        name: &str,
        build: fn(&mut EntityCommands, &P, &ViewSpawnCtx),
    ) -> &mut Self {
        self.add_widget(name, TextRule::Required, build)
    }

    /// Says where the children of the registered widget `name` go (a section's body, a split's
    /// panes). A widget with no slot holds them itself.
    pub fn slot(&mut self, name: &str, slot: ViewSlot) -> &mut Self {
        let Some(entry) = self.inner.widgets.get(name) else {
            error!("bevy_gooey: no widget `{name}` to give a slot");
            return self;
        };
        let entry = WidgetEntry {
            slot: Some(slot),
            ..(**entry).clone()
        };
        self.inner_mut()
            .widgets
            .insert(name.to_owned(), Arc::new(entry));
        self
    }

    /// Makes the registered widget `name` an input: a node of it may bind a `value`, which `show`
    /// puts on the widget whenever the source's value changes. A node with a `value` needs an
    /// `on_change`.
    pub fn input(&mut self, name: &str, show: ViewValueFn) -> &mut Self {
        let Some(entry) = self.inner.widgets.get(name) else {
            error!("bevy_gooey: no widget `{name}` to make an input");
            return self;
        };
        let entry = WidgetEntry {
            value: Some(show),
            ..(**entry).clone()
        };
        self.inner_mut()
            .widgets
            .insert(name.to_owned(), Arc::new(entry));
        self
    }

    /// Makes `prop` of the registered widget `name` a **word**: its value in `props` is a word key (as
    /// in [`ViewText::Word`]), [`check`] refuses a key that is not in the words, and `show` puts the
    /// word's text on the widget when it is spawned and again whenever the words change. The props
    /// struct must declare the field, or the prop is refused as unknown.
    pub fn word_prop(&mut self, name: &str, prop: &str, show: ViewWordFn) -> &mut Self {
        let Some(entry) = self.inner.widgets.get(name) else {
            error!("bevy_gooey: no widget `{name}` to give the word prop `{prop}`");
            return self;
        };
        let mut entry = (**entry).clone();
        entry.words.retain(|(known, _)| known != prop);
        entry.words.push((prop.to_owned(), show));
        self.inner_mut()
            .widgets
            .insert(name.to_owned(), Arc::new(entry));
        self
    }

    /// Makes the registered widget `name` take its options from a source: a node of it may bind
    /// `options` to a list of strings, which `show` puts on the widget whenever the list changes.
    /// Such a node has `props.options` (the literal list) or `options` (the binding), never both.
    pub fn options(&mut self, name: &str, show: ViewOptionsFn) -> &mut Self {
        let Some(entry) = self.inner.widgets.get(name) else {
            error!("bevy_gooey: no widget `{name}` to give bound options");
            return self;
        };
        let entry = WidgetEntry {
            options: Some(show),
            ..(**entry).clone()
        };
        self.inner_mut()
            .widgets
            .insert(name.to_owned(), Arc::new(entry));
        self
    }

    /// Registers a verb name: `<area>_<name>`, what `on_press` and `on_change` call.
    /// [`ViewApp::add_view_verb`] does this and adds the system; a registry used only to [`check`] a
    /// view names its verbs here.
    pub fn verb(&mut self, name: &str) -> &mut Self {
        if !is_source_id(name) {
            error!("bevy_gooey: verb `{name}` is not registered: a verb id is <area>_<name>");
            return self;
        }
        if !self.inner_mut().verbs.insert(name.to_owned()) {
            error!("bevy_gooey: verb `{name}` is registered twice");
        }
        self
    }

    /// The registered verb names, in order.
    pub fn verb_names(&self) -> Vec<&str> {
        self.inner.verbs.iter().map(String::as_str).collect()
    }

    /// Registers a unit mark: a component with no data, put on a node by naming it in `mark`.
    pub fn mark<C: Component + Default>(&mut self, name: &str) -> &mut Self {
        self.add_mark(
            name,
            MarkEntry {
                unit: Some(|commands| {
                    commands.insert(C::default());
                }),
                data: None,
            },
        )
    }

    /// Registers a data mark: a component whose value is read from a path, put on a node by naming it
    /// in `mark_bind`.
    pub fn data_mark<C: Component + DeserializeOwned>(&mut self, name: &str) -> &mut Self {
        self.add_mark(
            name,
            MarkEntry {
                unit: None,
                data: Some(|commands, value| {
                    let mark: C =
                        serde_json::from_value(value.clone()).map_err(|error| error.to_string())?;
                    commands.insert(mark);
                    Ok(())
                }),
            },
        )
    }

    fn add_mark(&mut self, name: &str, entry: MarkEntry) -> &mut Self {
        if !is_registry_name(name) {
            error!("bevy_gooey: mark `{name}` is not registered: a name is [a-z][a-z0-9_]*");
            return self;
        }
        if self.inner.marks.contains_key(name) {
            error!("bevy_gooey: mark `{name}` is registered twice; the first stays");
            return self;
        }
        self.inner_mut()
            .marks
            .insert(name.to_owned(), Arc::new(entry));
        self
    }

    /// Registers a source name: `<area>_<name>`, the root of a path. [`ViewApp::add_view_source`] does
    /// this and adds the system; a registry used only to [`check`] a view names its sources here.
    pub fn source(&mut self, name: &str) -> &mut Self {
        if !is_source_id(name) {
            error!("bevy_gooey: source `{name}` is not registered: a source id is <area>_<name>");
            return self;
        }
        if !self.inner_mut().sources.insert(name.to_owned()) {
            error!("bevy_gooey: source `{name}` is registered twice");
        }
        self
    }

    /// The registered source names, in order.
    pub fn source_names(&self) -> Vec<&str> {
        self.inner.sources.iter().map(String::as_str).collect()
    }

    /// The registered widget names, in order: the list the editor's completeness ratchet counts by.
    pub fn widget_names(&self) -> Vec<&str> {
        self.inner.widgets.keys().map(String::as_str).collect()
    }

    /// The registered mark names (unit and data), in order.
    pub fn mark_names(&self) -> Vec<&str> {
        self.inner.marks.keys().map(String::as_str).collect()
    }

    fn unit_mark_names(&self) -> Vec<&str> {
        self.inner
            .marks
            .iter()
            .filter(|(_, mark)| mark.unit.is_some())
            .map(|(name, _)| name.as_str())
            .collect()
    }

    fn data_mark_names(&self) -> Vec<&str> {
        self.inner
            .marks
            .iter()
            .filter(|(_, mark)| mark.data.is_some())
            .map(|(name, _)| name.as_str())
            .collect()
    }

    fn widget_entry(&self, name: &str) -> Option<&Arc<WidgetEntry>> {
        self.inner.widgets.get(name)
    }
}

/// A source id: one identifier `<area>_<name>`.
fn is_source_id(name: &str) -> bool {
    is_registry_name(name)
        && name
            .split_once('_')
            .is_some_and(|(area, rest)| !area.is_empty() && !rest.is_empty())
}

/// The edit distance between two names (insertions, deletions and substitutions).
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(ca != *cb))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

/// The [`NEAREST_NAMES`] of `candidates` nearest to `name` by edit distance, nearest first; ties in
/// alphabetical order.
fn nearest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut scored: Vec<(usize, &str)> = candidates
        .into_iter()
        .map(|candidate| (edit_distance(name, candidate), candidate))
        .collect();
    scored.sort_unstable();
    scored
        .into_iter()
        .take(NEAREST_NAMES)
        .map(|(_, candidate)| candidate.to_owned())
        .collect()
}

/// One step of a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PathStep {
    /// `.field`
    Field(String),
    /// `[index]`
    Index(usize),
}

/// A parsed path: `<root>(.<field>|[<index>])*`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ViewPath {
    pub root: String,
    pub steps: Vec<PathStep>,
}

fn is_path_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '[' | ']')
}

/// Reads `path` as `<root>(.<field>|[<index>])*`. Anything that looks like an expression (an
/// operator, a parenthesis, a space) is refused with [`NOT_A_PATH`].
pub(crate) fn parse_path(path: &str) -> Result<ViewPath, String> {
    if path.is_empty() || !path.chars().all(is_path_char) {
        return Err(format!("`{path}` is not a path: {NOT_A_PATH}"));
    }
    let bad = || format!("`{path}` is not a path: a path is <root>(.<field>|[<index>])*");
    let root_end = path.find(['.', '[']).unwrap_or(path.len());
    let root = &path[..root_end];
    if !is_registry_name(root) {
        return Err(bad());
    }
    let mut steps = Vec::new();
    let mut rest = &path[root_end..];
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('.') {
            let end = after.find(['.', '[']).unwrap_or(after.len());
            let field = &after[..end];
            if field.is_empty() || field.contains(']') {
                return Err(bad());
            }
            steps.push(PathStep::Field(field.to_owned()));
            rest = &after[end..];
        } else if let Some(after) = rest.strip_prefix('[') {
            let Some(end) = after.find(']') else {
                return Err(bad());
            };
            let Ok(index) = after[..end].parse::<usize>() else {
                return Err(bad());
            };
            steps.push(PathStep::Index(index));
            rest = &after[end + 1..];
        } else {
            return Err(bad());
        }
    }
    Ok(ViewPath {
        root: root.to_owned(),
        steps,
    })
}

/// An `id`: `[a-z0-9_]+`.
fn is_node_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The `{placeholder}` names of a word's text.
fn placeholders(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let name = &after[..close];
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            found.insert(name.to_owned());
        }
        rest = &after[close + 1..];
    }
    found
}

struct Checker<'a> {
    registry: &'a ViewRegistry,
    words: &'a ViewWords,
    problems: Vec<ViewProblem>,
    ids: HashMap<String, String>,
}

impl Checker<'_> {
    fn problem(&mut self, path: impl Into<String>, message: impl Into<String>) {
        self.problems.push(ViewProblem {
            path: path.into(),
            message: message.into(),
            ..default()
        });
    }

    fn unknown(&mut self, path: String, what: &str, name: &str, valid: Vec<&str>) {
        self.problems.push(ViewProblem {
            path,
            message: format!("no {what} `{name}` is registered"),
            nearest: nearest(name, valid.iter().copied()),
            valid: valid.into_iter().map(str::to_owned).collect(),
        });
    }

    fn word_exists(&self, key: &str) -> bool {
        self.words.0.contains_key(key)
    }

    /// A binding at `at`: a path that parses, whose root is a registered source or, inside a `for`,
    /// `item`.
    fn check_path(&mut self, at: String, path: &str, in_for: bool) {
        let parsed = match parse_path(path) {
            Ok(parsed) => parsed,
            Err(message) => {
                self.problem(at, message);
                return;
            }
        };
        if parsed.root == ITEM_ROOT {
            if !in_for {
                self.problem(
                    at,
                    format!("`{path}`: `item` is only inside a `for`, which gives it a value"),
                );
            }
        } else if !self.registry.inner.sources.contains(&parsed.root) {
            self.unknown(at, "source", &parsed.root, self.registry.source_names());
        }
    }

    fn node(&mut self, node: &ViewNode, path: &str, repeated: bool, in_for: bool) {
        let registry = self.registry;
        let entry = registry.widget_entry(&node.widget);
        if entry.is_none() {
            self.unknown(
                format!("{path}.widget"),
                "widget",
                &node.widget,
                registry.widget_names(),
            );
        }
        if node.id.is_none() {
            let message = if node.when.is_some()
                || node.on_press.is_some()
                || node.on_change.is_some()
            {
                Some("a node with `when`, `on_press` or `on_change` needs an id")
            } else if repeated {
                Some(
                    "a child of a node with `for` needs an id: the node is repeated, and its id names each copy",
                )
            } else {
                None
            };
            if let Some(message) = message {
                self.problem(format!("{path}.id"), message);
            }
        }
        if node.each.is_some() && node.key.is_none() {
            self.problem(
                format!("{path}.key"),
                "a node with `for` needs a `key`: `item.<field>`, the item's identity",
            );
        }
        if let Some(id) = &node.id {
            if !is_node_id(id) {
                self.problem(format!("{path}.id"), format!("id `{id}` is not [a-z0-9_]+"));
            } else if let Some(first) = self.ids.insert(id.clone(), path.to_owned()) {
                self.problem(
                    format!("{path}.id"),
                    format!("id `{id}` is already the id of `{first}`"),
                );
            }
        }
        if let Some(class) = &node.class {
            for name in class.split_whitespace() {
                if !is_class_name(name) {
                    self.problem(
                        format!("{path}.class"),
                        format!(
                            "class `{name}` is not lower-case letters, digits and `-`, starting with a letter"
                        ),
                    );
                }
            }
        }
        for (index, name) in node.mark.iter().enumerate() {
            let unit = registry.unit_mark_names();
            if !unit.contains(&name.as_str()) {
                self.unknown(format!("{path}.mark[{index}]"), "mark", name, unit);
            }
        }
        for (name, bound) in &node.mark_bind {
            let data = registry.data_mark_names();
            if !data.contains(&name.as_str()) {
                self.unknown(format!("{path}.mark_bind.{name}"), "data mark", name, data);
            }
            self.check_path(format!("{path}.mark_bind.{name}"), bound, in_for);
        }
        if let Some(entry) = entry {
            if let Err(message) = (entry.props)(&node.props) {
                let at = match unknown_field(&message) {
                    Some(field) => format!("{path}.props.{field}"),
                    None => format!("{path}.props"),
                };
                self.problem(at, message);
            }
            match (entry.text, &node.text) {
                (TextRule::Forbidden, Some(_)) => self.problem(
                    format!("{path}.text"),
                    format!("widget `{}` takes no text", node.widget),
                ),
                (TextRule::Required, None) => self.problem(
                    format!("{path}.text"),
                    format!("widget `{}` needs a text", node.widget),
                ),
                _ => {}
            }
        }
        if let Some(text) = &node.text {
            self.text(text, &format!("{path}.text"), in_for);
        }
        for (field, bound, scoped) in [
            ("when", &node.when, in_for),
            ("for", &node.each, in_for),
            // The key is read with the item as `item`.
            ("key", &node.key, true),
            ("anchor", &node.anchor, in_for),
            ("value", &node.value, in_for),
        ] {
            if let Some(bound) = bound {
                self.check_path(format!("{path}.{field}"), bound, scoped);
            }
        }
        if let Some(entry) = entry {
            for (prop, _) in &entry.words {
                match node.props.get(prop) {
                    None => {}
                    Some(Value::String(key)) if !self.word_exists(key) => {
                        self.missing_word(format!("{path}.props.{prop}"), key);
                    }
                    Some(Value::String(_)) => {}
                    Some(other) => self.problem(
                        format!("{path}.props.{prop}"),
                        format!("`{prop}` names a word: a string key, not {other}"),
                    ),
                }
            }
        }
        if let Some(bound) = &node.options {
            self.check_path(format!("{path}.options"), bound, in_for);
        }
        if let Some(entry) = entry {
            let literal = node.props.contains_key("options");
            match (entry.options.is_some(), node.options.is_some(), literal) {
                (false, true, _) => self.problem(
                    format!("{path}.options"),
                    format!("`{}` takes no bound `options`", node.widget),
                ),
                (true, true, true) => self.problem(
                    format!("{path}.options"),
                    "the options are `props.options` or `options`, not both",
                ),
                (true, false, false) => self.problem(
                    format!("{path}.props.options"),
                    format!(
                        "`{}` needs its options: `props.options` (the literal list) or `options` (a path to a list of strings)",
                        node.widget
                    ),
                ),
                _ => {}
            }
        }
        if let Some(class_by) = &node.class_by {
            self.check_path(format!("{path}.class_by.path"), &class_by.path, in_for);
            for (value, classes) in &class_by.cases {
                for name in classes.split_whitespace() {
                    if !is_class_name(name) {
                        self.problem(
                            format!("{path}.class_by.cases.{value}"),
                            format!("class `{name}` is not lower-case letters, digits and `-`"),
                        );
                    }
                }
            }
        }
        for (field, action) in [("on_press", &node.on_press), ("on_change", &node.on_change)] {
            if let Some(action) = action {
                if !self.registry.inner.verbs.contains(&action.verb) {
                    self.unknown(
                        format!("{path}.{field}.verb"),
                        "verb",
                        &action.verb,
                        self.registry.verb_names(),
                    );
                }
                for (name, bound) in &action.bind {
                    self.check_path(format!("{path}.{field}.bind.{name}"), bound, in_for);
                }
                if field == "on_change" {
                    for (key, named) in [
                        ("with", action.with.contains_key(FINAL_ARGUMENT)),
                        ("bind", action.bind.contains_key(FINAL_ARGUMENT)),
                    ] {
                        if named {
                            self.problem(
                                format!("{path}.{field}.{key}.{FINAL_ARGUMENT}"),
                                format!("`{FINAL_ARGUMENT}` would be shadowed: the engine passes it to an `on_change` verb"),
                            );
                        }
                    }
                }
            }
        }
        if node.value.is_some() {
            let is_input = self
                .registry
                .widget_entry(&node.widget)
                .is_some_and(|entry| entry.value.is_some());
            if !is_input {
                self.problem(
                    format!("{path}.value"),
                    format!("`{}` is not an input and takes no `value`", node.widget),
                );
            } else if node.on_change.is_none() {
                self.problem(
                    format!("{path}.on_change"),
                    "an input with a `value` needs an `on_change`: the value is shown from the source, so a change must go back to it".to_owned(),
                );
            }
        }
        for (index, child) in node.children.iter().enumerate() {
            self.node(
                child,
                &format!("{path}.children[{index}]"),
                node.each.is_some(),
                in_for || node.each.is_some(),
            );
        }
    }

    fn text(&mut self, text: &ViewText, at: &str, in_for: bool) {
        match text {
            ViewText::Word(key) => {
                if !self.word_exists(key) {
                    self.missing_word(at.to_owned(), key);
                }
            }
            ViewText::Bind(bound) => self.check_path(at.to_owned(), bound, in_for),
            ViewText::Format { word, args } => {
                let forms = self.forms_of(word);
                if forms.is_empty() {
                    self.missing_word(format!("{at}.word"), word);
                } else {
                    self.arguments(at, word, &forms, args);
                }
                for (name, bound) in args {
                    self.check_path(format!("{at}.args.{name}"), bound, in_for);
                }
            }
            ViewText::Glyph(_) => {}
        }
    }

    /// The texts a word has: itself, or its `.one` and `.other` forms when it has no text of its own.
    fn forms_of(&self, word: &str) -> Vec<String> {
        if let Some(text) = self.words.0.get(word) {
            return vec![text.clone()];
        }
        let one = self.words.0.get(&format!("{word}{PLURAL_ONE}"));
        let other = self.words.0.get(&format!("{word}{PLURAL_OTHER}"));
        match (one, other) {
            (Some(one), Some(other)) => vec![one.clone(), other.clone()],
            _ => Vec::new(),
        }
    }

    /// Each argument name against the `{placeholder}`s of the word, in both directions.
    fn arguments(
        &mut self,
        at: &str,
        word: &str,
        forms: &[String],
        args: &BTreeMap<String, String>,
    ) {
        let wanted: BTreeSet<String> = forms.iter().flat_map(|form| placeholders(form)).collect();
        for name in args.keys() {
            if !wanted.contains(name) {
                self.problem(
                    format!("{at}.args.{name}"),
                    format!("word `{word}` has no `{{{name}}}` placeholder"),
                );
            }
        }
        for name in &wanted {
            if !args.contains_key(name) {
                self.problem(
                    format!("{at}.args"),
                    format!("word `{word}` has `{{{name}}}` but no argument of that name"),
                );
            }
        }
        if forms.len() == 2 && !args.contains_key(PLURAL_ARGUMENT) {
            self.problem(
                format!("{at}.args"),
                format!("word `{word}` has plural forms and needs a `{PLURAL_ARGUMENT}` argument"),
            );
        }
    }

    fn missing_word(&mut self, at: String, key: &str) {
        let area = key.split('.').next().unwrap_or(key);
        let valid: Vec<&str> = self
            .words
            .0
            .keys()
            .map(String::as_str)
            .filter(|word| word.split('.').next() == Some(area))
            .collect();
        let problem = ViewProblem {
            path: at,
            message: format!("no word `{key}` is in the words"),
            nearest: nearest(key, self.words.0.keys().map(String::as_str)),
            valid: {
                let mut valid = valid;
                valid.sort_unstable();
                valid.into_iter().map(str::to_owned).collect()
            },
        };
        self.problems.push(problem);
    }
}

/// The field a serde "unknown field" message names.
fn unknown_field(message: &str) -> Option<&str> {
    let after = message.strip_prefix("unknown field `")?;
    after.split('`').next()
}

/// Every problem of `def`, each at its path: an unknown widget, mark or word (with the nearest names
/// and the valid ones), an unknown prop, a class that is not a class, a path that is an expression, a
/// repeated id. A view with none is safe to spawn.
pub fn check(def: &ViewDef, registry: &ViewRegistry, words: &ViewWords) -> Vec<ViewProblem> {
    let mut checker = Checker {
        registry,
        words,
        problems: Vec::new(),
        ids: HashMap::new(),
    };
    if def.version != VIEW_VERSION {
        checker.problem(
            "version",
            format!(
                "view version {} is not the version this crate reads, {VIEW_VERSION}",
                def.version
            ),
        );
    }
    checker.node(&def.root, "root", false, false);
    checker.problems
}

/// A word's text with its `{placeholder}`s filled from `lookup`, which answers a path with a value.
/// A path that answers nothing draws the stub `⟨path⟩` and is pushed to `missing`.
///
/// A word with no text of its own but `.one` and `.other` forms (a plural) takes `.one` when its
/// `count` argument is 1 and `.other` otherwise.
fn resolve_text(
    text: &ViewText,
    words: &HashMap<String, String>,
    lookup: &dyn Fn(&str) -> Option<Value>,
    missing: &mut Vec<String>,
) -> String {
    let mut read = |path: &str| -> String {
        match lookup(path).as_ref().and_then(scalar_text) {
            Some(text) => text,
            None => {
                missing.push(path.to_owned());
                stub(path)
            }
        }
    };
    match text {
        ViewText::Glyph(glyph) => glyph.clone(),
        ViewText::Word(key) => words.get(key).cloned().unwrap_or_else(|| stub(key)),
        ViewText::Bind(path) => read(path),
        ViewText::Format { word, args } => {
            let form = match words.get(word) {
                Some(text) => Some(text),
                None => {
                    let one = args
                        .get(PLURAL_ARGUMENT)
                        .and_then(|path| lookup(path))
                        .and_then(|count| count.as_f64())
                        .is_some_and(|count| count == 1.0);
                    let suffix = if one { PLURAL_ONE } else { PLURAL_OTHER };
                    words.get(&format!("{word}{suffix}"))
                }
            };
            let Some(template) = form else {
                return stub(word);
            };
            let mut out = template.clone();
            for (name, path) in args {
                out = out.replace(&format!("{{{name}}}"), &read(path));
            }
            out
        }
    }
}

/// What is drawn for a path that resolves to nothing: visible in a still, never an empty string.
pub(crate) fn stub(path: &str) -> String {
    format!("⟨{path}⟩")
}

/// A number, string or bool as words; anything else has none.
fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// The sources a source system is registered for, and the last value each answered.
#[derive(Resource, Default)]
struct ViewSources {
    ids: HashMap<String, SystemId<(), Value>>,
    values: HashMap<String, Value>,
    /// The sources that changed since the views were last patched.
    pending: HashSet<String>,
    /// The sources whose system failed to run, so it is said once.
    failed: HashSet<String>,
}

/// Registers the sources of a view.
pub trait ViewApp {
    /// Adds the source `id` (`<area>_<name>`): a system that answers a [`serde_json::Value`], which
    /// the paths of a view read (`<id>.field[0].field`). Each frame the sources the live views name
    /// run once, and a view whose source answered a different value is patched in place.
    fn add_view_source<M>(
        &mut self,
        id: &str,
        system: impl IntoSystem<(), Value, M> + 'static,
    ) -> &mut Self;

    /// Adds the verb `id` (`<area>_<name>`): a system a node's `on_press` or `on_change` calls with
    /// a [`ViewCall`]. What a button does stays Rust. An `Err` is logged with the view, the node's
    /// path and the verb.
    fn add_view_verb<M>(
        &mut self,
        id: &str,
        system: impl IntoSystem<In<ViewCall>, Result<(), String>, M> + 'static,
    ) -> &mut Self;
}

/// What a verb is called with.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewCall {
    /// The node that was pressed or changed.
    pub node: Entity,
    /// The action's `with` merged with its resolved `bind`, plus `value` and `is_final` for an
    /// `on_change`.
    pub args: Map<String, Value>,
}

/// The verb systems, by id.
#[derive(Resource, Default)]
struct ViewVerbs {
    ids: HashMap<String, SystemId<In<ViewCall>, Result<(), String>>>,
}

impl ViewApp for App {
    fn add_view_source<M>(
        &mut self,
        id: &str,
        system: impl IntoSystem<(), Value, M> + 'static,
    ) -> &mut Self {
        let world = self.world_mut();
        let mut registry = world.get_resource_or_insert_with(ViewRegistry::gooey);
        if !is_source_id(id) || registry.source_names().contains(&id) {
            error!("bevy_gooey: source `{id}` is not added: a source id is a new <area>_<name>");
            return self;
        }
        registry.source(id);
        let system_id = world.register_system(system);
        world
            .get_resource_or_insert_with(ViewSources::default)
            .ids
            .insert(id.to_owned(), system_id);
        self
    }

    fn add_view_verb<M>(
        &mut self,
        id: &str,
        system: impl IntoSystem<In<ViewCall>, Result<(), String>, M> + 'static,
    ) -> &mut Self {
        let world = self.world_mut();
        let mut registry = world.get_resource_or_insert_with(ViewRegistry::gooey);
        if !is_source_id(id) || registry.verb_names().contains(&id) {
            error!("bevy_gooey: verb `{id}` is not added: a verb id is a new <area>_<name>");
            return self;
        }
        registry.verb(id);
        let system_id = world.register_system(system);
        world
            .get_resource_or_insert_with(ViewVerbs::default)
            .ids
            .insert(id.to_owned(), system_id);
        self
    }
}

/// The verbs a node calls and the arguments they are called with, kept current by the binding pass.
#[derive(Component, Clone, Debug, Default, PartialEq)]
struct ViewCalls {
    view: String,
    path: String,
    press: Option<(String, Map<String, Value>)>,
    change: Option<(String, Map<String, Value>)>,
}

/// Calls the verb `verb` for the node `node`.
fn call_verb(
    world: &mut World,
    calls: &ViewCalls,
    verb: &str,
    node: Entity,
    args: Map<String, Value>,
) {
    let Some(id) = world.resource::<ViewVerbs>().ids.get(verb).copied() else {
        warn!(
            "bevy_gooey: view `{}` at {}: verb `{verb}` is not added",
            calls.view, calls.path
        );
        return;
    };
    match world.run_system_with(id, ViewCall { node, args }) {
        Ok(Ok(())) => {}
        Ok(Err(message)) => warn!(
            "bevy_gooey: view `{}` at {}: verb `{verb}` failed: {message}",
            calls.view, calls.path
        ),
        Err(error) => warn!(
            "bevy_gooey: view `{}` at {}: verb `{verb}` did not run: {error}",
            calls.view, calls.path
        ),
    }
}

/// A node's `on_press`: gooey's `Activate` on it.
fn view_press(event: On<Activate>, calls: Query<&ViewCalls>, mut commands: Commands) {
    let node = event.entity;
    let Some((verb, args)) = calls.get(node).ok().and_then(|calls| calls.press.clone()) else {
        return;
    };
    commands.queue(move |world: &mut World| {
        let Some(calls) = world.get::<ViewCalls>(node).cloned() else {
            return;
        };
        call_verb(world, &calls, &verb, node, args);
    });
}

/// A node's `on_change`: gooey's `ValueChange` on it, its value added to the args as `value` and its
/// `is_final` as `is_final`.
fn view_change<T: Serialize + Send + Sync + 'static>(
    event: On<ValueChange<T>>,
    calls: Query<&ViewCalls>,
    mut commands: Commands,
) {
    let node = event.source;
    let Some((verb, mut args)) = calls.get(node).ok().and_then(|calls| calls.change.clone()) else {
        return;
    };
    match serde_json::to_value(&event.value) {
        Ok(value) => {
            args.insert(CHANGE_ARGUMENT.to_owned(), value);
            args.insert(FINAL_ARGUMENT.to_owned(), Value::Bool(event.is_final));
        }
        Err(error) => {
            warn!("bevy_gooey: a changed value cannot be given to verb `{verb}`: {error}");
            return;
        }
    }
    commands.queue(move |world: &mut World| {
        let Some(calls) = world.get::<ViewCalls>(node).cloned() else {
            return;
        };
        call_verb(world, &calls, &verb, node, args);
    });
}

/// The argument an `on_change` verb receives the new value in.
const CHANGE_ARGUMENT: &str = "value";

/// The argument an `on_change` verb receives the change's `is_final` in: a slider says `false` for each
/// step of a drag and `true` once at its end, so a verb that wants only the last change tests it.
const FINAL_ARGUMENT: &str = "is_final";

/// Where the engine's view systems run.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewSet {
    /// Evaluates the sources the live views name and patches the views whose values changed.
    Bind,
}

/// A node as it is drawn now: what the next pass compares with.
struct Live {
    entity: Entity,
    /// The words last written.
    text: Option<String>,
    /// The classes last written when the node has a `class_by`.
    classes: String,
    /// The values the data marks were last set from.
    marks: BTreeMap<String, Value>,
    /// The entity the node last rode as a [`crate::WorldAnchor`].
    anchor: Option<Entity>,
    /// The value an input last showed.
    value: Option<Value>,
    /// The text last written for each word prop.
    words: BTreeMap<String, String>,
    /// The options a choice last showed.
    options: Option<Value>,
    kids: Kids,
}

/// The nodes under a [`Live`], parallel to the definition's children.
enum Kids {
    /// One slot per child; `None` while its `when` is false.
    Plain(Vec<Option<Live>>),
    /// A `for`: per item, by key, one slot per template child.
    Each(Vec<(String, Vec<Option<Live>>)>),
}

/// A view as it stands: the definition it was built from and the nodes drawn from it. On the
/// [`ViewRoot`].
#[derive(Component)]
struct ViewInstance {
    view: String,
    def: Arc<ViewDef>,
    /// The sources the definition reads.
    roots: BTreeSet<String>,
    tree: Option<Live>,
    /// The bindings already said to resolve to nothing.
    warned: HashSet<String>,
    /// A definition that failed [`check`] and was refused: not tried again until it changes.
    refused: Option<ViewDef>,
    /// A changed definition is waiting for a drag or a hold to end.
    waiting: bool,
}

/// The sources a node and everything below it read.
fn source_roots(node: &ViewNode, into: &mut BTreeSet<String>) {
    let mut add = |path: &str| {
        if let Ok(parsed) = parse_path(path)
            && parsed.root != ITEM_ROOT
        {
            into.insert(parsed.root);
        }
    };
    for path in node
        .mark_bind
        .values()
        .chain(&node.when)
        .chain(&node.each)
        .chain(&node.key)
        .chain(&node.anchor)
        .chain(&node.value)
        .chain(&node.options)
        .chain(node.class_by.iter().map(|class_by| &class_by.path))
    {
        add(path);
    }
    match &node.text {
        Some(ViewText::Bind(path)) => add(path),
        Some(ViewText::Format { args, .. }) => args.values().for_each(|path| add(path)),
        _ => {}
    }
    for action in [&node.on_press, &node.on_change].into_iter().flatten() {
        action.bind.values().for_each(|path| add(path));
    }
    for child in &node.children {
        source_roots(child, into);
    }
}

/// The value `path` reaches from `base`, following its fields and indexes.
fn follow<'v>(base: &'v Value, steps: &[PathStep]) -> Option<&'v Value> {
    steps.iter().try_fold(base, |value, step| match step {
        PathStep::Field(field) => value.get(field.as_str()),
        PathStep::Index(index) => value.get(*index),
    })
}

/// Runs the sources `names` and records which answered a different value.
fn evaluate_sources(world: &mut World, names: &BTreeSet<String>) {
    world.resource_scope(|world, mut sources: Mut<ViewSources>| {
        for name in names {
            let Some(id) = sources.ids.get(name).copied() else {
                continue;
            };
            match world.run_system(id) {
                Ok(value) => {
                    if sources.values.get(name) != Some(&value) {
                        sources.values.insert(name.clone(), value);
                        sources.pending.insert(name.clone());
                    }
                }
                Err(error) => {
                    if sources.failed.insert(name.clone()) {
                        warn!("bevy_gooey: source `{name}` did not run: {error}");
                    }
                }
            }
        }
    });
}

/// The entity text is patched on: the node's own `Text`, else the first `Text` below it that is not
/// a view node itself.
fn text_target(world: &World, entity: Entity) -> Option<Entity> {
    if world.get::<Text>(entity).is_some() {
        return Some(entity);
    }
    world
        .get::<Children>(entity)?
        .iter()
        .filter(|child| world.get::<ViewNodeOrigin>(*child).is_none())
        .find_map(|child| text_target(world, child))
}

/// Runs `edit` on the commands of `entity` and applies them at once.
fn with_commands(world: &mut World, entity: Entity, edit: impl FnOnce(&mut EntityCommands)) {
    let mut queue = CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        edit(&mut commands.entity(entity));
    }
    queue.apply(world);
}

/// Walks a definition against what is drawn, spawning, patching and despawning the difference.
struct Patcher<'a> {
    registry: &'a ViewRegistry,
    words: &'a HashMap<String, String>,
    values: &'a HashMap<String, Value>,
    view: &'a str,
    warned: &'a mut HashSet<String>,
}

impl Patcher<'_> {
    /// What `path` reads now, with `item` as the value of `item`.
    fn lookup<'v>(&'v self, path: &str, item: Option<&'v Value>) -> Option<&'v Value> {
        let parsed = parse_path(path).ok()?;
        let base = if parsed.root == ITEM_ROOT {
            item?
        } else {
            self.values.get(&parsed.root)?
        };
        follow(base, &parsed.steps)
    }

    /// Says once per binding that it resolves to nothing.
    fn say_once(&mut self, key: String, message: String) {
        if self.warned.insert(key) {
            warn!("bevy_gooey: view `{}`: {message}", self.view);
        }
    }

    fn unresolved(&mut self, path: &str) {
        self.say_once(
            path.to_owned(),
            format!(
                "`{path}` resolves to nothing: its place draws the stub {}",
                stub(path)
            ),
        );
    }

    fn text_of(&mut self, text: &ViewText, item: Option<&Value>) -> String {
        let mut missing = Vec::new();
        let out = resolve_text(
            text,
            self.words,
            &|path| self.lookup(path, item).cloned(),
            &mut missing,
        );
        for path in missing {
            self.unresolved(&path);
        }
        out
    }

    /// The node's classes: its literal ones and, with a `class_by`, the case for the bound value.
    fn classes_of(&mut self, def: &ViewNode, path: &str, item: Option<&Value>) -> String {
        let mut classes = def.class.clone().unwrap_or_default();
        if let Some(by) = &def.class_by {
            let value = self.lookup(&by.path, item).and_then(scalar_text);
            match value {
                None => self.unresolved(&by.path),
                Some(value) => match by.cases.get(&value) {
                    Some(case) => {
                        classes.push(' ');
                        classes.push_str(case);
                    }
                    None => self.say_once(
                        format!("{path}:{value}"),
                        format!(
                            "at {path}: class_by has no case for `{value}`: the node gets none"
                        ),
                    ),
                },
            }
        }
        classes
    }

    /// An action's `with` merged with its `bind`, resolved now.
    fn arguments(
        &mut self,
        action: &ViewAction,
        item: Option<&Value>,
    ) -> (String, Map<String, Value>) {
        let mut args = action.with.clone();
        for (name, path) in &action.bind {
            match self.lookup(path, item).cloned() {
                Some(value) => {
                    args.insert(name.clone(), value);
                }
                None => self.unresolved(path),
            }
        }
        (action.verb.clone(), args)
    }

    fn holder(&self, world: &World, def: &ViewNode, entity: Entity, index: usize) -> Entity {
        self.registry
            .widget_entry(&def.widget)
            .and_then(|entry| entry.slot)
            .and_then(|slot| slot(world, entity, index))
            .unwrap_or(entity)
    }

    /// Spawns the node alone, under `parent`.
    fn create(
        &mut self,
        world: &mut World,
        def: &ViewNode,
        path: &str,
        parent: Entity,
        item: Option<&Value>,
        item_key: Option<&str>,
    ) -> Option<Live> {
        let entry = self.registry.widget_entry(&def.widget)?.clone();
        let text = def.text.as_ref().map(|text| self.text_of(text, item));
        let classes = self.classes_of(def, path, item);
        let entity = world.spawn(ChildOf(parent)).id();
        let ctx = ViewSpawnCtx {
            view: self.view.to_owned(),
            path: path.to_owned(),
            id: def.id.clone(),
            text: text.clone().unwrap_or_default(),
        };
        let registry = self.registry;
        with_commands(world, entity, |commands| {
            if let Err(message) = (entry.build)(commands, &def.props, &ctx) {
                error!(
                    "bevy_gooey: view `{}` at {path}: widget `{}`: {message}",
                    ctx.view, def.widget
                );
            }
            if !classes.trim().is_empty() {
                commands.insert(StyleClass::of(&classes));
            }
            for name in &def.mark {
                if let Some(unit) = registry.inner.marks.get(name).and_then(|mark| mark.unit) {
                    unit(commands);
                }
            }
            commands.insert(ViewNodeOrigin {
                view: ctx.view.clone(),
                path: path.to_owned(),
                id: def.id.clone(),
                item_key: item_key.map(str::to_owned),
            });
            if def.on_press.is_some() || def.on_change.is_some() {
                commands.insert(ViewCalls {
                    view: ctx.view.clone(),
                    path: path.to_owned(),
                    ..default()
                });
                commands.observe(view_press);
                commands.observe(view_change::<String>);
                commands.observe(view_change::<f32>);
                commands.observe(view_change::<bool>);
                commands.observe(view_change::<usize>);
            }
        });
        Some(Live {
            entity,
            text,
            classes,
            marks: BTreeMap::new(),
            anchor: None,
            value: None,
            words: BTreeMap::new(),
            options: None,
            kids: if def.each.is_some() {
                Kids::Each(Vec::new())
            } else {
                Kids::Plain(def.children.iter().map(|_| None).collect())
            },
        })
    }

    /// Brings the node `live` (and what is below it) to what `def` says now.
    #[allow(clippy::too_many_arguments)]
    fn node(
        &mut self,
        world: &mut World,
        def: &ViewNode,
        path: &str,
        parent: Entity,
        item: Option<&Value>,
        item_key: Option<&str>,
        live: &mut Option<Live>,
    ) {
        let shown = match &def.when {
            None => true,
            Some(when) => match self.lookup(when, item) {
                Some(Value::Bool(flag)) => *flag,
                Some(_) => false,
                None => {
                    self.unresolved(when);
                    false
                }
            },
        };
        if !shown {
            if let Some(gone) = live.take() {
                despawn(world, gone.entity);
            }
            return;
        }
        if live
            .as_ref()
            .is_some_and(|node| world.get_entity(node.entity).is_err())
        {
            *live = None;
        }
        if live.is_none() {
            *live = self.create(world, def, path, parent, item, item_key);
        }
        let Some(node) = live.as_mut() else {
            return;
        };
        self.patch(world, def, path, item, node);
        self.children(world, def, path, item, node);
    }

    /// Writes what differs from `node`: the words, the classes, the data marks, the anchor.
    fn patch(
        &mut self,
        world: &mut World,
        def: &ViewNode,
        path: &str,
        item: Option<&Value>,
        node: &mut Live,
    ) {
        if let Some(text) = &def.text {
            let text = self.text_of(text, item);
            if node.text.as_deref() != Some(text.as_str()) {
                if let Some(target) = text_target(world, node.entity)
                    && let Some(mut shown) = world.get_mut::<Text>(target)
                {
                    shown.0.clone_from(&text);
                }
                node.text = Some(text);
            }
        }
        if def.class_by.is_some() {
            let classes = self.classes_of(def, path, item);
            if classes != node.classes {
                with_commands(world, node.entity, |commands| {
                    commands.insert(StyleClass::of(&classes));
                });
                node.classes = classes;
            }
        }
        for (name, bound) in &def.mark_bind {
            let Some(value) = self.lookup(bound, item).cloned() else {
                self.unresolved(bound);
                continue;
            };
            if node.marks.get(name) == Some(&value) {
                continue;
            }
            let Some(apply) = self
                .registry
                .inner
                .marks
                .get(name)
                .and_then(|mark| mark.data)
            else {
                continue;
            };
            let mut failure = None;
            with_commands(world, node.entity, |commands| {
                failure = apply(commands, &value).err();
            });
            if let Some(message) = failure {
                self.say_once(
                    format!("{path}:{name}"),
                    format!("at {path}: mark `{name}` cannot take {value}: {message}"),
                );
            }
            node.marks.insert(name.clone(), value);
        }
        if def.on_press.is_some() || def.on_change.is_some() {
            let calls = ViewCalls {
                view: self.view.to_owned(),
                path: path.to_owned(),
                press: def
                    .on_press
                    .as_ref()
                    .map(|action| self.arguments(action, item)),
                change: def
                    .on_change
                    .as_ref()
                    .map(|action| self.arguments(action, item)),
            };
            if let Some(mut current) = world.get_mut::<ViewCalls>(node.entity) {
                current.set_if_neq(calls);
            }
        }
        let registry = self.registry;
        if let Some(entry) = registry.widget_entry(&def.widget) {
            for (prop, show) in &entry.words {
                let Some(Value::String(key)) = def.props.get(prop) else {
                    continue;
                };
                let text = self.words.get(key).cloned().unwrap_or_else(|| stub(key));
                if node.words.get(prop) != Some(&text) {
                    with_commands(world, node.entity, |commands| show(commands, &text));
                    node.words.insert(prop.clone(), text);
                }
            }
        }
        if let Some(bound) = &def.options {
            match self.lookup(bound, item).cloned() {
                None => self.unresolved(bound),
                Some(value) if node.options.as_ref() != Some(&value) => {
                    let words: Option<Vec<String>> = value.as_array().and_then(|list| {
                        list.iter()
                            .map(|word| word.as_str().map(str::to_owned))
                            .collect()
                    });
                    let show = registry
                        .widget_entry(&def.widget)
                        .and_then(|entry| entry.options);
                    match (words, show) {
                        (Some(words), Some(show)) => {
                            if let Err(message) = show(world, node.entity, &words) {
                                self.say_once(
                                    format!("{path}:options"),
                                    format!("at {path}: the options cannot be shown: {message}"),
                                );
                            }
                        }
                        (None, _) => self.say_once(
                            format!("{path}:options"),
                            format!("at {path}: `{bound}` is {value}, not a list of strings: the options stay as they were"),
                        ),
                        (_, None) => {}
                    }
                    node.options = Some(value);
                }
                Some(_) => {}
            }
        }
        if let Some(bound) = &def.value {
            match self.lookup(bound, item).cloned() {
                None => self.unresolved(bound),
                Some(value) if node.value.as_ref() != Some(&value) => {
                    let show = self
                        .registry
                        .widget_entry(&def.widget)
                        .and_then(|entry| entry.value);
                    if let Some(show) = show {
                        let mut failure = None;
                        with_commands(world, node.entity, |commands| {
                            failure = show(commands, &value).err();
                        });
                        if let Some(message) = failure {
                            self.say_once(
                                format!("{path}:value"),
                                format!("at {path}: the value {value} cannot be shown: {message}"),
                            );
                        }
                    }
                    node.value = Some(value);
                }
                Some(_) => {}
            }
        }
        if let Some(bound) = &def.anchor {
            let target = match self.lookup(bound, item) {
                Some(value) => value.as_u64().and_then(Entity::try_from_bits),
                None => {
                    self.unresolved(bound);
                    None
                }
            };
            if target != node.anchor {
                with_commands(world, node.entity, |commands| match target {
                    Some(target) => {
                        commands.insert(crate::WorldAnchor::new(target));
                    }
                    None => {
                        commands.remove::<crate::WorldAnchor>();
                    }
                });
                node.anchor = target;
            }
        }
    }

    fn children(
        &mut self,
        world: &mut World,
        def: &ViewNode,
        path: &str,
        item: Option<&Value>,
        node: &mut Live,
    ) {
        let entity = node.entity;
        let holders: Vec<Entity> = (0..def.children.len())
            .map(|index| self.holder(world, def, entity, index))
            .collect();
        let mut desired: Vec<(Entity, Entity)> = Vec::new();
        match &mut node.kids {
            Kids::Plain(kids) => {
                for (index, child) in def.children.iter().enumerate() {
                    let Some(slot) = kids.get_mut(index) else {
                        continue;
                    };
                    let child_path = format!("{path}.children[{index}]");
                    self.node(world, child, &child_path, holders[index], item, None, slot);
                    if let Some(drawn) = slot {
                        desired.push((holders[index], drawn.entity));
                    }
                }
            }
            Kids::Each(drawn) => {
                let items: Vec<Value> = match def
                    .each
                    .as_deref()
                    .map(|each| (each, self.lookup(each, item)))
                {
                    Some((_, Some(Value::Array(items)))) => items.clone(),
                    Some((each, None)) => {
                        self.unresolved(each);
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
                let mut old = std::mem::take(drawn);
                let mut next: Vec<(String, Vec<Option<Live>>)> = Vec::new();
                for element in &items {
                    let key = def
                        .key
                        .as_deref()
                        .and_then(|key| self.lookup(key, Some(element)))
                        .and_then(scalar_text);
                    let Some(key) = key else {
                        self.say_once(
                            format!("{path}:key"),
                            format!("at {path}: an item has no `key`: it is not drawn"),
                        );
                        continue;
                    };
                    if next.iter().any(|(seen, _)| *seen == key) {
                        self.say_once(
                            format!("{path}:key:{key}"),
                            format!("at {path}: the key `{key}` is repeated: the later item is not drawn"),
                        );
                        continue;
                    }
                    let mut groups = match old.iter().position(|(seen, _)| *seen == key) {
                        Some(at) => old.remove(at).1,
                        None => def.children.iter().map(|_| None).collect(),
                    };
                    for (index, child) in def.children.iter().enumerate() {
                        let Some(slot) = groups.get_mut(index) else {
                            continue;
                        };
                        let child_path = format!("{path}.children[{index}]");
                        self.node(
                            world,
                            child,
                            &child_path,
                            holders[index],
                            Some(element),
                            Some(&key),
                            slot,
                        );
                    }
                    next.push((key, groups));
                }
                for (_, groups) in old {
                    for gone in groups.into_iter().flatten() {
                        despawn(world, gone.entity);
                    }
                }
                for (_, groups) in &next {
                    for (index, slot) in groups.iter().enumerate() {
                        if let Some(drawn) = slot {
                            desired.push((holders[index], drawn.entity));
                        }
                    }
                }
                *drawn = next;
            }
        }
        put_in_order(world, &desired);
    }
}

fn despawn(world: &mut World, entity: Entity) {
    if let Ok(entity) = world.get_entity_mut(entity) {
        entity.despawn();
    }
}

/// Puts the view's children of each holder in the order wanted, after the children the widget has
/// of its own. Writes only when the order differs.
fn put_in_order(world: &mut World, desired: &[(Entity, Entity)]) {
    let mut by_holder: BTreeMap<Entity, Vec<Entity>> = BTreeMap::new();
    for (holder, child) in desired {
        by_holder.entry(*holder).or_default().push(*child);
    }
    for (holder, wanted) in by_holder {
        let current: Vec<Entity> = world
            .get::<Children>(holder)
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        let wanted_set: HashSet<Entity> = wanted.iter().copied().collect();
        let mut order: Vec<Entity> = current
            .iter()
            .copied()
            .filter(|child| !wanted_set.contains(child))
            .collect();
        order.extend(wanted);
        if order != current {
            world.entity_mut(holder).replace_children(&order);
        }
    }
}

/// Patches the view of `root` to what its sources say now.
fn sync_instance(world: &mut World, root: Entity) {
    let Some(mut instance) = world.entity_mut(root).take::<ViewInstance>() else {
        return;
    };
    let registry = world.resource::<ViewRegistry>().clone();
    world.resource_scope(|world, words: Mut<ViewWords>| {
        world.resource_scope(|world, sources: Mut<ViewSources>| {
            let mut sync = Patcher {
                registry: &registry,
                words: &words.0,
                values: &sources.values,
                view: &instance.view,
                warned: &mut instance.warned,
            };
            let def = Arc::clone(&instance.def);
            sync.node(
                world,
                &def.root,
                "root",
                root,
                None,
                None,
                &mut instance.tree,
            );
        });
    });
    world.entity_mut(root).insert(instance);
}

/// The type names of the components and resources a respawn carries to the new node of the same
/// `id`. The classification of every state type is in `docs/guide/views.md` and held by
/// `tests/every_gooey_state_is_classified.rs`.
pub const CARRIED_STATE: &[&str] = &[
    "ScrollPosition",
    "Selected",
    "Checked",
    "SliderValue",
    "InputFocus",
    "TextInputValue",
    "SplitFraction",
    "TabsValue",
    "SectionOpen",
    "ChoiceValue",
    "ToggleGroupValue",
    "NumberValue",
    "RadialValue",
    "ColorValue",
    "BindingValue",
    "CardSelection",
    "ComboValue",
    "TableSort",
    "TableSelection",
    "TableCursor",
    "TableWidths",
];

/// Puts a saved value back on the new node.
type Restore = Box<dyn FnOnce(&mut EntityWorldMut) + Send + Sync>;

/// Copies a component of `entity`, to be put on the new node.
fn carry<C: Component + Clone>(world: &World, entity: Entity, into: &mut Vec<Restore>) {
    if let Some(value) = world.get::<C>(entity).cloned() {
        into.push(Box::new(move |node| {
            node.insert(value);
        }));
    }
}

/// Every person-entered component of `entity` that [`CARRIED_STATE`] names.
fn carried_by(world: &World, entity: Entity) -> Vec<Restore> {
    let mut saved = Vec::new();
    carry::<ScrollPosition>(world, entity, &mut saved);
    carry::<Selected>(world, entity, &mut saved);
    carry::<Checked>(world, entity, &mut saved);
    carry::<bevy::ui_widgets::SliderValue>(world, entity, &mut saved);
    carry::<TextInputValue>(world, entity, &mut saved);
    carry::<SplitFraction>(world, entity, &mut saved);
    carry::<TabsValue>(world, entity, &mut saved);
    carry::<SectionOpen>(world, entity, &mut saved);
    carry::<ChoiceValue>(world, entity, &mut saved);
    carry::<ToggleGroupValue>(world, entity, &mut saved);
    carry::<NumberValue>(world, entity, &mut saved);
    carry::<RadialValue>(world, entity, &mut saved);
    carry::<ColorValue>(world, entity, &mut saved);
    carry::<BindingValue>(world, entity, &mut saved);
    carry::<CardSelection>(world, entity, &mut saved);
    carry::<ComboValue>(world, entity, &mut saved);
    carry::<TableSort>(world, entity, &mut saved);
    carry::<TableSelection>(world, entity, &mut saved);
    carry::<TableCursor>(world, entity, &mut saved);
    carry::<TableWidths>(world, entity, &mut saved);
    saved
}

/// A node's identity across a respawn: its `id`, and the keys of the `for` items it is in.
type NodeKey = (String, String);

/// Visits every drawn node with its definition and its [`NodeKey`] (when it has an `id`).
fn walk_live<'a>(
    def: &'a ViewNode,
    live: &'a Live,
    items: &str,
    visit: &mut impl FnMut(&'a ViewNode, &'a Live, Option<NodeKey>),
) {
    visit(
        def,
        live,
        def.id.as_ref().map(|id| (id.clone(), items.to_owned())),
    );
    match &live.kids {
        Kids::Plain(kids) => {
            for (child, kid) in def.children.iter().zip(kids) {
                if let Some(kid) = kid {
                    walk_live(child, kid, items, visit);
                }
            }
        }
        Kids::Each(each) => {
            for (key, groups) in each {
                let items = format!("{items}/{key}");
                for (child, kid) in def.children.iter().zip(groups) {
                    if let Some(kid) = kid {
                        walk_live(child, kid, &items, visit);
                    }
                }
            }
        }
    }
}

/// The scrollers a widget builds for itself under the node of `entity`: every descendant that
/// scrolls (its `Node::overflow` is `Scroll` on an axis) and is not a view node, in tree order.
/// Every `Node` carries a [`ScrollPosition`], so the overflow is what tells a scroller from a node. A view node with an `id`
/// is not entered: it carries its own state, scrollers included.
fn inner_scrollers(world: &World, entity: Entity) -> Vec<Entity> {
    let mut found = Vec::new();
    let mut stack: Vec<Entity> = world
        .get::<Children>(entity)
        .map(|children| children.iter().rev().collect())
        .unwrap_or_default();
    while let Some(at) = stack.pop() {
        let origin = world.get::<ViewNodeOrigin>(at);
        if origin.is_some_and(|origin| origin.id.is_some()) {
            continue;
        }
        let scrolls = world.get::<Node>(at).is_some_and(|node| {
            node.overflow.x == OverflowAxis::Scroll || node.overflow.y == OverflowAxis::Scroll
        });
        if origin.is_none() && scrolls && world.get::<ScrollPosition>(at).is_some() {
            found.push(at);
        }
        if let Some(children) = world.get::<Children>(at) {
            stack.extend(children.iter().rev());
        }
    }
    found
}

/// What a respawn carries.
#[derive(Default)]
struct Carried {
    nodes: HashMap<NodeKey, Vec<Restore>>,
    /// The scroll of a widget's inner scrollers: its node's key and the scroller's index among
    /// the widget's scrollers in tree order.
    scrollers: HashMap<(NodeKey, usize), ScrollPosition>,
    focus: Option<NodeKey>,
}

/// Saves the person-entered state of every node of the view of `instance` that has an `id`, and
/// the scroll of the inner scrollers of its widget.
fn capture(world: &World, instance: &ViewInstance) -> Carried {
    let mut carried = Carried::default();
    let Some(tree) = &instance.tree else {
        return carried;
    };
    let mut keys: HashMap<Entity, NodeKey> = HashMap::new();
    walk_live(&instance.def.root, tree, "", &mut |def, live, key| {
        let Some(key) = key else {
            return;
        };
        // A bound `value` is the source's to say: it is shown again from the source.
        if def.value.is_none() {
            carried
                .nodes
                .insert(key.clone(), carried_by(world, live.entity));
            for (index, scroller) in inner_scrollers(world, live.entity).into_iter().enumerate() {
                if let Some(scroll) = world.get::<ScrollPosition>(scroller) {
                    carried
                        .scrollers
                        .insert((key.clone(), index), scroll.clone());
                }
            }
        }
        keys.insert(live.entity, key);
    });
    // The focus goes to the node of the same id: the nearest one at or above what holds it.
    let mut at = world.resource::<InputFocus>().get();
    while let Some(entity) = at {
        if let Some(key) = keys.get(&entity) {
            carried.focus = Some(key.clone());
            break;
        }
        at = world.get::<ChildOf>(entity).map(ChildOf::parent);
    }
    carried
}

/// Puts what [`capture`] saved on the nodes of the same id of the rebuilt view, and moves the focus
/// to its node.
fn restore(world: &mut World, root: Entity, mut carried: Carried) {
    let mut nodes: Vec<(NodeKey, Entity)> = Vec::new();
    if let Some(instance) = world.get::<ViewInstance>(root)
        && let Some(tree) = &instance.tree
    {
        walk_live(&instance.def.root, tree, "", &mut |_, live, key| {
            nodes.extend(key.map(|key| (key, live.entity)));
        });
    }
    for (key, entity) in nodes {
        if let Some(restores) = carried.nodes.remove(&key)
            && let Ok(mut node) = world.get_entity_mut(entity)
        {
            for restore in restores {
                restore(&mut node);
            }
        }
        for (index, scroller) in inner_scrollers(world, entity).into_iter().enumerate() {
            if let Some(scroll) = carried.scrollers.remove(&(key.clone(), index))
                && let Ok(mut node) = world.get_entity_mut(scroller)
            {
                node.insert(scroll);
            }
        }
        if carried.focus.as_ref() == Some(&key) {
            world
                .resource_mut::<InputFocus>()
                .set(entity, FocusCause::Navigated);
        }
    }
}

/// Whether a gesture is in progress: a respawn waits for it to end.
fn gesture_in_progress(world: &mut World) -> bool {
    if world
        .get_resource::<DragState>()
        .is_some_and(DragState::is_dragging)
    {
        return true;
    }
    let mut holds = world.query::<&HoldProgress>();
    holds.iter(world).any(|hold| hold.0 > 0.0)
}

/// Rebuilds the view of `root` from `def`, carrying what the person entered. A definition that
/// fails [`check`] is refused and the view stays as it was.
fn respawn(world: &mut World, root: Entity, def: ViewDef) {
    let registry = world.resource::<ViewRegistry>().clone();
    let words = ViewWords(world.resource::<ViewWords>().0.clone());
    let problems = check(&def, &registry, &words);
    let Some(mut instance) = world.entity_mut(root).take::<ViewInstance>() else {
        return;
    };
    if !problems.is_empty() {
        for problem in &problems {
            error!(
                "bevy_gooey: view `{}` at {}: {} (the view stays as it was)",
                instance.view, problem.path, problem.message
            );
        }
        instance.refused = Some(def);
        world.entity_mut(root).insert(instance);
        return;
    }
    let carried = capture(world, &instance);
    if let Some(tree) = instance.tree.take() {
        despawn(world, tree.entity);
    }
    let mut roots = BTreeSet::new();
    source_roots(&def.root, &mut roots);
    evaluate_sources(world, &roots);
    instance.def = Arc::new(def);
    instance.roots = roots;
    instance.warned.clear();
    instance.refused = None;
    instance.waiting = false;
    world.entity_mut(root).insert(instance);
    sync_instance(world, root);
    restore(world, root, carried);
}

/// The views whose definition in [`ViewDefs`] is not the one they were built from.
fn stale_views(world: &mut World) -> Vec<(Entity, ViewDef)> {
    let mut query = world.query::<(Entity, &ViewInstance)>();
    let defs = world.resource::<ViewDefs>();
    query
        .iter(world)
        .filter_map(|(entity, instance)| {
            let wanted = defs.0.get(&instance.view)?;
            let differs = *wanted != *instance.def && instance.refused.as_ref() != Some(wanted);
            differs.then(|| (entity, wanted.clone()))
        })
        .collect()
}

/// Every frame: respawns the views whose definition changed, runs the sources the live views name
/// and patches the views whose values or words changed.
fn bind_views(world: &mut World) {
    let words_changed = world.resource_ref::<ViewWords>().is_changed();
    let defs_changed = world.resource_ref::<ViewDefs>().is_changed();
    let mut waiting = world.query::<&ViewInstance>();
    let any_waiting = waiting.iter(world).any(|instance| instance.waiting);
    if defs_changed || any_waiting {
        let stale = stale_views(world);
        if !stale.is_empty() {
            if gesture_in_progress(world) {
                for (entity, _) in stale {
                    if let Some(mut instance) = world.get_mut::<ViewInstance>(entity) {
                        instance.waiting = true;
                    }
                }
            } else {
                for (entity, def) in stale {
                    respawn(world, entity, def);
                }
            }
        } else {
            let mut all = world.query::<&mut ViewInstance>();
            for mut instance in all.iter_mut(world) {
                instance.waiting = false;
            }
        }
    }
    let mut query = world.query::<(Entity, &ViewInstance)>();
    let mut roots: Vec<(Entity, BTreeSet<String>)> = query
        .iter(world)
        .map(|(entity, instance)| (entity, instance.roots.clone()))
        .collect();
    roots.sort_by_key(|(entity, _)| *entity);
    let names: BTreeSet<String> = roots.iter().flat_map(|(_, names)| names.clone()).collect();
    evaluate_sources(world, &names);
    let pending = std::mem::take(&mut world.resource_mut::<ViewSources>().pending);
    for (entity, names) in roots {
        if words_changed || names.iter().any(|name| pending.contains(name)) {
            sync_instance(world, entity);
        }
    }
}

/// Builds the view a [`ViewRoot`] names, as the root's single child. Refuses a view that fails
/// [`check`], or is not in [`ViewDefs`], with every problem logged and nothing spawned.
fn build_view(world: &mut World, root: Entity) {
    let Some(view) = world.get::<ViewRoot>(root).map(|root| root.view.clone()) else {
        return;
    };
    let Some(def) = world.resource::<ViewDefs>().0.get(&view).cloned() else {
        error!("bevy_gooey: view `{view}` is not in ViewDefs: nothing is spawned for it");
        return;
    };
    let registry = world.resource::<ViewRegistry>().clone();
    let words = ViewWords(world.resource::<ViewWords>().0.clone());
    let problems = check(&def, &registry, &words);
    if !problems.is_empty() {
        for problem in &problems {
            error!(
                "bevy_gooey: view `{view}` at {}: {}",
                problem.path, problem.message
            );
        }
        return;
    }
    let mut roots = BTreeSet::new();
    source_roots(&def.root, &mut roots);
    evaluate_sources(world, &roots);
    world.entity_mut(root).insert(ViewInstance {
        view,
        def: Arc::new(def),
        roots,
        tree: None,
        warned: HashSet::new(),
        refused: None,
        waiting: false,
    });
    sync_instance(world, root);
}

/// Builds the tree of a [`ViewRoot`] the moment it is added.
fn view_root_added(added: On<Add<ViewRoot>>, mut commands: Commands) {
    let root = added.entity;
    commands.queue(move |world: &mut World| build_view(world, root));
}

/// Views: [`ViewDefs`], [`ViewWords`], the [`ViewRegistry`] of the catalogue (unless the host
/// inserted its own first) and the observer that builds a [`ViewRoot`]'s tree. Not in
/// [`crate::GooeyPlugins`]: a host that reads views adds it.
pub struct GooeyViewPlugin;

impl Plugin for GooeyViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewDefs>()
            .init_resource::<ViewWords>()
            .init_resource::<ViewSources>()
            .init_resource::<ViewVerbs>()
            .world_mut()
            .get_resource_or_insert_with(ViewRegistry::gooey);
        app.add_observer(view_root_added).add_systems(
            Update,
            bind_views
                .in_set(ViewSet::Bind)
                .before(crate::GooeySystems::Navigate),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_distance_counts_edits() {
        assert_eq!(edit_distance("buton", "button"), 1);
        assert_eq!(edit_distance("", "ab"), 2);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }

    #[test]
    fn a_path_is_a_root_with_fields_and_indexes() {
        let path = parse_path("item.tags[2].name").unwrap();
        assert_eq!(path.root, "item");
        assert_eq!(
            path.steps,
            [
                PathStep::Field("tags".into()),
                PathStep::Index(2),
                PathStep::Field("name".into())
            ]
        );
        for bad in [
            "a + b", "f(x)", "a b", "a.", ".a", "a[x]", "a..b", "", "A.b", "a[1",
        ] {
            assert!(parse_path(bad).is_err(), "`{bad}` is not a path");
        }
        assert!(parse_path("a + b").unwrap_err().contains(NOT_A_PATH));
    }
}
