//! The compact mode: switching there and back, one row per ungrouped speaker and per group,
//! rows writing like the strips do, and each model's buttons chosen by right click.

use crate::support::*;
use eframe::egui::{self, accesskit::Role, Key, Modifiers, ViewportCommand, ViewportId};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::paths;
use neumann_control_app::texts;
use neumann_control_app::window_placement::{min_size, COMPACT_WINDOW_SIZE};
use neumann_control_core::settings::{self, ButtonLabels, CompactButton, Design, SETTINGS_FILE};
use neumann_control_core::simulator::{SimulatedModel, Simulator};
use neumann_control_core::ssc::wire::DeviceError;
use serde_json::Value;
use std::collections::BTreeMap;

fn press_compact_shortcut(harness: &mut Harness<'static, NeumannApp>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run_steps(2);
}

const MONITOR: &str = KH120_PRODUCT;
const SUBWOOFER: &str = KH750_PRODUCT;

fn right_click_button(harness: &mut Harness<'static, NeumannApp>, label: &str) {
    harness
        .get_by_role_and_label(Role::Button, label)
        .click_secondary();
    harness.run_steps(2);
}

/// A field being edited keeps its keys, Ctrl+K too (egui's text field uses it): the desk
/// stays, and so does what was typed.
#[test]
fn ctrl_k_in_a_text_field_keeps_the_desk() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let position = level_readout(&harness, 100.0).rect().center();
    double_click_at(&mut harness, position);
    harness.get_by_role(Role::TextInput);
    press_compact_shortcut(&mut harness);
    harness.get_by_label(texts::GROUPS.get());
    harness.get_by_role(Role::TextInput);
}

/// A typed value left open when its view went (to the compact mode and back) is gone with
/// it: back on the desk the strip shows the level, not the old text to be entered by mistake.
#[test]
fn a_typed_value_does_not_come_back_with_its_view() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let position = level_readout(&harness, 100.0).rect().center();
    double_click_at(&mut harness, position);
    harness.get_by_role(Role::TextInput).type_text("5");
    harness.run_steps(1);
    for _ in 0..2 {
        harness.get_by_label(texts::COMPACT.get()).click();
        harness.run_steps(3);
    }
    assert!(harness.query_by_role(Role::TextInput).is_none());
    level_readout(&harness, 100.0);
}

fn choose(harness: &mut Harness<'static, NeumannApp>, item: &str) {
    harness.get_by_label(item).click();
    harness.run_steps(3);
}

fn stored_buttons(directory: &tempfile::TempDir, model: &str) -> Option<Vec<CompactButton>> {
    let settings = settings::load(&directory.path().join(SETTINGS_FILE));
    settings.desk.compact_layouts.get(model).cloned()
}

fn switch(text: &str) -> CompactButton {
    CompactButton::Switch(paths::path(text))
}

fn left_of(harness: &Harness<'static, NeumannApp>, label: &str) -> f32 {
    harness
        .get_by_role_and_label(Role::Button, label)
        .rect()
        .left()
}

fn drag_level(harness: &mut Harness<'static, NeumannApp>, label: &str, by: f32) {
    let start = harness
        .get_by_role_and_label(Role::Slider, label)
        .rect()
        .center();
    harness.drag_at(start);
    for frame in 1..=4 {
        harness.hover_at(start + egui::vec2(by * frame as f32 / 4.0, 0.0));
        harness.step();
    }
    harness.drop_at(start + egui::vec2(by, 0.0));
}

#[test]
fn the_shortcut_switches_to_compact_and_back_and_is_saved() {
    let (_simulator, directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let path = directory.path().join(SETTINGS_FILE);
    harness.get_by_label(texts::GROUPS.get());
    press_compact_shortcut(&mut harness);
    assert!(settings::load(&path).desk.compact);
    assert!(
        harness.query_by_label(texts::GROUPS.get()).is_none(),
        "the compact toolbar leaves adding to the desk"
    );
    harness.get_by_label(KH120_DEVICE_NAME);
    harness.get_by_label(texts::MASTER.get());
    harness.get_by_label(texts::COMPACT.get()).click();
    harness.run_steps(2);
    assert!(!settings::load(&path).desk.compact);
    harness.get_by_label(texts::GROUPS.get());
}

#[test]
fn a_compact_row_writes_its_level_once_when_let_go() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    press_compact_shortcut(&mut harness);
    drag_level(&mut harness, texts::LEVEL.get(), -40.0);
    wait_until(&mut harness, "a level set", |_| {
        !level_sets(&simulator).is_empty()
    });
    harness.run_steps(5);
    barrier(&simulator);
    let sets = level_sets(&simulator);
    assert_eq!(sets.len(), 1, "{sets:?}");
    assert!(sets[0] < 100.0, "{sets:?}");
}

#[test]
fn a_group_has_one_row_instead_of_its_members() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    press_compact_shortcut(&mut harness);
    assert!(harness.query_by_label(KH120_DEVICE_NAME).is_none());
    assert!(harness.query_by_label(KH750_DEVICE_NAME).is_none());
    harness.get_by_label(GROUP_NAME);
    harness.get_by_label(&texts::group_mute(GROUP_NAME)).click();
    wait_until(&mut harness, "group mute", |_| {
        sets(&kh120, &pointer(paths::MUTE)) == [Value::Bool(true)]
            && sets(&kh750, &pointer(paths::MUTE)) == [Value::Bool(true)]
    });
    drag_level(&mut harness, &texts::group_level(GROUP_NAME), -20.0);
    wait_until(&mut harness, "both level sets", |_| {
        !sets(&kh120, &pointer(paths::OUTPUT_LEVEL)).is_empty()
            && !sets(&kh750, &pointer(paths::OUTPUT_LEVEL)).is_empty()
    });
    assert_eq!(
        sets(&kh120, &pointer(paths::OUTPUT_LEVEL)),
        sets(&kh750, &pointer(paths::OUTPUT_LEVEL))
    );
}

#[test]
fn compact_rows_are_one_line_high_and_follow_each_other() {
    let (_kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    press_compact_shortcut(&mut harness);
    let center = |harness: &Harness<'static, NeumannApp>, label: &str| {
        harness
            .get_by_role_and_label(Role::Slider, label)
            .rect()
            .center()
            .y
    };
    // Compact mode has no "Scan": the switch happened.
    assert!(harness.query_by_label(texts::SCAN.get()).is_none());
    let group = center(&harness, &texts::group_level(GROUP_NAME));
    let master = center(&harness, texts::MASTER_LEVEL.get());
    // Neighbouring rows, the master below: their faders are about one row apart, not a window
    // height.
    let apart = master - group;
    assert!(
        (0.0..60.0).contains(&apart),
        "group {group}, master {master}"
    );
}

#[test]
fn compact_columns_line_up_between_speaker_and_master_rows() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    press_compact_shortcut(&mut harness);
    assert!(harness.query_by_label(texts::SCAN.get()).is_none());
    let bars: Vec<f32> = harness
        .query_all_by_label(texts::INPUT_METERS.get())
        .map(|node| node.rect().left())
        .collect();
    assert_eq!(bars.len(), 2, "speaker and master row");
    assert!((bars[0] - bars[1]).abs() < 0.5, "{bars:?}");
}

#[test]
fn mute_stays_reachable_in_the_narrowest_compact_window() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    press_compact_shortcut(&mut harness);
    harness.set_size(min_size(true, Design::Classic).into());
    harness.run_steps(2);
    let mute = harness.get_by_label(texts::MUTE.get()).rect();
    let fits = mute.right() <= min_size(true, Design::Classic)[0];
    let scrolls = harness
        .query_all_by_role(Role::ScrollBar)
        .any(|bar| bar.rect().width() > bar.rect().height());
    assert!(fits || scrolls, "mute at {mute:?} without a way there");
}

#[test]
fn the_toolbar_does_not_overlap_itself_in_the_narrowest_window() {
    for language in [
        settings::LanguageChoice::German,
        settings::LanguageChoice::English,
    ] {
        toolbar_fits_the_narrowest_window(language, ButtonLabels::Text);
    }
    // Words with symbols are wider than the narrowest window: the toolbar falls back to symbols.
    for labels in [ButtonLabels::TextAndSymbols, ButtonLabels::Symbols] {
        toolbar_fits_the_narrowest_window(settings::LanguageChoice::German, labels);
    }
}

/// The widest toolbar in `language`: with the average response time, which comes after a
/// measurement, "Dim" while dimmed and the clip button after a clip. At 480 points the first
/// two ran under the left buttons.
fn toolbar_fits_the_narrowest_window(language: settings::LanguageChoice, labels: ButtonLabels) {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_reply_delay(REPLY_DELAY);
    let directory = tempfile::tempdir().unwrap();
    let path = settings_file(directory.path(), vec![manual_for(&simulator)]);
    let mut stored = settings::load(&path);
    stored.desk.language = language;
    stored.desk.button_labels = labels;
    settings::save(&stored, &path).unwrap();
    let mut harness = harness(path, Vec::new());
    harness.set_size(min_size(false, Design::Classic).into());
    wait_until(&mut harness, "the average response time", |harness| {
        harness
            .query_by_label_contains(&format!("{} ", texts::RESPONSE_TIME))
            .is_some()
    });
    harness.key_press_modifiers(Modifiers::COMMAND, Key::D);
    wait_for_label(&mut harness, texts::DIM.get());
    simulator.set_value("m/in/clip", serde_json::json!([true, false]));
    wait_for_label(&mut harness, &texts::clips(1));
    harness.run_steps(2);
    let response_time = harness
        .query_by_label_contains(&format!("{} ", texts::RESPONSE_TIME))
        .and_then(|node| node.value())
        .expect("the average response time");
    let clips = texts::clips(1);
    let toolbar = [
        &clips,
        texts::SCAN.get(),
        texts::ADD_ADDRESS.get(),
        texts::GROUPS.get(),
        &response_time,
        texts::CUSTOMIZE_STRIPS.get(),
        texts::DIM.get(),
        texts::COMPACT.get(),
        texts::HISTORY.get(),
        texts::SETTINGS.get(),
        texts::HELP.get(),
    ];
    let rects: Vec<egui::Rect> = toolbar
        .iter()
        .map(|label| harness.get_by_label(label).rect())
        .collect();
    for (index, rect) in rects.iter().enumerate() {
        assert!(
            rect.right() <= min_size(false, Design::Classic)[0],
            "{} at {rect:?}",
            toolbar[index]
        );
        for (later, other) in rects.iter().enumerate().skip(index + 1) {
            let (one, two) = (toolbar[index], toolbar[later]);
            assert!(
                !rect.intersects(*other),
                "{one} {rect:?} and {two} {other:?}"
            );
        }
    }
}

#[test]
fn a_compact_row_says_why_a_write_was_refused() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::CONTROL_MODE, serde_json::json!("LOCAL"));
    press_compact_shortcut(&mut harness);
    drag_level(&mut harness, texts::LEVEL.get(), -40.0);
    let message = texts::describe_rejection(DeviceError::LOCAL_MODE);
    wait_until(&mut harness, "the LOCAL message", |harness| {
        harness.query_by_label(&message).is_some()
    });
}

#[test]
fn a_group_row_says_why_a_members_write_was_refused() {
    let (kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    kh120.set_value(paths::CONTROL_MODE, serde_json::json!("LOCAL"));
    press_compact_shortcut(&mut harness);
    drag_level(&mut harness, &texts::group_level(GROUP_NAME), -40.0);
    let message = texts::describe_rejection(DeviceError::LOCAL_MODE);
    // On the group row and on the master row, which both hold the member.
    wait_until(&mut harness, "the LOCAL message", |harness| {
        harness.query_all_by_label_contains(&message).count() == 2
    });
}

/// The default buttons after mute; the EQ window, drawn inside the test window, would lie over
/// the row, so each is opened by a test of its own.
#[test]
fn a_compact_row_opens_the_eq() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    press_compact_shortcut(&mut harness);
    harness.set_size(EXPANDED_WINDOW_SIZE.into());
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
}

#[test]
fn a_compact_row_opens_the_details() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    press_compact_shortcut(&mut harness);
    harness
        .get_by_role_and_label(Role::Button, texts::DETAILS.get())
        .click();
    wait_until(&mut harness, "the device panel", |harness| {
        harness.query_by_label(texts::TAB_OVERVIEW.get()).is_some()
    });
}

#[test]
fn a_compact_button_is_hidden_and_another_added_by_right_click() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    press_compact_shortcut(&mut harness);
    right_click_button(&mut harness, texts::MUTE.get());
    let menus = harness.query_all_by_label(texts::ADD_BUTTON.get()).count();
    assert_eq!(menus, 1, "the button's menu only, not also the row's");
    choose(&mut harness, texts::HIDE.get());
    assert!(harness
        .query_by_role_and_label(Role::Button, texts::MUTE.get())
        .is_none());
    let hidden = vec![CompactButton::Eq, CompactButton::Details];
    assert_eq!(stored_buttons(&directory, MONITOR), Some(hidden));
    right_click_button(&mut harness, texts::EQ.get());
    choose(&mut harness, texts::ADD_BUTTON.get());
    // The menu names it as the button does.
    choose(&mut harness, texts::IDENTIFY.get());
    harness.get_by_role_and_label(Role::Button, texts::IDENTIFY.get());
    let stored = stored_buttons(&directory, MONITOR).unwrap();
    assert_eq!(stored.last(), Some(&switch(paths::IDENTIFY)));
}

/// With own layouts, hiding a button on one speaker's row leaves the other speaker of the
/// model as it was, and is kept for that speaker only.
#[test]
fn own_compact_layouts_keep_the_other_speaker_of_the_model() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh120Ii];
    let (_simulators, directory, mut harness) = desk_of(&models, BTreeMap::new());
    open_settings_tab(&mut harness, texts::SETTINGS_DESK.get());
    harness.get_by_label(texts::LAYOUTS_PER_MODEL.get()).click();
    harness.run_steps(1);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    press_compact_shortcut(&mut harness);
    let eq_buttons = |harness: &Harness<'static, NeumannApp>| {
        harness
            .query_all_by_role_and_label(Role::Button, texts::EQ.get())
            .count()
    };
    assert_eq!(eq_buttons(&harness), 2);
    harness
        .query_all_by_role_and_label(Role::Button, texts::EQ.get())
        .next()
        .unwrap()
        .click_secondary();
    harness.run_steps(2);
    choose(&mut harness, texts::HIDE.get());
    assert_eq!(eq_buttons(&harness), 1);
    let desk = settings::load(&directory.path().join(SETTINGS_FILE)).desk;
    assert!(desk.compact_layouts.is_empty());
    assert_eq!(desk.speaker_compact_layouts.len(), 1);
}

#[test]
fn a_compact_button_moves_right_and_the_default_comes_back() {
    let (_simulators, directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    press_compact_shortcut(&mut harness);
    right_click_button(&mut harness, texts::MUTE.get());
    choose(&mut harness, texts::MOVE_RIGHT.get());
    assert!(left_of(&harness, texts::EQ.get()) < left_of(&harness, texts::MUTE.get()));
    right_click_button(&mut harness, texts::MUTE.get());
    choose(&mut harness, texts::DEFAULT_LAYOUT.get());
    assert!(left_of(&harness, texts::MUTE.get()) < left_of(&harness, texts::EQ.get()));
    assert_eq!(stored_buttons(&directory, MONITOR), None);
}

/// With no button left the rest of the row still offers adding one.
#[test]
fn a_row_without_buttons_still_offers_adding() {
    let (_simulators, _directory, mut harness) =
        desk_of(&[SimulatedModel::Kh120Ii], BTreeMap::new());
    press_compact_shortcut(&mut harness);
    for button in [texts::MUTE, texts::EQ, texts::DETAILS] {
        right_click_button(&mut harness, button.get());
        choose(&mut harness, texts::HIDE.get());
    }
    harness.get_by_label(KH120_DEVICE_NAME).click_secondary();
    harness.run_steps(2);
    choose(&mut harness, texts::ADD_BUTTON.get());
    choose(&mut harness, texts::DETAILS.get());
    harness.get_by_role_and_label(Role::Button, texts::DETAILS.get());
}

#[test]
fn compact_buttons_are_chosen_per_model() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh750];
    let (_simulators, directory, mut harness) = desk_of(&models, BTreeMap::new());
    press_compact_shortcut(&mut harness);
    let row_of = |harness: &Harness<'static, NeumannApp>, name: &str| {
        harness.get_by_label(name).rect().center().y
    };
    let monitor_row = row_of(&harness, KH120_DEVICE_NAME);
    let monitor_eq = harness
        .query_all_by_role_and_label(Role::Button, texts::EQ.get())
        .find(|node| (node.rect().center().y - monitor_row).abs() < 10.0)
        .expect("the monitor's EQ button");
    monitor_eq.click_secondary();
    harness.run_steps(2);
    choose(&mut harness, texts::HIDE.get());
    let left: Vec<f32> = harness
        .query_all_by_role_and_label(Role::Button, texts::EQ.get())
        .map(|node| node.rect().center().y)
        .collect();
    let subwoofer_row = row_of(&harness, KH750_DEVICE_NAME);
    assert_eq!(left.len(), 1, "{left:?}");
    assert!((left[0] - subwoofer_row).abs() < 10.0, "{left:?}");
    assert!(stored_buttons(&directory, MONITOR).is_some());
    assert_eq!(stored_buttons(&directory, SUBWOOFER), None);
}

/// As on the desk, a right click on a group's compact row offers to delete it; the dialog asks.
#[test]
fn a_right_click_on_a_compact_group_row_deletes_the_group() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    press_compact_shortcut(&mut harness);
    harness.get_by_label(GROUP_NAME).click_secondary();
    harness.run_steps(2);
    harness.get_by_label(texts::DELETE_GROUP_MENU.get()).click();
    harness.run_steps(2);
    harness.get_by_label(&texts::delete_question(GROUP_NAME));
    harness.get_by_label(texts::DELETE_GROUP.get()).click();
    harness.run_steps(2);
    assert!(settings::load(&directory.path().join(SETTINGS_FILE))
        .groups
        .is_empty());
}

/// What the window is told in the frame the compact shortcut arrives in.
fn commands_of_a_mode_switch(harness: &mut Harness<'static, NeumannApp>) -> Vec<ViewportCommand> {
    harness.input_mut().events.push(egui::Event::Key {
        key: Key::K,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    });
    harness.step();
    let commands = harness.output().viewport_output[&ViewportId::ROOT]
        .commands
        .clone();
    harness.run_steps(6);
    commands
}

/// The desk needs a wider window than the compact mode, whose toolbar has no buttons on the
/// left: each mode tells the window its own least size.
#[test]
fn each_mode_tells_the_window_its_least_size() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let to_compact = commands_of_a_mode_switch(&mut harness);
    let compact = ViewportCommand::MinInnerSize(egui::Vec2::from(min_size(true, Design::Classic)));
    assert!(to_compact.contains(&compact), "{to_compact:?}");
    let to_desk = commands_of_a_mode_switch(&mut harness);
    let desk = ViewportCommand::MinInnerSize(egui::Vec2::from(min_size(false, Design::Classic)));
    assert!(to_desk.contains(&desk), "{to_desk:?}");
}

/// Into the compact mode without a size of its own, the fit alone sizes the window: the switch
/// also sent the mode's first size, which the fit then took for the user's and gave up.
#[test]
fn a_mode_without_a_size_of_its_own_gets_no_first_size_beside_the_fit() {
    let (_kh120, _kh750, _directory, mut harness) = two_speakers(Vec::new());
    harness.run_steps(2);
    let first = ViewportCommand::InnerSize(egui::Vec2::from(COMPACT_WINDOW_SIZE));
    let commands = commands_of_a_mode_switch(&mut harness);
    assert!(!commands.contains(&first), "{commands:?}");
}

/// Under Wayland, "not maximized" sent to a window that is not maximized brought the
/// compositor's old size back over the desk's own: only a change of the state is sent.
#[test]
fn back_from_compact_an_unmaximized_window_is_not_told_so() {
    let (_kh120, _kh750, _directory, mut harness) = two_speakers(Vec::new());
    harness.run_steps(2);
    press_compact_shortcut(&mut harness);
    harness.run_steps(6);
    let commands = commands_of_a_mode_switch(&mut harness);
    assert!(
        !commands.contains(&ViewportCommand::Maximized(false)),
        "{commands:?}"
    );
}

/// Back from the compact mode the desk has its own size again. The switch set the size on the
/// winit window directly, beside egui's own size commands: under Wayland it came late or not at
/// all, the desk stayed as small as the compact rows, and that size was then kept for the desk.
#[test]
fn back_from_compact_the_desk_has_its_size_again() {
    let (_kh120, _kh750, _directory, mut harness) = two_speakers(Vec::new());
    harness.run_steps(2);
    let desk = harness.ctx.content_rect().size();
    press_compact_shortcut(&mut harness);
    harness.run_steps(6);
    assert_ne!(harness.ctx.content_rect().size(), desk, "compact");
    press_compact_shortcut(&mut harness);
    harness.run_steps(6);
    assert_eq!(harness.ctx.content_rect().size(), desk);
}

/// Compact without a saved window of its own is fitted to its rows, as the first desk is: it
/// used to open at a fixed size, cut off on the right and with empty space below.
#[test]
fn compact_without_a_saved_window_fits_its_rows() {
    let (_kh120, _kh750, _directory, mut harness) = two_speakers(Vec::new());
    let before = harness.ctx.content_rect();
    press_compact_shortcut(&mut harness);
    harness.run_steps(6);
    let window = harness.ctx.content_rect();
    assert!(
        window.width() < before.width() && window.height() < before.height(),
        "{window:?} after {before:?}"
    );
    for button in harness.query_all_by_role(Role::Button) {
        assert!(window.contains_rect(button.rect()), "{button:?} cut off");
    }
    assert_eq!(harness.query_all_by_role(Role::ScrollBar).count(), 0);
}

/// Compact mode has no "Scan" and no "+ Address": without speakers it names the way back to the
/// desk instead of buttons that are not there.
#[test]
fn compact_mode_without_speakers_names_the_way_back() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut first_start = settings::Settings::default();
    first_start.desk.compact = true;
    settings::save(&first_start, &path).unwrap();
    let mut harness = harness(path, Vec::new());
    harness.run_steps(3);
    assert!(harness.query_by_label(texts::SCAN.get()).is_none());
    harness.get_by_label(texts::NO_SPEAKERS_COMPACT.get());
}
