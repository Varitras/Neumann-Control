//! A write is the end of a deliberate gesture on that control and carries the value the gesture
//! chose, never a value rounded or clamped behind the user's back. These tests hold that line
//! for each kind of control: strip fader, group fader, typed entry and panel knob.

use crate::support::*;
use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::panel_tabs::PanelTab;
use neumann_control_app::paths;
use neumann_control_app::texts;
use neumann_control_app::writes::Refusal;
use neumann_control_core::simulator::SimulatedModel;
use serde_json::json;

fn click_at(harness: &mut Harness<'static, NeumannApp>, position: egui::Pos2) {
    harness.drag_at(position);
    harness.step();
    harness.drop_at(position);
    harness.run_steps(5);
}

fn shown_value(harness: &Harness<'static, NeumannApp>, label: &str) -> f64 {
    harness
        .get_by_role_and_label(Role::Slider, label)
        .accesskit_node()
        .numeric_value()
        .unwrap()
}

/// Drags the fader `label` past one of its ends and back to where it was grabbed. The way past
/// the end was forgotten, so on the way back the handle ran ahead of the pointer.
fn assert_the_handle_waits_past_the_ends(harness: &mut Harness<'static, NeumannApp>, label: &str) {
    let start = slider_center(harness, label);
    let grabbed = shown_value(harness, label);
    harness.drag_at(start);
    harness.step();
    let level_at = |harness: &mut Harness<'static, NeumannApp>, down: f32| {
        harness.hover_at(start + egui::vec2(0.0, down));
        harness.step();
        shown_value(harness, label)
    };
    for past_the_end in [-300.0, 300.0] {
        let end = level_at(harness, past_the_end);
        assert_ne!(end, grabbed);
        let on_the_way_back = level_at(harness, past_the_end * 0.9);
        assert_eq!(on_the_way_back, end, "{label}: still past the end");
        assert_eq!(
            level_at(harness, 0.0),
            grabbed,
            "{label}: back at the start"
        );
    }
    harness.drop_at(start);
    harness.run_steps(5);
}

#[test]
fn a_fader_dragged_past_its_end_waits_for_the_pointer_to_come_back() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    assert_the_handle_waits_past_the_ends(&mut harness, texts::LEVEL.get());
    barrier(&simulator);
    assert!(level_sets(&simulator).is_empty());
}

#[test]
fn a_group_fader_dragged_past_its_end_waits_for_the_pointer_to_come_back() {
    let (kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    assert_the_handle_waits_past_the_ends(&mut harness, &texts::group_level(GROUP_NAME));
    barrier(&kh120);
    assert!(level_sets(&kh120).is_empty());
}

/// With Shift the fader moves a tenth of the pointer's way: the way past the end had to be undone
/// ten times over before the handle moved.
#[test]
fn a_fader_past_its_end_moves_at_once_with_shift() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let label = texts::LEVEL.get();
    let start = slider_center(&harness, label);
    harness.drag_at(start);
    harness.step();
    harness.hover_at(start - egui::vec2(0.0, 300.0));
    harness.step();
    let end = shown_value(&harness, label);
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    harness.step();
    harness.hover_at(start - egui::vec2(0.0, 280.0));
    harness.step();
    assert!(shown_value(&harness, label) < end);
}

/// Shift and the way back can arrive in one frame: that way was taken off the way past the end
/// and lost.
#[test]
fn shift_pressed_while_moving_back_counts_that_move() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let label = texts::LEVEL.get();
    let start = slider_center(&harness, label);
    harness.drag_at(start);
    harness.step();
    harness.hover_at(start - egui::vec2(0.0, 300.0));
    harness.step();
    let end = shown_value(&harness, label);
    // Pushed at once: the harness gives each event of its own a frame.
    harness.input_mut().events.extend([
        egui::Event::ModifiersChanged(egui::Modifiers::SHIFT),
        egui::Event::PointerMoved(start - egui::vec2(0.0, 280.0)),
    ]);
    harness.step();
    assert!(shown_value(&harness, label) < end);
}

/// Past the far end the handle jumped back to the out-of-range level, and the release wrote
/// nothing.
#[test]
fn a_fader_from_outside_its_range_stays_at_the_opposite_end() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(125.0));
    wait_for_level(&mut harness, 125.0);
    let label = texts::LEVEL.get();
    let start = slider_center(&harness, label);
    harness.drag_at(start);
    harness.step();
    for down in [300.0, 400.0, 500.0] {
        harness.hover_at(start + egui::vec2(0.0, down));
        harness.step();
        assert_eq!(shown_value(&harness, label), 0.0, "{down} points down");
    }
    harness.drop_at(start + egui::vec2(0.0, 500.0));
    wait_until(&mut harness, "the write", |_| {
        level_sets(&simulator) == [0.0]
    });
}

/// A knob takes more than a turn for its range: undoing every turn past its end would feel stuck.
#[test]
fn a_knob_turned_past_its_end_turns_back_at_once() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let center = slider_center(&harness, DELAY_LABEL);
    // The delay is 0, so this turns on past the low end.
    turn_knob(&mut harness, DELAY_LABEL, 300.0, 60.0);
    assert_eq!(shown_value(&harness, DELAY_LABEL), 0.0);
    harness.hover_at(around(center, 14.0, 100.0));
    harness.step();
    assert!(shown_value(&harness, DELAY_LABEL) > 0.0);
}

#[test]
fn a_click_on_a_fader_without_moving_writes_nothing() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(90.3));
    wait_for_level(&mut harness, 90.3);
    let center = slider_center(&harness, texts::LEVEL.get());
    click_at(&mut harness, center);
    barrier(&simulator);
    assert!(
        level_sets(&simulator).is_empty(),
        "{:?}",
        level_sets(&simulator)
    );
}

#[test]
fn a_click_on_a_group_fader_without_moving_writes_nothing() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    // The KH 120 II is the loudest member, so its off-grid level is the group's reference.
    kh750.set_value(paths::OUTPUT_LEVEL, json!(80.0));
    kh120.set_value(paths::OUTPUT_LEVEL, json!(90.3));
    wait_for_level(&mut harness, 80.0);
    wait_until(&mut harness, "the off-grid level", |harness| {
        harness.query_all_by_label(&readout(90.3)).next().is_some()
    });
    let center = slider_center(&harness, &texts::group_level(GROUP_NAME));
    click_at(&mut harness, center);
    barrier(&kh120);
    barrier(&kh750);
    assert!(level_sets(&kh120).is_empty() && level_sets(&kh750).is_empty());
}

#[test]
fn a_typed_level_outside_the_range_is_refused_not_clamped() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let position = level_readout(&harness, 100.0).rect().center();
    double_click_at(&mut harness, position);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.get_by_role(Role::TextInput).type_text("1000");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(5);
    barrier(&simulator);
    assert!(
        level_sets(&simulator).is_empty(),
        "{:?}",
        level_sets(&simulator)
    );
    let range = Refusal::OutOfRange {
        min: 0.0,
        max: 120.0,
        unit: "dB SPL".to_owned(),
    };
    harness.get_by_label(&texts::describe_refusal(&range));
}

#[test]
fn the_wheel_on_a_panel_knob_does_not_scroll_another_knob_under_the_pointer() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    open_panel_on(&mut harness, KH120_DEVICE_NAME, PanelTab::Standby);
    // The panel scrolls: a wheel the standby time knob did not take would bring the standby
    // level knob below it under the pointer.
    let label = texts::knob_label(STANDBY_TIME_LABEL);
    let center = slider_center(&harness, &label);
    harness.hover_at(center);
    for _ in 0..8 {
        wheel(&mut harness, -1.0);
        harness.step();
    }
    wait_until(&mut harness, "the standby time write", |_| {
        !sets(&simulator, &pointer(paths::STANDBY_TIME)).is_empty()
    });
    harness.run_steps(5);
    barrier(&simulator);
    for other in ["device/standby/level", paths::LOGO_BRIGHTNESS] {
        assert!(sets(&simulator, &pointer(other)).is_empty(), "{other}");
    }
    assert!(delay_sets(&simulator).is_empty());
}

#[test]
fn a_group_move_is_relative_to_where_the_drag_started() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    kh750.set_value(paths::OUTPUT_LEVEL, json!(90.0));
    wait_for_level(&mut harness, 90.0);
    let start = slider_center(&harness, &texts::group_level(GROUP_NAME));
    // A short move down (about 3 dB), smaller than the change of the loudest member below.
    harness.drag_at(start);
    for frame in 1..=4 {
        harness.hover_at(start + egui::vec2(0.0, 1.25 * frame as f32));
        harness.step();
    }
    // The loudest member changes while the group fader is held.
    kh120.set_value(paths::OUTPUT_LEVEL, json!(80.0));
    wait_for_level(&mut harness, 80.0);
    harness.drop_at(start + egui::vec2(0.0, 5.0));
    wait_until(&mut harness, "both level sets", |_| {
        !level_sets(&kh120).is_empty() && !level_sets(&kh750).is_empty()
    });
    let first = level_sets(&kh120)[0];
    let second = level_sets(&kh750)[0];
    assert!(second < 90.0, "the KH 750 went up: {second}");
    assert!(
        ((first - 80.0) - (second - 90.0)).abs() < 1e-9,
        "{first} {second}"
    );
}

#[test]
fn a_group_raises_its_quieter_members_when_the_loudest_is_at_its_limit() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    kh120.set_value(paths::OUTPUT_LEVEL, json!(120.0));
    kh750.set_value(paths::OUTPUT_LEVEL, json!(90.0));
    wait_for_level(&mut harness, 120.0);
    wait_for_level(&mut harness, 90.0);
    let start = slider_center(&harness, &texts::group_level(GROUP_NAME));
    harness.drag_at(start);
    for frame in 1..=4 {
        harness.hover_at(start - egui::vec2(0.0, 5.0 * frame as f32));
        harness.step();
    }
    harness.drop_at(start - egui::vec2(0.0, 20.0));
    wait_until(&mut harness, "the KH 750 set", |_| {
        !level_sets(&kh750).is_empty()
    });
    harness.run_steps(5);
    barrier(&kh120);
    assert!(level_sets(&kh750)[0] > 90.0);
    assert!(level_sets(&kh120).is_empty(), "{:?}", level_sets(&kh120));
}

#[test]
fn scrolling_the_panel_from_a_gap_never_turns_a_knob() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    open_panel_on(&mut harness, KH120_DEVICE_NAME, PanelTab::Device);
    harness.set_size(egui::vec2(1200.0, 420.0));
    harness.run_steps(2);
    let knob = slider_center(&harness, &texts::knob_label(LOGO_LABEL));
    // Above the knob, on no control: the wheel scrolls the panel, and knobs pass under it.
    harness.hover_at(knob - egui::vec2(0.0, 40.0));
    for _ in 0..12 {
        wheel(&mut harness, -1.0);
        harness.step();
    }
    harness.run_steps(5);
    barrier(&simulator);
    assert!(
        delay_sets(&simulator).is_empty(),
        "{:?}",
        delay_sets(&simulator)
    );
    assert!(sets(&simulator, &pointer(paths::LOGO_BRIGHTNESS)).is_empty());
}

#[test]
fn a_knob_on_an_out_of_range_value_turned_further_out_writes_nothing() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::DELAY, json!(6000));
    wait_until(&mut harness, "the reported delay", |harness| {
        harness.query_by_label_contains("125,00 ms").is_some()
    });
    let end = turn_knob(&mut harness, DELAY_LABEL, 90.0, 150.0);
    harness.drop_at(end);
    harness.run_steps(5);
    barrier(&simulator);
    assert!(
        delay_sets(&simulator).is_empty(),
        "{:?}",
        delay_sets(&simulator)
    );
}

#[test]
fn a_fader_on_an_out_of_range_level_pushed_further_out_writes_nothing() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(125.0));
    wait_for_level(&mut harness, 125.0);
    let start = slider_center(&harness, texts::LEVEL.get());
    harness.drag_at(start);
    for frame in 1..=4 {
        harness.hover_at(start - egui::vec2(0.0, 5.0 * frame as f32));
        harness.step();
    }
    harness.drop_at(start - egui::vec2(0.0, 20.0));
    harness.run_steps(5);
    barrier(&simulator);
    assert!(
        level_sets(&simulator).is_empty(),
        "{:?}",
        level_sets(&simulator)
    );
}

#[test]
fn a_typed_delay_outside_the_range_is_refused_on_the_strip_knob() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let position = slider_center(&harness, DELAY_LABEL);
    double_click_at(&mut harness, position);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.get_by_role(Role::TextInput).type_text("5000");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(5);
    barrier(&simulator);
    assert!(
        delay_sets(&simulator).is_empty(),
        "{:?}",
        delay_sets(&simulator)
    );
}

#[test]
fn a_typed_level_just_outside_the_range_is_refused_too() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let position = level_readout(&harness, 100.0).rect().center();
    double_click_at(&mut harness, position);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.get_by_role(Role::TextInput).type_text("120,2");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(5);
    barrier(&simulator);
    assert!(
        level_sets(&simulator).is_empty(),
        "{:?}",
        level_sets(&simulator)
    );
}

/// The drag is the gesture: a wheel turned while the knob is held must not write a value of its
/// own in the middle of it.
#[test]
fn the_wheel_during_a_knob_drag_writes_nothing_of_its_own() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let end = turn_knob(&mut harness, DELAY_LABEL, 90.0, 150.0);
    wheel(&mut harness, 3.0);
    harness.run_steps(40);
    harness.drop_at(end);
    harness.run_steps(5);
    barrier(&simulator);
    let sets = delay_sets(&simulator);
    assert_eq!(sets.len(), 1, "{sets:?}");
}

/// The value entry of a knob ends with Escape without a write.
#[test]
fn escape_in_a_knob_entry_writes_nothing() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let position = slider_center(&harness, DELAY_LABEL);
    double_click_at(&mut harness, position);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.get_by_role(Role::TextInput).type_text("10");
    harness.key_press(egui::Key::Escape);
    harness.run_steps(5);
    barrier(&simulator);
    assert!(
        delay_sets(&simulator).is_empty(),
        "{:?}",
        delay_sets(&simulator)
    );
}

/// The level entry left by a click elsewhere writes nothing: only Enter takes the value.
#[test]
fn clicking_away_from_the_level_entry_writes_nothing() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let position = level_readout(&harness, 100.0).rect().center();
    double_click_at(&mut harness, position);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.get_by_role(Role::TextInput).type_text("87,5");
    harness.run_steps(1);
    click_at(&mut harness, egui::pos2(5.0, 400.0));
    harness.run_steps(5);
    barrier(&simulator);
    assert!(
        level_sets(&simulator).is_empty(),
        "{:?}",
        level_sets(&simulator)
    );
}
