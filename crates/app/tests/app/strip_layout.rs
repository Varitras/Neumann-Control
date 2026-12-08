//! A model's strip shows what its stored layout lists; the layout is changed from the strip's and
//! the panel's context menu and in the desk's edit mode.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::support::*;
use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::display::shown_value;
use neumann_control_app::panel_tabs::PanelTab;
use neumann_control_app::paths;
use neumann_control_app::strip_layout;
use neumann_control_app::texts;
use neumann_control_core::catalog::{Catalog, Entry};
use neumann_control_core::settings::{self, StoredStripLayout, StripElement};
use neumann_control_core::simulator::{SimulatedModel, Simulator};
use neumann_control_core::ssc::wire::SscPath;
use serde_json::{json, Value};

const MONITOR: &str = KH120_PRODUCT;
const SUBWOOFER: &str = KH750_PRODUCT;

fn element(text: &str) -> StripElement {
    StripElement::Path(SscPath::parse(text).unwrap())
}

fn layouts(model: &str, above: &[&str], below: &[&str]) -> BTreeMap<String, StoredStripLayout> {
    let layout = StoredStripLayout {
        above: above.iter().map(|text| element(text)).collect(),
        below: below.iter().map(|text| element(text)).collect(),
    };
    BTreeMap::from([(model.to_owned(), layout)])
}

fn entry(text: &str) -> &'static Entry {
    let path = SscPath::parse(text).unwrap();
    Catalog::embedded()
        .entries
        .iter()
        .find(|entry| entry.path == path)
        .expect("a catalog path")
}

fn label(text: &str) -> &'static str {
    entry(text).label(texts::language())
}

#[test]
fn without_a_layout_the_strip_shows_the_working_values() {
    let (_simulators, _directory, harness) = desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    let shown = [
        paths::INPUT_INTERFACE,
        paths::CURRENT_INPUT,
        paths::STANDBY_COUNTDOWN,
        paths::STANDBY_ENABLED,
    ];
    for path in shown {
        assert!(
            harness.query_all_by_label(label(path)).next().is_some(),
            "{path}"
        );
    }
    for set_once in [paths::DELAY, paths::STANDBY_TIME, paths::LOGO_BRIGHTNESS] {
        assert!(
            harness.query_all_by_label(label(set_once)).next().is_none(),
            "{set_once}"
        );
    }
    for button in [texts::MUTE.get(), texts::IDENTIFY.get(), texts::EQ.get()] {
        harness.get_by_role_and_label(Role::Button, button);
    }
}

#[test]
fn a_stored_layout_shows_on_every_strip_of_its_model() {
    let models = [
        SimulatedModel::Kh120Ii,
        SimulatedModel::Kh120Ii,
        SimulatedModel::Kh750,
    ];
    let stored = layouts(MONITOR, &[], &[paths::PHASE_INVERSION]);
    let (_simulators, _directory, harness) = desk_of(&models, stored);
    let phase = label(paths::PHASE_INVERSION);
    assert_eq!(harness.query_all_by_label(phase).count(), 2);
    let mutes = harness.query_all_by_role_and_label(Role::Button, texts::MUTE.get());
    assert_eq!(mutes.count(), 1, "only the KH 750 keeps its mute button");
}

#[test]
fn an_added_select_writes_through_the_policy() {
    let stored = layouts(MONITOR, &[], &[paths::INPUT_INTERFACE]);
    let (simulators, _directory, mut harness) = desk_of(&[SimulatedModel::Kh120Ii], stored);
    harness.get_by_role(Role::ComboBox).click();
    harness.run_steps(2);
    harness.get_by_label("Nur digital").click();
    wait_until(&mut harness, "the interface write", |_| {
        sets(&simulators[0], &pointer(paths::INPUT_INTERFACE)) == [json!("DIGITAL ONLY")]
    });
}

#[test]
fn a_switch_the_model_may_not_write_is_shown_disabled() {
    let stored = layouts(SUBWOOFER, &[], &[paths::STANDBY_ENABLED]);
    let (simulators, _directory, mut harness) = desk_of(&[SimulatedModel::Kh750], stored);
    let button = harness.get_by_role_and_label(Role::Button, label(paths::STANDBY_ENABLED));
    assert!(button.accesskit_node().is_disabled());
    button.click();
    harness.run_steps(3);
    barrier(&simulators[0]);
    assert!(sets(&simulators[0], &pointer(paths::STANDBY_ENABLED)).is_empty());
}

#[test]
fn a_display_shows_its_value() {
    let stored = layouts(SUBWOOFER, &[paths::TEMPERATURE], &[]);
    let (simulators, _directory, harness) = desk_of(&[SimulatedModel::Kh750], stored);
    let reported = simulators[0]
        .value(paths::TEMPERATURE)
        .expect("a temperature");
    let shown = shown_value(entry(paths::TEMPERATURE), &reported);
    assert!(harness.query_by_label_contains(&shown).is_some(), "{shown}");
}

fn right_click_button(harness: &mut Harness<'static, NeumannApp>, label: &str) {
    harness
        .get_by_role_and_label(Role::Button, label)
        .click_secondary();
    harness.run_steps(2);
}

fn choose(harness: &mut Harness<'static, NeumannApp>, item: &str) {
    harness.get_by_label(item).click();
    harness.run_steps(3);
}

fn stored_layout(directory: &tempfile::TempDir, model: &str) -> Option<StoredStripLayout> {
    let settings = settings::load(&directory.path().join(settings::SETTINGS_FILE));
    settings.desk.strip_layouts.get(model).cloned()
}

#[test]
fn add_to_strip_from_the_panel_reaches_both_monitors() {
    let models = [
        SimulatedModel::Kh120Ii,
        SimulatedModel::Kh120Ii,
        SimulatedModel::Kh750,
    ];
    let (_simulators, directory, mut harness) = desk_of(&models, BTreeMap::new());
    open_panel(&mut harness, KH120_DEVICE_NAME);
    show_tab(&mut harness, PanelTab::Outputs);
    let phase = label(paths::PHASE_INVERSION);
    harness
        .get_by_role_and_label(Role::CheckBox, phase)
        .click_secondary();
    harness.run_steps(2);
    choose(&mut harness, texts::ADD_TO_STRIP.get());
    let buttons = harness.query_all_by_role_and_label(Role::Button, phase);
    assert_eq!(buttons.count(), 2);
    let stored = stored_layout(&directory, MONITOR).expect("a stored layout");
    assert!(stored.below.contains(&element(paths::PHASE_INVERSION)));
    assert_eq!(stored_layout(&directory, SUBWOOFER), None);
}

#[test]
fn hide_from_the_strip_menu() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    right_click_button(&mut harness, texts::IDENTIFY.get());
    choose(&mut harness, texts::HIDE.get());
    let identify = harness.query_by_role_and_label(Role::Button, texts::IDENTIFY.get());
    assert!(identify.is_none());
    open_panel(&mut harness, KH120_DEVICE_NAME);
    show_tab(&mut harness, PanelTab::Device);
    harness
        .get_by_role_and_label(Role::CheckBox, label(paths::IDENTIFY))
        .click_secondary();
    harness.run_steps(2);
    assert!(harness.query_by_label(texts::ADD_TO_STRIP.get()).is_some());
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    show_tab(&mut harness, PanelTab::Outputs);
    harness
        .get_by_role_and_label(Role::CheckBox, texts::MUTE.get())
        .click_secondary();
    harness.run_steps(2);
    assert!(harness
        .query_by_label(texts::REMOVE_FROM_STRIP.get())
        .is_some());
}

#[test]
fn swap_keeps_the_place() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    right_click_button(&mut harness, texts::IDENTIFY.get());
    choose(&mut harness, texts::SWAP_FOR.get());
    let phase = label(paths::PHASE_INVERSION);
    choose(&mut harness, phase);
    // In reading order: a wide button moves to the next line of the row.
    let place = |label: &str| {
        let rect = harness.get_by_role_and_label(Role::Button, label).rect();
        (rect.top() as i32, rect.left() as i32)
    };
    assert!(place(texts::MUTE.get()) < place(phase));
    assert!(place(phase) < place(texts::EQ.get()));
}

#[test]
fn swap_is_offered_only_with_something_to_add() {
    let catalog = Catalog::embedded();
    let default = strip_layout::resolve(None, SUBWOOFER, catalog);
    let mut everything: Vec<StripElement> = default.above.clone();
    everything.extend(default.below.clone());
    everything.extend(strip_layout::addable(&default, SUBWOOFER, catalog));
    let full = StoredStripLayout {
        above: Vec::new(),
        below: everything,
    };
    let stored = BTreeMap::from([(SUBWOOFER.to_owned(), full)]);
    let (_simulators, _directory, mut harness) = desk_of(&[SimulatedModel::Kh750], stored);
    right_click_button(&mut harness, texts::EQ.get());
    let swap = harness.get_by_label(texts::SWAP_FOR.get());
    assert!(swap.accesskit_node().is_disabled());
}

/// The KH 750 offers more settings to swap in than a low window shows; the list stood still
/// and the last of them could not be reached.
#[test]
fn the_swap_list_scrolls_in_a_low_window() {
    let (_simulators, _directory, mut harness) = desk_of(&[SimulatedModel::Kh750], BTreeMap::new());
    harness.set_size(LOW_WINDOW.into());
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .scroll_to_me();
    harness.run_steps(SCROLL_FRAMES);
    right_click_button(&mut harness, texts::EQ.get());
    last_menu_entry_comes_into_view(&mut harness, |harness| {
        choose(harness, texts::SWAP_FOR.get());
    });
}

/// The list behind "+ Add" in edit mode is the same long one.
#[test]
fn the_add_list_scrolls_in_a_low_window() {
    let (_simulators, _directory, mut harness) = desk_of(&[SimulatedModel::Kh750], BTreeMap::new());
    start_editing(&mut harness);
    harness.set_size(LOW_WINDOW.into());
    harness.run_steps(2);
    let add = harness.get_by_label(texts::ADD_ELEMENT.get());
    add.scroll_to_me();
    harness.run_steps(SCROLL_FRAMES);
    last_menu_entry_comes_into_view(&mut harness, |harness| {
        choose(harness, texts::ADD_ELEMENT.get());
    });
}

#[test]
fn the_fixed_part_has_no_layout_menu() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    harness.get_by_label(KH120_DEVICE_NAME).click_secondary();
    harness.run_steps(2);
    assert!(harness.query_by_label(texts::HIDE.get()).is_none());
    harness
        .get_by_role_and_label(Role::Slider, texts::LEVEL.get())
        .click_secondary();
    harness.run_steps(2);
    assert!(harness.query_by_label(texts::HIDE.get()).is_none());
}

#[test]
fn the_menu_writes_nothing() {
    let (simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    right_click_button(&mut harness, texts::IDENTIFY.get());
    choose(&mut harness, texts::MOVE_UP.get());
    right_click_button(&mut harness, texts::MUTE.get());
    choose(&mut harness, texts::HIDE.get());
    barrier(&simulators[0]);
    assert!(!any_set(&simulators[0]), "a set reached the speaker");
}

fn start_editing(harness: &mut Harness<'static, NeumannApp>) {
    harness.get_by_label(texts::CUSTOMIZE_STRIPS.get()).click();
    harness.run_steps(2);
}

/// Edit mode has no × any more: an element is hidden from its context menu. `shown` is the
/// element's text on the strip ("Ident." for identify).
fn hide_in_edit_mode(harness: &mut Harness<'static, NeumannApp>, shown: &str) {
    harness.get_by_label(shown).click_secondary();
    harness.run_steps(2);
    choose(harness, texts::HIDE.get());
}

fn add_in_edit_mode(harness: &mut Harness<'static, NeumannApp>, offer: &str) {
    harness.get_by_label(texts::ADD_ELEMENT.get()).click();
    harness.run_steps(2);
    choose(harness, offer);
}

const DRAG_FRAMES: usize = 6;

fn drag(harness: &mut Harness<'static, NeumannApp>, from: egui::Pos2, to: egui::Pos2) {
    harness.drag_at(from);
    for frame in 1..=DRAG_FRAMES {
        let progress = frame as f32 / DRAG_FRAMES as f32;
        harness.hover_at(from + (to - from) * progress);
        harness.step();
    }
    harness.drop_at(to);
    harness.run_steps(3);
}

fn center(harness: &Harness<'static, NeumannApp>, role: Role, label: &str) -> egui::Pos2 {
    harness.get_by_role_and_label(role, label).rect().center()
}

/// Whether any request carried a value: reads ask with `null` only, `osc` holds the id.
fn any_set(simulator: &neumann_control_core::simulator::Simulator) -> bool {
    fn carries_a_value(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::Null => false,
            serde_json::Value::Object(members) => members
                .iter()
                .any(|(key, member)| key != "osc" && carries_a_value(member)),
            _ => true,
        }
    }
    simulator.requests().iter().any(carries_a_value)
}

#[test]
fn editing_hides_and_adds() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    start_editing(&mut harness);
    hide_in_edit_mode(&mut harness, texts::IDENTIFY.get());
    add_in_edit_mode(&mut harness, label(paths::PHASE_INVERSION));
    harness.get_by_label(texts::DONE.get()).click();
    harness.run_steps(2);
    let phase = label(paths::PHASE_INVERSION);
    assert!(harness
        .query_by_role_and_label(Role::Button, phase)
        .is_some());
    let identify = harness.query_by_role_and_label(Role::Button, texts::IDENTIFY.get());
    assert!(identify.is_none());
    assert!(harness.query_by_label(texts::ADD_ELEMENT.get()).is_none());
    let stored = stored_layout(&directory, MONITOR).expect("a stored layout");
    assert!(stored.below.contains(&element(paths::PHASE_INVERSION)));
    assert!(!stored.below.contains(&element(paths::IDENTIFY)));
}

#[test]
fn editing_sends_nothing() {
    let (simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], knob_strip_layouts());
    start_editing(&mut harness);
    harness
        .get_by_role_and_label(Role::Button, texts::MUTE.get())
        .click();
    harness.hover_at(center(&harness, Role::Slider, label(paths::DELAY)));
    for _ in 0..4 {
        wheel(&mut harness, 1.0);
        harness.step();
    }
    let fader = center(&harness, Role::Slider, texts::LEVEL.get());
    drag(&mut harness, fader, fader + egui::vec2(0.0, 40.0));
    barrier(&simulators[0]);
    assert!(
        !any_set(&simulators[0]),
        "a set reached the speaker in edit mode"
    );
    harness.get_by_label(texts::DONE.get()).click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::MUTE.get())
        .click();
    wait_until(&mut harness, "the mute after editing", |_| {
        !sets(&simulators[0], &pointer(paths::MUTE)).is_empty()
    });
    assert!(any_set(&simulators[0]), "the check itself sees a set");
}

/// While a knob is dragged over the buttons, the strip already shows it there: the knob row
/// above the fader closes and the buttons below make room. Nothing is stored before letting go.
#[test]
fn a_drag_shows_where_the_element_lands_before_letting_go() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], knob_strip_layouts());
    start_editing(&mut harness);
    let mute_before = center(&harness, Role::Button, texts::MUTE.get());
    let from = center(&harness, Role::Slider, label(paths::DELAY));
    harness.drag_at(from);
    for frame in 1..=DRAG_FRAMES {
        let progress = frame as f32 / DRAG_FRAMES as f32;
        harness.hover_at(from + (mute_before - from) * progress);
        harness.step();
    }
    harness.run_steps(2);
    let delay = center(&harness, Role::Slider, label(paths::DELAY));
    // The landing is drawn from where the strip drew its elements the frame before; it must
    // settle, not flicker between two places.
    for _ in 0..4 {
        harness.step();
        assert_eq!(center(&harness, Role::Slider, label(paths::DELAY)), delay);
    }
    let fader = harness
        .get_by_role_and_label(Role::Slider, texts::LEVEL.get())
        .rect();
    assert!(
        delay.y > fader.bottom(),
        "the delay knob is shown below the fader"
    );
    let mute_now = center(&harness, Role::Button, texts::MUTE.get());
    assert_ne!(mute_now, mute_before, "mute made room");
    assert_eq!(
        stored_layout(&directory, MONITOR),
        knob_strip_layouts().remove(MONITOR),
        "nothing stored while dragging"
    );
    harness.drop_at(mute_before);
    harness.run_steps(3);
    let stored = stored_layout(&directory, MONITOR).expect("a stored layout");
    assert_eq!(stored.below.first(), Some(&element(paths::DELAY)));
}

/// Layouts are per model: a knob of a KH 120 II let go on a KH 750 strip lands nowhere.
/// While a strip is dragged a little, the preview keeps it among the others where the pointer
/// is: counting the dragged strip as one of the others sent the middle of three to the end.
#[test]
fn a_strip_dragged_a_little_stays_in_the_middle_of_three() {
    let models = [
        SimulatedModel::Kh120Ii,
        SimulatedModel::Kh750,
        SimulatedModel::Kh120Ii,
    ];
    let (_simulators, _directory, mut harness) = desk_of(&models, BTreeMap::new());
    let handles: Vec<egui::Rect> = harness
        .query_all_by_label(texts::MOVE_STRIP.get())
        .map(|node| node.rect())
        .collect();
    assert_eq!(handles.len(), 3);
    let middle = handles[1].center();
    let target = middle - egui::vec2(20.0, 0.0);
    harness.drag_at(middle);
    for frame in 1..=6 {
        let progress = frame as f32 / 6.0;
        harness.hover_at(middle + (target - middle) * progress);
        harness.step();
    }
    let kh750 = harness.get_by_label(KH750_DEVICE_NAME).rect().center().x;
    let kh120: Vec<f32> = harness
        .query_all_by_label(KH120_DEVICE_NAME)
        .map(|node| node.rect().center().x)
        .collect();
    assert_eq!(kh120.len(), 2);
    assert!(
        kh120.iter().any(|x| *x < kh750) && kh120.iter().any(|x| *x > kh750),
        "the dragged strip left the middle: {kh120:?} around {kh750}"
    );
    harness.key_press(egui::Key::Escape);
    harness.drop_at(target);
}

#[test]
fn a_drag_onto_another_models_strip_changes_nothing() {
    let (_simulators, directory, mut harness) = desk_of(
        &[SimulatedModel::Kh120Ii, SimulatedModel::Kh750],
        knob_strip_layouts(),
    );
    start_editing(&mut harness);
    let delays: Vec<egui::Pos2> = harness
        .query_all_by_role_and_label(Role::Slider, label(paths::DELAY))
        .map(|node| node.rect().center())
        .collect();
    let (from, other_strip) = (delays[0], delays[1]);
    let other_mutes: Vec<egui::Pos2> = harness
        .query_all_by_role_and_label(Role::Button, texts::MUTE.get())
        .map(|node| node.rect().center())
        .collect();
    drag(&mut harness, from, other_mutes[1]);
    assert!(other_strip.x > from.x, "the KH 750 strip is the second one");
    let layouts = knob_strip_layouts();
    for model in [MONITOR, SUBWOOFER] {
        assert_eq!(
            stored_layout(&directory, model),
            layouts.get(model).cloned(),
            "{model}"
        );
    }
}

#[test]
fn dragging_moves_across_the_fader() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], knob_strip_layouts());
    start_editing(&mut harness);
    let from = center(&harness, Role::Slider, label(paths::DELAY));
    let to = center(&harness, Role::Button, texts::MUTE.get());
    drag(&mut harness, from, to);
    let stored = stored_layout(&directory, MONITOR).expect("a stored layout");
    assert_eq!(stored.below.first(), Some(&element(paths::DELAY)));
    let knob = harness
        .get_by_role_and_label(Role::Slider, label(paths::DELAY))
        .rect();
    let fader = harness
        .get_by_role_and_label(Role::Slider, texts::LEVEL.get())
        .rect();
    assert!(knob.top() > fader.bottom());
}

fn fader_rect(harness: &Harness<'static, NeumannApp>) -> egui::Rect {
    harness
        .get_by_role_and_label(Role::Slider, texts::LEVEL.get())
        .rect()
}

/// The input meter of channel A, beside the fader: a place to grab the unit by.
fn meter_label() -> String {
    texts::meter_label(texts::INPUT_METERS.get(), texts::INPUT_CHANNELS[0])
}

/// The fader and its meters move as one unit past the elements: one up from its menu, the
/// standby countdown, last above the fader, goes below it, and the meters stay beside the fader.
#[test]
fn the_fader_with_its_meters_moves_up_past_an_element() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    harness
        .get_by_role_and_label(Role::ProgressIndicator, &meter_label())
        .click_secondary();
    harness.run_steps(2);
    choose(&mut harness, texts::MOVE_UP.get());
    harness.run_steps(2);
    let stored = stored_layout(&directory, MONITOR).expect("a stored layout");
    assert_eq!(
        stored.below.first(),
        Some(&element(paths::STANDBY_COUNTDOWN))
    );
    let fader = fader_rect(&harness);
    let meter = harness
        .get_by_role_and_label(Role::ProgressIndicator, &meter_label())
        .rect();
    assert!(meter.left() > fader.right() && meter.top() < fader.bottom());
}

/// A fader moved up leaves the desk's common line and stands where it was moved: kept on the
/// line it stayed as low as the others, with an empty space above it.
#[test]
fn a_fader_moved_up_leaves_the_common_line() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh750];
    let (_simulators, _directory, mut harness) = desk_of(&models, BTreeMap::new());
    let unmoved = |harness: &Harness<'static, NeumannApp>| {
        harness
            .query_all_by_role_and_label(Role::Slider, texts::LEVEL.get())
            .map(|node| node.rect().top())
            .collect::<Vec<f32>>()
    };
    let before = unmoved(&harness);
    for _ in 0..3 {
        harness
            .get_all_by_role_and_label(Role::ProgressIndicator, &meter_label())
            .last()
            .unwrap()
            .click_secondary();
        harness.run_steps(2);
        choose(&mut harness, texts::MOVE_UP.get());
    }
    harness.run_steps(4);
    let after = unmoved(&harness);
    assert_eq!(after[0], before[0], "the other strip keeps its fader");
    assert!(after[1] < before[1] - 40.0, "{before:?} -> {after:?}");
}

/// While customising, the unit is dragged as a whole: let go on the first element above it, the
/// fader and its meters stand at the top of the strip.
#[test]
fn the_fader_with_its_meters_is_dragged_to_the_top() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    start_editing(&mut harness);
    let from = harness
        .get_by_role_and_label(Role::ProgressIndicator, &meter_label())
        .rect()
        .center();
    let to = harness.get_by_role(Role::ComboBox).rect().center();
    drag(&mut harness, from, to);
    let stored = stored_layout(&directory, MONITOR).expect("a stored layout");
    assert!(stored.above.is_empty(), "{stored:?}");
    let fader = fader_rect(&harness);
    assert!(fader.bottom() < harness.get_by_role(Role::ComboBox).rect().top());
}

#[test]
fn a_drag_next_to_an_absent_element_keeps_the_stored_order() {
    let above = [paths::DELAY, paths::PHASE_INVERSION, paths::STANDBY_TIME];
    let stored = layouts(MONITOR, &above, &[]);
    let (_simulators, directory, mut harness) =
        desk_prepared(&[SimulatedModel::Kh120Ii], stored, |simulators| {
            simulators[0].remove_value(paths::PHASE_INVERSION);
        });
    start_editing(&mut harness);
    let from = center(&harness, Role::Slider, label(paths::STANDBY_TIME));
    let to = center(&harness, Role::Slider, label(paths::DELAY));
    drag(&mut harness, from, to);
    let stored = stored_layout(&directory, MONITOR).expect("a stored layout");
    let expected = [paths::STANDBY_TIME, paths::DELAY, paths::PHASE_INVERSION];
    assert_eq!(stored.above, expected.map(element).to_vec());
}

#[test]
fn an_unreachable_strip_can_still_be_edited() {
    let (mut simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    simulators.remove(0).stop();
    wait_for_label(&mut harness, texts::UNREACHABLE.get());
    start_editing(&mut harness);
    hide_in_edit_mode(&mut harness, texts::IDENTIFY.get());
    let stored = stored_layout(&directory, MONITOR).expect("a stored layout");
    assert!(!stored.below.contains(&element(paths::IDENTIFY)));
}

#[test]
fn default_restores_todays_strip() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    start_editing(&mut harness);
    hide_in_edit_mode(&mut harness, texts::IDENTIFY.get());
    harness.get_by_label(texts::DEFAULT_LAYOUT.get()).click();
    harness.run_steps(2);
    let identify = harness.query_by_role_and_label(Role::Button, texts::IDENTIFY.get());
    assert!(identify.is_some());
    assert_eq!(stored_layout(&directory, MONITOR), None);
}

#[test]
fn compact_mode_ends_editing() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    start_editing(&mut harness);
    for _ in 0..2 {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
        harness.run_steps(3);
    }
    assert!(harness.query_by_label(texts::ADD_ELEMENT.get()).is_none());
}

#[test]
fn everything_hidden_keeps_the_way_back() {
    let stored = layouts(MONITOR, &[], &[]);
    let (_simulators, _directory, mut harness) = desk_of(&[SimulatedModel::Kh120Ii], stored);
    let mute = texts::MUTE.get();
    assert!(harness
        .query_by_role_and_label(Role::Button, mute)
        .is_none());
    start_editing(&mut harness);
    add_in_edit_mode(&mut harness, label(paths::MUTE));
    assert!(harness
        .query_by_role_and_label(Role::Button, mute)
        .is_some());
}

/// While customising, the grips of the elements stand in a margin of their own: the strip's
/// content keeps its width (a list box squeezed by them wrapped its text).
#[test]
fn customising_keeps_the_width_of_the_strips_content() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    let width =
        |harness: &Harness<'static, NeumannApp>| harness.get_by_role(Role::ComboBox).rect().width();
    let before = width(&harness);
    start_editing(&mut harness);
    harness.run_steps(2);
    assert_eq!(width(&harness), before);
}

#[test]
fn the_hint_names_the_model() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    start_editing(&mut harness);
    harness.get_by_label(&texts::applies_to_every(MONITOR));
}

/// Mute is the switch to hit blind: a strip's mutes stand together in one bar, above its other
/// switches, wherever the layout puts them among the buttons.
#[test]
fn a_strips_mutes_stand_in_one_bar_above_the_other_switches() {
    let (_simulators, _directory, harness) = desk_of(&[SimulatedModel::Kh750], BTreeMap::new());
    let rect = |label: &str| harness.get_by_role_and_label(Role::Button, label).rect();
    let mutes = [
        texts::MUTE.get(),
        texts::MUTE_OUTPUT_A.get(),
        texts::MUTE_OUTPUT_B.get(),
    ];
    let bar_top = rect(mutes[0]).top();
    for mute in mutes {
        assert_eq!(rect(mute).top(), bar_top, "{mute}");
    }
    assert!(rect(texts::IDENTIFY.get()).top() > rect(mutes[0]).bottom());
}

/// The wide segment of the mute bar is the mute of all outputs, wherever the layout puts it: the
/// segments after the first showed "A" for any mute but B, the mute of all outputs too.
#[test]
fn the_mute_of_all_outputs_leads_the_bar_in_any_order() {
    let stored = layouts(
        SUBWOOFER,
        &[],
        &[paths::MUTE_OUTPUT_B, paths::MUTE, paths::MUTE_OUTPUT_A],
    );
    let (_simulators, _directory, harness) = desk_of(&[SimulatedModel::Kh750], stored);
    let rect = |label: &str| harness.get_by_role_and_label(Role::Button, label).rect();
    let all = rect(texts::MUTE.get());
    let output_a = rect(texts::MUTE_OUTPUT_A.get());
    let output_b = rect(texts::MUTE_OUTPUT_B.get());
    assert!(all.right() < output_a.left(), "{all:?} {output_a:?}");
    assert!(
        output_a.right() < output_b.left(),
        "{output_a:?} {output_b:?}"
    );
    assert!(all.width() > output_a.width());
}

#[test]
fn the_button_row_keeps_its_size_and_its_words() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    let buttons = [texts::MUTE.get(), texts::IDENTIFY.get(), texts::EQ.get()];
    let rects = |harness: &Harness<'static, NeumannApp>| -> Vec<egui::Rect> {
        buttons
            .iter()
            .map(|label| harness.get_by_role_and_label(Role::Button, label).rect())
            .collect()
    };
    let first = rects(&harness);
    for _ in 0..6 {
        harness.step();
        assert_eq!(rects(&harness), first, "the buttons moved between frames");
    }
    // The mute bar is a little taller on purpose; no button is two lines high.
    let one_line = first[1].height();
    assert_eq!(first[2].height(), one_line, "EQ wraps its text");
    assert!(first[0].height() < 2.0 * one_line, "mute wraps its text");
}

/// A right click opens the element's menu; with the button held and moved it does not drag the
/// element along (it used to jump to the pointer).
#[test]
fn a_right_drag_in_edit_mode_moves_nothing() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], knob_strip_layouts());
    start_editing(&mut harness);
    let from = center(&harness, Role::Slider, label(paths::DELAY));
    let to = center(&harness, Role::Button, texts::MUTE.get());
    harness.hover_at(from);
    let press = |pressed, pos| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(press(true, from));
    harness.step();
    for frame in 1..=DRAG_FRAMES {
        let progress = frame as f32 / DRAG_FRAMES as f32;
        harness.hover_at(from + (to - from) * progress);
        harness.step();
        assert_eq!(
            center(&harness, Role::Slider, label(paths::DELAY)),
            from,
            "the knob followed the right button"
        );
    }
    harness.event(press(false, to));
    harness.run_steps(3);
    let stored = stored_layout(&directory, MONITOR).expect("the test layout");
    assert_eq!(stored.above.first(), Some(&element(paths::DELAY)));
}

/// Waits until the speaker was asked for its meters again and the answer reached the window:
/// a fixed number of frames took no time and could compare a round without a new level.
fn new_reading(harness: &mut Harness<'static, NeumannApp>, simulator: &Simulator) {
    let meter_reads = |simulator: &Simulator| {
        let meters = pointer(paths::INPUT_METER);
        simulator
            .requests()
            .iter()
            .filter(|request| request.pointer(&meters).is_some_and(Value::is_null))
            .count()
    };
    let before = meter_reads(simulator);
    wait_until(harness, "a new meter reading", |_| {
        meter_reads(simulator) > before
    });
    barrier(simulator);
    harness.run_steps(2);
}

/// The input meters' places while the levels change, in normal and in edit mode.
fn meters_while_levels_change(editing: bool) -> Vec<Vec<egui::Rect>> {
    let (simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    if editing {
        start_editing(&mut harness);
    }
    let mut places = Vec::new();
    for level in [-119.0, -60.0, -6.0, -100.0, -0.5, -45.0] {
        simulators[0].set_value(paths::INPUT_METER, json!([level, level - 3.0]));
        new_reading(&mut harness, &simulators[0]);
        let meters: Vec<egui::Rect> = harness
            .query_all_by_role(Role::ProgressIndicator)
            .map(|node| node.rect())
            .collect();
        places.push(meters);
    }
    places
}

#[test]
fn the_meters_stay_in_place_while_the_levels_change() {
    for editing in [false, true] {
        let places = meters_while_levels_change(editing);
        assert!(!places[0].is_empty());
        for later in &places[1..] {
            assert_eq!(*later, places[0], "editing {editing}");
        }
    }
}

/// Peak readouts wider than "−120" in the app's proportional font.
const WIDE_READOUTS: [i32; 6] = [-109, -108, -106, -104, -103, -100];

/// A wide peak readout must not widen its column and push the meters beside it.
#[test]
fn no_meter_moves_when_the_peak_readout_changes() {
    let (simulators, _directory, mut harness) = desk_of(&[SimulatedModel::Kh750], BTreeMap::new());
    let places = |harness: &Harness<'static, NeumannApp>| -> Vec<egui::Rect> {
        harness
            .query_all_by_role(Role::ProgressIndicator)
            .map(|node| node.rect())
            .collect()
    };
    simulators[0].set_value(paths::INPUT_METER, json!([-119.0, -119.0]));
    harness.run_steps(8);
    let first = places(&harness);
    assert!(!first.is_empty());
    // Rising, so the held peak and with it the readout takes each level at once.
    for readout in WIDE_READOUTS {
        let level = f64::from(readout);
        simulators[0].set_value(paths::INPUT_METER, json!([level, level]));
        let shown = texts::meter_readout(Some(readout));
        wait_until(&mut harness, &shown, |harness| {
            harness.query_all_by_label_contains(&shown).next().is_some()
        });
        assert_eq!(places(&harness), first, "readout {shown}");
    }
}

/// A falling meter asks for its next frame after a pause, not at once: at the monitor's own
/// rate the window kept the GPU busy all the time.
#[test]
fn a_falling_meter_does_not_repaint_at_once() {
    let (simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    simulators[0].set_value(paths::INPUT_METER, json!([-6.0, -6.0]));
    let high = texts::meter_readout(Some(-6));
    wait_until(&mut harness, &high, |harness| {
        harness.query_all_by_label_contains(&high).next().is_some()
    });
    simulators[0].set_value(paths::INPUT_METER, json!([-119.0, -119.0]));
    // The fall takes about 19 frames at a quarter second each; while it lasts, every frame asks
    // for the next one after a pause. Asked only for some frame, the test also passed once the
    // fall was over and only the readings woke the window.
    wait_until(&mut harness, "the fall begun", |harness| {
        harness.query_all_by_label_contains(&high).next().is_none()
    });
    for _ in 0..FRAMES_OF_THE_FALL {
        harness.step();
        let delay = harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!(!delay.is_zero() && delay < Duration::MAX, "{delay:?}");
    }
}

/// Frames checked while the bar falls, well within its fall of about 19.
const FRAMES_OF_THE_FALL: usize = 8;

#[test]
fn no_strip_moves_while_values_change() {
    let models = [
        SimulatedModel::Kh120Ii,
        SimulatedModel::Kh750,
        SimulatedModel::Kh750,
        SimulatedModel::Kh120Ii,
    ];
    let (simulators, _directory, mut harness) = desk_of(&models, BTreeMap::new());
    let places = |harness: &Harness<'static, NeumannApp>| -> Vec<egui::Rect> {
        let names = [KH120_DEVICE_NAME, KH750_DEVICE_NAME]
            .into_iter()
            .flat_map(|name| harness.query_all_by_label(name).map(|node| node.rect()));
        let faders = harness
            .query_all_by_role_and_label(Role::Slider, texts::LEVEL.get())
            .map(|node| node.rect());
        names.chain(faders).collect()
    };
    let first = places(&harness);
    for (round, level) in [-119.0, -6.0, -60.0, -0.5, -100.0, -20.0]
        .into_iter()
        .enumerate()
    {
        for simulator in &simulators {
            simulator.set_value(paths::INPUT_METER, json!([level, level - 1.0]));
            simulator.set_value(paths::OUTPUT_METER, json!([level, level, level]));
        }
        for simulator in &simulators {
            new_reading(&mut harness, simulator);
        }
        assert_eq!(places(&harness), first, "round {round}");
    }
}

#[test]
fn no_strip_moves_in_a_window_narrower_than_the_desk() {
    let models = [
        SimulatedModel::Kh120Ii,
        SimulatedModel::Kh750,
        SimulatedModel::Kh750,
        SimulatedModel::Kh120Ii,
    ];
    let (_simulators, _directory, mut harness) = desk_of(&models, BTreeMap::new());
    for (width, height) in [
        (700.0, 600.0),
        (900.0, 700.0),
        (1100.0, 500.0),
        (600.0, 900.0),
    ] {
        harness.set_size(egui::vec2(width, height));
        harness.run_steps(4);
        let places = |harness: &Harness<'static, NeumannApp>| -> Vec<egui::Rect> {
            harness
                .query_all_by_role_and_label(Role::Slider, texts::LEVEL.get())
                .map(|node| node.rect())
                .collect()
        };
        let first = places(&harness);
        for frame in 0..8 {
            harness.step();
            assert_eq!(places(&harness), first, "{width}x{height}, frame {frame}");
        }
    }
}

/// With "Same layout for every speaker of a model" off, hiding an element on one speaker's
/// strip leaves the other speaker of that model as it was.
#[test]
fn own_layouts_keep_the_other_speaker_of_the_model() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh120Ii];
    let (_simulators, directory, mut harness) = desk_of(&models, BTreeMap::new());
    switch_to_own_layouts(&mut harness);
    let identify = |harness: &Harness<'static, NeumannApp>| {
        harness
            .query_all_by_role_and_label(Role::Button, texts::IDENTIFY.get())
            .count()
    };
    assert_eq!(identify(&harness), 2);
    harness
        .query_all_by_role_and_label(Role::Button, texts::IDENTIFY.get())
        .next()
        .unwrap()
        .click_secondary();
    harness.run_steps(2);
    choose(&mut harness, texts::HIDE.get());
    assert_eq!(identify(&harness), 1);
    let settings = settings::load(&directory.path().join(settings::SETTINGS_FILE));
    assert!(settings.desk.strip_layouts.is_empty());
    assert_eq!(settings.desk.speaker_strip_layouts.len(), 1);
}

/// Switches "Same layout for every speaker of a model" off in the settings.
fn switch_to_own_layouts(harness: &mut Harness<'static, NeumannApp>) {
    open_settings_tab(harness, texts::SETTINGS_DESK.get());
    harness.get_by_label(texts::LAYOUTS_PER_MODEL.get()).click();
    harness.run_steps(1);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
}

/// Text under the button row wraps inside the strip: the row's no-wrap setting for its chips
/// reached the hint below, which ran past the strip's edge.
#[test]
fn the_hint_under_the_buttons_wraps_inside_the_strip() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    switch_to_own_layouts(&mut harness);
    start_editing(&mut harness);
    harness.run_steps(2);
    let content = harness.get_by_role(Role::ComboBox).rect();
    let hint = harness
        .get_by_label(texts::APPLIES_TO_THIS_SPEAKER.get())
        .rect();
    assert!(hint.right() <= content.right(), "{hint:?} past {content:?}");
}

/// With own layouts an edit is this speaker's only, and the hint says so.
#[test]
fn with_own_layouts_the_hint_names_the_speaker() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    switch_to_own_layouts(&mut harness);
    start_editing(&mut harness);
    harness.get_by_label(texts::APPLIES_TO_THIS_SPEAKER.get());
    assert!(harness
        .query_by_label(&texts::applies_to_every(MONITOR))
        .is_none());
}

/// With own layouts, a knob let go on the other speaker's strip of the same model lands nowhere:
/// it belongs to its own speaker's layout.
#[test]
fn with_own_layouts_a_drag_onto_another_speakers_strip_changes_nothing() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh120Ii];
    let (_simulators, directory, mut harness) = desk_of(&models, knob_strip_layouts());
    switch_to_own_layouts(&mut harness);
    start_editing(&mut harness);
    let delays: Vec<egui::Pos2> = harness
        .query_all_by_role_and_label(Role::Slider, label(paths::DELAY))
        .map(|node| node.rect().center())
        .collect();
    let other_mutes: Vec<egui::Pos2> = harness
        .query_all_by_role_and_label(Role::Button, texts::MUTE.get())
        .map(|node| node.rect().center())
        .collect();
    assert!(
        other_mutes[1].x > delays[0].x,
        "the second strip is to the right"
    );
    drag(&mut harness, delays[0], other_mutes[1]);
    let settings = settings::load(&directory.path().join(settings::SETTINGS_FILE));
    assert!(settings.desk.speaker_strip_layouts.is_empty());
}

/// The field a double click on a knob opens to type a value is named like the knob.
#[test]
fn a_knobs_entry_field_is_named_like_the_knob() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], knob_strip_layouts());
    let knob = label(paths::DELAY);
    let position = harness
        .get_by_role_and_label(Role::Slider, knob)
        .rect()
        .center();
    double_click_at(&mut harness, position);
    harness.get_by_role_and_label(Role::TextInput, knob);
}
