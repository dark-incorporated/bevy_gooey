//! Every `derive(Component)` and `derive(Resource)` type in this crate is classified once, so a
//! respawned view carries exactly the state a person entered and nothing else.
//!
//! - `Carried`: person-entered state on a node; a respawn copies it to the new node of the same `id`.
//! - `Owned`: state the node's own widget holds and rebuilds; a respawn resets it.
//! - `Waits`: a gesture in progress; a respawn waits until it ends.
//! - `Outlives`: a resource; it is not on a node, so a respawn does not touch it.
//! - `NotState`: look, wiring or a cache; nothing a person entered.
#![cfg(feature = "views")]

use std::collections::BTreeSet;
use std::path::Path;

use bevy_gooey::CARRIED_STATE;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Carried,
    Owned,
    Waits,
    Outlives,
    NotState,
}

/// Bevy's own components and resources a view carries: not in this crate's sources.
const BEVY_CARRIED: &[&str] = &[
    "ScrollPosition",
    "Selected",
    "Checked",
    "SliderValue",
    "InputFocus",
];

const CLASSES: &[(&str, Class)] = &[
    ("AnchorPinned", Class::NotState),
    ("AreaCaret", Class::NotState),
    ("AreaField", Class::NotState),
    ("AreaGrab", Class::NotState),
    ("AreaMarker", Class::NotState),
    ("AreaRail", Class::NotState),
    ("AreaThumb", Class::NotState),
    ("Armed", Class::NotState),
    ("Arriving", Class::NotState),
    ("AspectBox", Class::NotState),
    ("BadgesShown", Class::Outlives),
    ("BarWidth", Class::NotState),
    ("BindingSettings", Class::Outlives),
    ("BindingValue", Class::Carried),
    ("BorderPx", Class::NotState),
    ("BoxSize", Class::NotState),
    ("ButtonVariant", Class::NotState),
    ("Capturing", Class::Owned),
    ("CardCursor", Class::NotState),
    ("CardGrid", Class::NotState),
    ("CardRef", Class::NotState),
    ("CardSelection", Class::Carried),
    ("CardWidth", Class::NotState),
    ("CascadeBase", Class::NotState),
    ("Catcher", Class::NotState),
    ("CellWidth", Class::NotState),
    ("ChipStartsOn", Class::NotState),
    ("ChoiceCount", Class::NotState),
    ("ChoiceValue", Class::Carried),
    ("ChordText", Class::NotState),
    ("ClickCount", Class::NotState),
    ("CodeCompletions", Class::NotState),
    ("CodeEditor", Class::Owned),
    ("CodeEditorSettings", Class::Outlives),
    ("CodeEditorValue", Class::NotState),
    ("CodeFind", Class::Owned),
    ("CodeHover", Class::NotState),
    ("CodeIndentation", Class::NotState),
    ("CodeMarkdown", Class::NotState),
    ("CodeMinimap", Class::NotState),
    ("CodePart", Class::NotState),
    ("CodeSoftWrap", Class::NotState),
    ("CodeWrapIndent", Class::NotState),
    ("ColorArea", Class::NotState),
    ("ColorPicker", Class::Owned),
    ("ColorRail", Class::NotState),
    ("ColorStrip", Class::NotState),
    ("ColorSwatch", Class::NotState),
    ("ColorTrack", Class::NotState),
    ("ColorValue", Class::Carried),
    ("ComboField", Class::Owned),
    ("ComboListOpen", Class::Owned),
    ("ComboNote", Class::NotState),
    ("ComboRow", Class::NotState),
    ("ComboValue", Class::Carried),
    ("Combobox", Class::NotState),
    ("CommandList", Class::Outlives),
    ("CommandPalette", Class::Owned),
    ("Confirm", Class::NotState),
    ("ConfirmButton", Class::NotState),
    ("ContextMenu", Class::NotState),
    ("ContextTarget", Class::NotState),
    ("ControlSize", Class::NotState),
    ("ControlText", Class::NotState),
    ("Cooldown", Class::NotState),
    ("CornerBadge", Class::NotState),
    ("DefaultButton", Class::NotState),
    ("Diagnostics", Class::NotState),
    ("Dialog", Class::Owned),
    ("Disabled", Class::NotState),
    ("DividerThickness", Class::NotState),
    ("Dock", Class::NotState),
    ("DockDrag", Class::NotState),
    ("DockGroup", Class::NotState),
    ("DockNode", Class::NotState),
    ("DockPanel", Class::NotState),
    ("DockShown", Class::NotState),
    ("DockTab", Class::NotState),
    ("DragLabel", Class::NotState),
    ("DragPayload", Class::NotState),
    ("DragSettings", Class::Outlives),
    ("DragSource", Class::NotState),
    ("DragState", Class::Waits),
    ("Dragging", Class::NotState),
    ("DropCandidate", Class::NotState),
    ("DropRefusing", Class::NotState),
    ("DropTarget", Class::NotState),
    ("DropZone", Class::NotState),
    ("EdgeGrab", Class::NotState),
    ("Elevated", Class::NotState),
    ("FieldProblem", Class::NotState),
    ("FindCount", Class::NotState),
    ("FindField", Class::NotState),
    ("FocusRegion", Class::NotState),
    ("FoldRanges", Class::NotState),
    ("FollowMemory", Class::NotState),
    ("FrameLayer", Class::NotState),
    ("Framed", Class::NotState),
    ("GapPx", Class::NotState),
    ("GhostPart", Class::NotState),
    ("GooeyFonts", Class::Outlives),
    ("GooeyFrames", Class::Outlives),
    ("GooeySkin", Class::Outlives),
    ("GroupHold", Class::NotState),
    ("GroupIndex", Class::NotState),
    ("GroupReveal", Class::NotState),
    ("Highlights", Class::NotState),
    ("HoldProgress", Class::Waits),
    ("HoldSettings", Class::Outlives),
    ("HoldState", Class::Waits),
    ("HoldToConfirm", Class::NotState),
    ("HostGeometry", Class::NotState),
    ("HostPaints", Class::Outlives),
    ("HoverGroup", Class::NotState),
    ("Icon", Class::NotState),
    ("IconMissing", Class::NotState),
    ("IconSize", Class::NotState),
    ("IconTab", Class::NotState),
    ("IconTone", Class::NotState),
    ("Indicating", Class::NotState),
    ("IndicatorPuck", Class::NotState),
    ("InkFollow", Class::NotState),
    ("InkOverride", Class::NotState),
    ("InputDevice", Class::Outlives),
    ("InspectMixed", Class::NotState),
    ("InspectRow", Class::NotState),
    ("Inspector", Class::NotState),
    ("InstantMotion", Class::NotState),
    ("LayoutGap", Class::NotState),
    ("LayoutTravel", Class::NotState),
    ("Leave", Class::NotState),
    ("Leaving", Class::NotState),
    ("Led", Class::NotState),
    ("LedSize", Class::NotState),
    ("LedWord", Class::NotState),
    ("Lift", Class::NotState),
    ("LinkTarget", Class::NotState),
    ("ListView", Class::NotState),
    ("Loading", Class::NotState),
    ("LoadingHold", Class::NotState),
    ("LoadingSpinner", Class::NotState),
    ("MarkPart", Class::NotState),
    ("MarkdownBuilt", Class::NotState),
    ("MarkdownBuiltFrom", Class::NotState),
    ("MarkdownHeading", Class::NotState),
    ("MarkdownOutline", Class::NotState),
    ("MarkdownPicture", Class::NotState),
    ("MarkdownView", Class::NotState),
    ("MarkdownViewport", Class::NotState),
    ("MenuBar", Class::NotState),
    ("MenuItem", Class::NotState),
    ("MenuMarked", Class::NotState),
    ("MenuNothing", Class::NotState),
    ("MenuOpen", Class::Owned),
    ("MenuPanel", Class::NotState),
    ("MenuTitle", Class::NotState),
    ("Meter", Class::NotState),
    ("MeterMotion", Class::NotState),
    ("MeterSegments", Class::NotState),
    ("MeterTone", Class::NotState),
    ("MixedValue", Class::NotState),
    ("MoreFor", Class::NotState),
    ("MotionSettings", Class::Outlives),
    ("MotionTarget", Class::NotState),
    ("MotionTrack", Class::NotState),
    ("MovesSmoothly", Class::NotState),
    ("NotificationActionButton", Class::NotState),
    ("NotificationCenter", Class::NotState),
    ("NotificationRow", Class::NotState),
    ("NotificationRowDrawn", Class::NotState),
    ("NumberGrab", Class::Owned),
    ("NumberInput", Class::NotState),
    ("NumberRange", Class::NotState),
    ("NumberStep", Class::NotState),
    ("NumberValue", Class::Carried),
    ("Opacity", Class::NotState),
    ("OptionRow", Class::NotState),
    ("Overflowed", Class::NotState),
    ("OverlayPart", Class::NotState),
    ("OverlayStacked", Class::NotState),
    ("PaletteCount", Class::NotState),
    ("PaletteHistory", Class::Outlives),
    ("PaletteInput", Class::NotState),
    ("PaletteNote", Class::NotState),
    ("PaletteRow", Class::NotState),
    ("PanelRegistry", Class::Outlives),
    ("PlacedAt", Class::NotState),
    ("PointerSettings", Class::Outlives),
    ("Pop", Class::NotState),
    ("PopoverPanel", Class::NotState),
    ("PopoverPoint", Class::NotState),
    ("PopoverSlide", Class::NotState),
    ("Popped", Class::NotState),
    ("PresenceAlpha", Class::NotState),
    ("PressScale", Class::NotState),
    ("PressScaleRestore", Class::Outlives),
    ("PressScaled", Class::NotState),
    ("Presses", Class::Outlives),
    ("PrimaryButton", Class::NotState),
    ("ProblemRoom", Class::NotState),
    ("Progress", Class::NotState),
    ("ProgressClamped", Class::NotState),
    ("ProgressText", Class::NotState),
    ("Prompt", Class::NotState),
    ("PromptsAnchor", Class::NotState),
    ("RadialCount", Class::NotState),
    ("RadialSlot", Class::NotState),
    ("RadialValue", Class::Carried),
    ("RevealTrack", Class::NotState),
    ("Role", Class::NotState),
    ("RowLayout", Class::NotState),
    ("RowShown", Class::NotState),
    ("RowSpans", Class::NotState),
    ("ScrollEdgeFade", Class::NotState),
    ("ScrollFade", Class::NotState),
    ("ScrollFadeParts", Class::NotState),
    ("ScrollGlide", Class::NotState),
    ("ScrollGutter", Class::NotState),
    ("ScrollRail", Class::NotState),
    ("ScrollRailOf", Class::NotState),
    ("ScrollRailParts", Class::NotState),
    ("SectionGlide", Class::NotState),
    ("SectionHeader", Class::NotState),
    ("SectionId", Class::NotState),
    ("SectionOpen", Class::Carried),
    ("SectionStates", Class::Outlives),
    ("Select", Class::NotState),
    ("SelectMode", Class::NotState),
    ("SelectionIndicator", Class::NotState),
    ("Shape", Class::NotState),
    ("Shortcut", Class::NotState),
    ("ShortcutBadge", Class::NotState),
    ("ShortcutBadges", Class::Outlives),
    ("ShortcutLegend", Class::Outlives),
    ("ShortcutLegendCard", Class::NotState),
    ("Shown", Class::NotState),
    ("ShownFollow", Class::NotState),
    ("ShownMemory", Class::NotState),
    ("Sizing", Class::NotState),
    ("SkinScope", Class::NotState),
    ("SlotCursor", Class::NotState),
    ("SlotGrid", Class::NotState),
    ("SlotItems", Class::NotState),
    ("SlotRef", Class::NotState),
    ("SlotRules", Class::NotState),
    ("Spacing", Class::NotState),
    ("Spinner", Class::NotState),
    ("Split", Class::NotState),
    ("SplitDivider", Class::NotState),
    ("SplitFraction", Class::Carried),
    ("SplitGlide", Class::NotState),
    ("SplitGrab", Class::Owned),
    ("SplitMin", Class::NotState),
    ("SplitPeek", Class::NotState),
    ("SplitPeekSettings", Class::Outlives),
    ("SplitSaved", Class::Owned),
    ("SplitThickness", Class::NotState),
    ("StartsClosed", Class::NotState),
    ("StartsOn", Class::NotState),
    ("StatusBar", Class::NotState),
    ("StatusGroup", Class::NotState),
    ("StatusItem", Class::NotState),
    ("StatusKind", Class::NotState),
    ("StatusPriority", Class::NotState),
    ("Stay", Class::NotState),
    ("StepBy", Class::NotState),
    ("StripColumns", Class::NotState),
    ("StyleClass", Class::NotState),
    ("StyleSheet", Class::Outlives),
    ("StyleSheetProblems", Class::Outlives),
    ("SwatchHalf", Class::NotState),
    ("TabPageOf", Class::NotState),
    ("TabScroll", Class::NotState),
    ("Table", Class::NotState),
    ("TableCache", Class::NotState),
    ("TableCursor", Class::Carried),
    ("TableEdge", Class::NotState),
    ("TableHeaderCell", Class::NotState),
    ("TableParts", Class::NotState),
    ("TableRow", Class::NotState),
    ("TableRows", Class::NotState),
    ("TableSelection", Class::Carried),
    ("TableSort", Class::Carried),
    ("TableWidths", Class::Carried),
    ("TabsCount", Class::NotState),
    ("TabsValue", Class::Carried),
    ("Tag", Class::NotState),
    ("TagTone", Class::NotState),
    ("TextAreaFill", Class::NotState),
    ("TextEdited", Class::NotState),
    ("TextEditing", Class::Owned),
    ("TextFace", Class::NotState),
    ("TextFlow", Class::NotState),
    ("TextHint", Class::NotState),
    ("TextInputOf", Class::NotState),
    ("TextInputValue", Class::Carried),
    ("TextLimit", Class::NotState),
    ("Toast", Class::NotState),
    ("ToastButton", Class::NotState),
    ("ToastLog", Class::Outlives),
    ("ToastSettings", Class::Outlives),
    ("ToastStack", Class::NotState),
    ("ToggleChip", Class::NotState),
    ("ToggleGroupCount", Class::NotState),
    ("ToggleGroupValue", Class::Carried),
    ("Toolbar", Class::NotState),
    ("ToolbarMore", Class::NotState),
    ("Tooltip", Class::NotState),
    ("TooltipBox", Class::NotState),
    ("TooltipDwell", Class::NotState),
    ("TooltipSettings", Class::Outlives),
    ("TravelFrom", Class::NotState),
    ("TravelSpring", Class::NotState),
    ("TreeView", Class::NotState),
    ("TreeWrap", Class::NotState),
    ("TypeSelectGroup", Class::NotState),
    ("TypedPrefix", Class::Outlives),
    ("UiScaleSettings", Class::Outlives),
    ("VecMixed", Class::NotState),
    ("VecPart", Class::NotState),
    ("VecValue", Class::NotState),
    ("VerticalTab", Class::NotState),
    ("ViewCalls", Class::NotState),
    ("ViewDefs", Class::Outlives),
    ("ViewInstance", Class::NotState),
    ("ViewNodeOrigin", Class::NotState),
    ("ViewRegistry", Class::Outlives),
    ("ViewRoot", Class::NotState),
    ("ViewSources", Class::Outlives),
    ("ViewVerbs", Class::Outlives),
    ("ViewWords", Class::Outlives),
    ("WarnedDialogs", Class::Outlives),
    ("WindowlessFocus", Class::Outlives),
    ("WorldAnchor", Class::NotState),
    ("WorldAnchors", Class::NotState),
];

/// The names of the types this crate derives `Component` or `Resource` for, as the sources say.
fn derived(dir: &Path, found: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            derived(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let lines: Vec<&str> = text.lines().collect();
            for (at, line) in lines.iter().enumerate() {
                let line = line.trim_start();
                let derives = line.starts_with("#[derive(")
                    && line
                        .split(|c: char| !c.is_alphanumeric())
                        .any(|word| word == "Component" || word == "Resource");
                if !derives {
                    continue;
                }
                let name = lines.iter().skip(at).take(12).find_map(|next| {
                    let next = next.trim_start().trim_start_matches("pub(crate) ");
                    let next = next.trim_start_matches("pub ");
                    let rest = next
                        .strip_prefix("struct ")
                        .or_else(|| next.strip_prefix("enum "))?;
                    let end = rest
                        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .unwrap_or(rest.len());
                    Some(rest[..end].to_owned())
                });
                found.extend(name);
            }
        }
    }
}

fn sources() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    derived(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    found
}

#[test]
fn every_gooey_state_is_classified() {
    let found = sources();
    let listed: BTreeSet<String> = CLASSES.iter().map(|(name, _)| (*name).to_owned()).collect();
    let unclassified: Vec<_> = found.difference(&listed).collect();
    assert!(
        unclassified.is_empty(),
        "classify these in CLASSES and, if person-entered, in the guide: {unclassified:?}"
    );
    let stale: Vec<_> = listed.difference(&found).collect();
    assert!(stale.is_empty(), "no such type any more: {stale:?}");
    assert_eq!(found.len(), listed.len(), "a type is classified twice");
}

#[test]
fn the_carried_class_is_what_a_respawn_carries() {
    let mut carried: BTreeSet<&str> = CLASSES
        .iter()
        .filter(|(_, class)| *class == Class::Carried)
        .map(|(name, _)| *name)
        .collect();
    carried.extend(BEVY_CARRIED);
    let code: BTreeSet<&str> = CARRIED_STATE.iter().copied().collect();
    assert_eq!(
        carried, code,
        "the table and bevy_gooey::CARRIED_STATE differ"
    );
}

#[test]
fn the_guide_holds_the_table_of_state_a_respawn_touches() {
    let guide =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/guide/views.md"))
            .unwrap_or_default();
    let mut missing: Vec<&str> = CLASSES
        .iter()
        .filter(|(_, class)| matches!(class, Class::Carried | Class::Owned | Class::Waits))
        .map(|(name, _)| *name)
        .chain(BEVY_CARRIED.iter().copied())
        .filter(|name| !guide.contains(&format!("`{name}`")))
        .collect();
    missing.sort_unstable();
    assert!(
        missing.is_empty(),
        "docs/guide/views.md does not list {missing:?}"
    );
}
