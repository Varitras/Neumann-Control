//! The clip history: the count on the meter, the toolbar's clip list, the reset in the device
//! panel and in the list, and the switch in the settings.

use crate::support::*;
use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::panel_tabs::PanelTab;
use neumann_control_app::texts;
use neumann_control_core::simulator::{SimulatedModel, Simulator};
use serde_json::json;

const INPUT_CLIP: &str = "m/in/clip";

/// Input A clips once: on, then off again.
fn clip_once(simulator: &Simulator, harness: &mut Harness<'static, NeumannApp>) {
    simulator.set_value(INPUT_CLIP, json!([true, false]));
    read_meanwhile(simulator, harness);
    simulator.set_value(INPUT_CLIP, json!([false, false]));
    read_meanwhile(simulator, harness);
}

/// Steps until the app has read the clip list again and taken the answer.
fn read_meanwhile(simulator: &Simulator, harness: &mut Harness<'static, NeumannApp>) {
    let start = simulator.requests().len();
    wait_until(harness, "a read of the clip list", |_| {
        simulator.requests()[start..]
            .iter()
            .any(|request| request.to_string().contains("\"clip\""))
    });
    barrier(simulator);
    harness.run_steps(4);
}

fn badge_label() -> String {
    texts::meter_clips(&texts::meter_label(texts::INPUT_METERS.get(), "A"), 1)
}

fn toolbar_button(harness: &Harness<'static, NeumannApp>, count: usize) -> bool {
    harness
        .query_all_by_label(&texts::clips(count))
        .any(|node| node.accesskit_node().role() == Role::Button)
}

#[test]
fn a_clip_shows_its_count_on_the_meter() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    clip_once(&simulator, &mut harness);
    wait_until(&mut harness, "the count on the meter", |harness| {
        harness.query_by_label(&badge_label()).is_some()
    });
}

#[test]
fn the_toolbar_offers_the_clip_list_after_a_clip() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    assert!(!toolbar_button(&harness, 0));
    clip_once(&simulator, &mut harness);
    wait_until(&mut harness, "the toolbar button", |harness| {
        toolbar_button(harness, 1)
    });
}

#[test]
fn the_clip_list_names_speaker_and_channel() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    clip_once(&simulator, &mut harness);
    wait_until(&mut harness, "the toolbar button", |harness| {
        toolbar_button(harness, 1)
    });
    harness
        .query_all_by_label(&texts::clips(1))
        .find(|node| node.accesskit_node().role() == Role::Button)
        .unwrap()
        .click();
    harness.run_steps(4);
    let channel = texts::clip_channel(true, "A");
    wait_for_label(&mut harness, &channel);
    assert!(
        harness
            .query_all_by_label(device_name(SimulatedModel::Kh120Ii))
            .count()
            >= 2
    );
}

/// The count on the meter is a way into the list.
#[test]
fn clicking_the_clip_count_opens_the_clip_list() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    clip_once(&simulator, &mut harness);
    wait_until(&mut harness, "the count on the meter", |harness| {
        harness.query_by_label(&badge_label()).is_some()
    });
    harness.get_by_label(&badge_label()).click();
    harness.run_steps(4);
    wait_for_label(&mut harness, &texts::clip_channel(true, "A"));
}

#[test]
fn resetting_all_clips_empties_the_list() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    clip_once(&simulator, &mut harness);
    wait_until(&mut harness, "the count on the meter", |harness| {
        harness.query_by_label(&badge_label()).is_some()
    });
    harness.get_by_label(&badge_label()).click();
    harness.run_steps(4);
    harness.get_by_label(texts::RESET_ALL_CLIPS.get()).click();
    harness.run_steps(4);
    assert!(harness.query_by_label(&badge_label()).is_none());
    assert!(!toolbar_button(&harness, 1));
}

/// The panel's reset clears this speaker's clips; the other keeps its own.
#[test]
fn resetting_one_speaker_keeps_the_other() {
    let (kh120, kh750, _directory, mut harness) = two_speakers(Vec::new());
    for simulator in [&kh120, &kh750] {
        simulator.set_value(INPUT_CLIP, json!([true, false]));
    }
    wait_until(&mut harness, "two clips", |harness| {
        toolbar_button(harness, 2)
    });
    open_panel_on(
        &mut harness,
        device_name(SimulatedModel::Kh120Ii),
        PanelTab::Device,
    );
    scroll_to_and_click(&mut harness, texts::RESET_CLIPS.get());
    harness.run_steps(4);
    wait_until(&mut harness, "one clip left", |harness| {
        toolbar_button(harness, 1)
    });
}

fn switch_clip_counting(harness: &mut Harness<'static, NeumannApp>) {
    open_settings_tab(harness, texts::SETTINGS_DESK.get());
    harness.get_by_label(texts::CLIP_COUNTING.get()).click();
    harness.run_steps(4);
    close_window(harness);
    harness.run_steps(4);
}

#[test]
fn without_clip_counting_no_count_and_no_button() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    switch_clip_counting(&mut harness);
    clip_once(&simulator, &mut harness);
    assert!(harness.query_by_label(&badge_label()).is_none());
    assert!(!toolbar_button(&harness, 1));
}

/// Counted while switched off, the clips do not come back when it is switched on again.
#[test]
fn switching_clip_counting_on_starts_from_zero() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    switch_clip_counting(&mut harness);
    clip_once(&simulator, &mut harness);
    switch_clip_counting(&mut harness);
    assert!(harness.query_by_label(&badge_label()).is_none());
    assert!(!toolbar_button(&harness, 1));
}

/// A removed speaker takes its clips with it, from the list and from the toolbar.
#[test]
fn a_removed_speaker_leaves_the_clip_list() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    clip_once(&simulator, &mut harness);
    wait_until(&mut harness, "the count on the meter", |harness| {
        harness.query_by_label(&badge_label()).is_some()
    });
    open_panel(&mut harness, device_name(SimulatedModel::Kh120Ii));
    // The panel lies over the desk when it is embedded: a pointer click would land on it.
    harness.get_by_label(&badge_label()).click_accesskit();
    let channel = texts::clip_channel(true, "A");
    wait_for_label(&mut harness, &channel);
    scroll_to_and_click(&mut harness, texts::REMOVE.get());
    wait_for_label(&mut harness, texts::REMOVE_TITLE.get());
    harness
        .query_all_by_label(texts::REMOVE.get())
        .last()
        .expect("the dialog's button")
        .click_accesskit();
    harness.run_steps(4);
    assert!(harness.query_by_label(&channel).is_none());
    assert!(!toolbar_button(&harness, 1));
}
