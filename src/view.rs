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

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bevy::ecs::system::EntityCommands;
use bevy::ecs::world::CommandQueue;
use bevy::prelude::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::style_sheet::{StyleClass, is_class_name};

mod builtin;

pub use builtin::*;

/// The version of the view format this crate reads. A [`ViewDef`] of another version is refused by
/// [`check`].
pub const VIEW_VERSION: u32 = 1;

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
}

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
#[allow(dead_code)] // read by the binding pass
pub(crate) enum PathStep {
    /// `.field`
    Field(String),
    /// `[index]`
    Index(usize),
}

/// A parsed path: `<root>(.<field>|[<index>])*`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)] // read by the binding pass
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

    fn check_path(&mut self, at: String, path: &str) {
        if let Err(message) = parse_path(path) {
            self.problem(at, message);
        }
    }

    fn node(&mut self, node: &ViewNode, path: &str, repeated: bool) {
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
            self.check_path(format!("{path}.mark_bind.{name}"), bound);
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
            self.text(text, &format!("{path}.text"));
        }
        for (field, bound) in [
            ("when", &node.when),
            ("for", &node.each),
            ("key", &node.key),
            ("anchor", &node.anchor),
            ("value", &node.value),
        ] {
            if let Some(bound) = bound {
                self.check_path(format!("{path}.{field}"), bound);
            }
        }
        if let Some(class_by) = &node.class_by {
            self.check_path(format!("{path}.class_by.path"), &class_by.path);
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
                for (name, bound) in &action.bind {
                    self.check_path(format!("{path}.{field}.bind.{name}"), bound);
                }
            }
        }
        for (index, child) in node.children.iter().enumerate() {
            self.node(
                child,
                &format!("{path}.children[{index}]"),
                node.each.is_some(),
            );
        }
    }

    fn text(&mut self, text: &ViewText, at: &str) {
        match text {
            ViewText::Word(key) => {
                if !self.word_exists(key) {
                    self.missing_word(at.to_owned(), key);
                }
            }
            ViewText::Bind(bound) => self.check_path(at.to_owned(), bound),
            ViewText::Format { word, args } => {
                if !self.word_exists(word) {
                    self.missing_word(format!("{at}.word"), word);
                }
                for (name, bound) in args {
                    self.check_path(format!("{at}.args.{name}"), bound);
                }
            }
            ViewText::Glyph(_) => {}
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
    checker.node(&def.root, "root", false);
    checker.problems
}

/// A word's text with its `{placeholder}`s filled from `lookup`, which answers a path with a value
/// (a path that answers nothing draws the stub `⟨path⟩`).
fn resolve_text(
    text: &ViewText,
    words: &HashMap<String, String>,
    lookup: &dyn Fn(&str) -> Option<Value>,
) -> String {
    match text {
        ViewText::Glyph(glyph) => glyph.clone(),
        ViewText::Word(key) => words.get(key).cloned().unwrap_or_else(|| stub(key)),
        ViewText::Bind(path) => lookup(path)
            .as_ref()
            .and_then(scalar_text)
            .unwrap_or_else(|| stub(path)),
        ViewText::Format { word, args } => {
            let Some(template) = words.get(word) else {
                return stub(word);
            };
            let mut out = template.clone();
            for (name, path) in args {
                let value = lookup(path)
                    .as_ref()
                    .and_then(scalar_text)
                    .unwrap_or_else(|| stub(path));
                out = out.replace(&format!("{{{name}}}"), &value);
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
    let words = world.resource::<ViewWords>().0.clone();
    let problems = check(&def, &registry, &ViewWords(words.clone()));
    if !problems.is_empty() {
        for problem in &problems {
            error!(
                "bevy_gooey: view `{view}` at {}: {}",
                problem.path, problem.message
            );
        }
        return;
    }
    let builder = Builder {
        registry: &registry,
        words: &words,
        view: &view,
    };
    builder.spawn(world, root, &def.root, "root".to_owned());
}

struct Builder<'a> {
    registry: &'a ViewRegistry,
    words: &'a HashMap<String, String>,
    view: &'a str,
}

impl Builder<'_> {
    /// Spawns `node` and its children under `parent`, and returns the node's entity.
    fn spawn(&self, world: &mut World, parent: Entity, node: &ViewNode, path: String) -> Entity {
        let entity = world.spawn(ChildOf(parent)).id();
        let Some(entry) = self.registry.widget_entry(&node.widget).cloned() else {
            return entity;
        };
        let text = node
            .text
            .as_ref()
            .map(|text| resolve_text(text, self.words, &|_| None))
            .unwrap_or_default();
        let ctx = ViewSpawnCtx {
            view: self.view.to_owned(),
            path: path.clone(),
            id: node.id.clone(),
            text,
        };
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, world);
            let mut entity_commands = commands.entity(entity);
            if let Err(message) = (entry.build)(&mut entity_commands, &node.props, &ctx) {
                error!(
                    "bevy_gooey: view `{}` at {path}: widget `{}`: {message}",
                    self.view, node.widget
                );
            }
            if let Some(class) = &node.class {
                entity_commands.insert(StyleClass::of(class));
            }
            for name in &node.mark {
                if let Some(unit) = self
                    .registry
                    .inner
                    .marks
                    .get(name)
                    .and_then(|mark| mark.unit)
                {
                    unit(&mut entity_commands);
                }
            }
            entity_commands.insert(ViewNodeOrigin {
                view: self.view.to_owned(),
                path: path.clone(),
                id: node.id.clone(),
                item_key: None,
            });
        }
        queue.apply(world);
        for (index, child) in node.children.iter().enumerate() {
            let holder = entry
                .slot
                .and_then(|slot| slot(world, entity, index))
                .unwrap_or(entity);
            self.spawn(world, holder, child, format!("{path}.children[{index}]"));
        }
        entity
    }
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
            .world_mut()
            .get_resource_or_insert_with(ViewRegistry::gooey);
        app.add_observer(view_root_added);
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
