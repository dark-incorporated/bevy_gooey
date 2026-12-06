//! Every integration test in one binary.
//!
//! Each file in `tests/` used to be its own test executable, and each linked its own copy of Bevy: 650
//! to 790 MB apiece, 24 GB for one relink. They are modules of this one now (`autotests = false` in
//! `Cargo.toml`), so a test is `all::<file>::<name>`. A new file in `tests/` is declared here, or
//! `every_test_file_is_a_module` fails: an undeclared file is never compiled and its tests never run.

mod a_bound_list_follows_its_source;
mod a_button_box_with_takes_a_layout_in_a_view;
mod a_choice_takes_its_options_from_a_source;
mod a_label_takes_a_text_role;
mod a_pressed_row_calls_its_verb_with_the_items_args;
mod a_respawned_list_keeps_its_inner_scroll;
mod a_respawned_view_keeps_its_scroll_and_typed_text;
mod a_table_fills_the_height_it_is_given;
mod a_text_input_hint_is_a_word;
mod a_view_binding_reads_the_state_it_names;
mod a_view_builds_a_context_menu;
mod a_view_naming_an_unknown_widget_is_refused;
mod a_view_naming_is_final_as_its_own_argument_is_refused;
mod a_view_spawns_the_tree_it_names;
mod access;
mod an_on_change_verb_is_told_whether_the_change_is_final;
mod anchor;
mod badges;
mod band_scroll;
mod binding;
mod button_variant;
mod cancel;
mod card;
mod chip;
mod choice;
mod clamp_total;
mod code_decor;
mod code_editor;
mod code_navigation;
mod color;
mod color_motion;
mod combobox;
mod confirm;
mod context_menu;
mod control_size;
mod controls;
mod cooldown;
mod default_button;
mod density;
mod desk;
mod dialog;
mod dialog_look;
mod dock;
mod dock_body;
mod dock_reorder;
mod double_press;
mod drag;
mod elevation;
mod every_gooey_state_is_classified;
mod field_problem;
mod frames;
mod hold;
mod hover_group;
mod icon;
mod inspect_mixed;
mod inspector;
mod kit_parts;
mod large_text;
mod layout;
mod layout_end;
mod layout_final;
mod layout_gaps;
mod layout_last;
mod layout_more;
mod layout_motion;
mod layout_tail;
mod layout_view;
mod leaf;
mod led;
mod lines;
mod list;
mod markdown;
mod menu;
mod menu_exit;
mod meter;
mod meter_motion;
mod meter_style;
mod motion;
mod motion_trace;
mod nav;
mod notification_actions;
mod number;
mod options;
mod palette;
mod pointer;
mod pop;
mod popover;
mod popover_entrance;
mod presence;
mod press_scale;
mod primary_button;
mod progress;
mod prompts;
mod radial;
mod radial_states;
mod readme;
mod reduced_motion;
mod region;
mod scale;
mod scope;
mod scroll_glide;
mod section;
mod seed;
mod select;
mod selection_indicator;
mod serde;
mod shortcut;
mod side_tab_icons;
mod side_tabs;
mod side_tabs_scroll;
mod size_motion;
mod skin;
mod slots;
mod split;
mod split_pane_hover;
mod split_peek;
mod state_roles;
mod status_bar;
mod strip_glide;
mod style_sheet;
mod switch_motion;
mod table;
mod tabs;
mod tag;
mod testing;
mod text;
mod text_area;
mod text_area_fill;
mod text_face;
mod text_grid;
mod toast;
mod toast_actions;
mod toast_enter;
mod tokens;
mod tones;
mod toolbar;
mod tooltip;
mod tooltip_cap;
mod tooltip_delay;
mod tree;
mod type_select;
mod type_select_group;
mod view_support;

/// The files in `tests/` and the `mod` lines above are the same set.
#[test]
fn every_test_file_is_a_module() {
    const THIS_FILE: &str = include_str!("all.rs");
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let entries = std::fs::read_dir(dir).expect("tests/ is readable");
    let mut missing = Vec::new();
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("a UTF-8 file name");
        if stem != "all" && !THIS_FILE.lines().any(|l| l == format!("mod {stem};")) {
            missing.push(stem.to_owned());
        }
    }
    assert!(
        missing.is_empty(),
        "tests/{{{}}}.rs is not declared as a `mod` in tests/all.rs, so it never compiles or runs",
        missing.join(",")
    );
}
