//! Groups on the desk: group fader, group and master mute, linked settings, the groups window
//! and the device panel's group tab.

use crate::support::*;
use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::groups::linkable_label;
use neumann_control_app::panel_tabs::PanelTab;
use neumann_control_app::paths;
use neumann_control_app::texts;
use neumann_control_app::views::groups_window::GROUPS_WINDOW_MIN_SIZE;
use neumann_control_app::writes::Refusal;
use neumann_control_core::settings::{
    self, ColorChoice, GroupSettings, GroupStrip, Linkable, Settings, SETTINGS_FILE,
};
use neumann_control_core::simulator::{SimulatedModel, Simulator};
use serde_json::{json, Value};
use std::time::Duration;

#[test]
fn group_fader_moves_every_member_by_the_same_amount() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    let label = texts::group_level(GROUP_NAME);
    let start = harness
        .get_by_role_and_label(Role::Slider, &label)
        .rect()
        .center();
    harness.drag_at(start);
    for frame in 1..=4 {
        harness.hover_at(start + egui::vec2(0.0, 5.0 * frame as f32));
        harness.step();
    }
    harness.drop_at(start + egui::vec2(0.0, 20.0));
    wait_until(&mut harness, "both level sets", |_| {
        !sets(&kh120, &pointer(paths::OUTPUT_LEVEL)).is_empty()
            && !sets(&kh750, &pointer(paths::OUTPUT_LEVEL)).is_empty()
    });
    let first = sets(&kh120, &pointer(paths::OUTPUT_LEVEL));
    let second = sets(&kh750, &pointer(paths::OUTPUT_LEVEL));
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first, second);
    assert!(first[0].as_f64().unwrap() < 100.0);
}

#[test]
fn linked_mute_reaches_the_other_member() {
    let (kh120, kh750, _directory, mut harness) = grouped(vec![Linkable::Mute]);
    harness
        .get_all_by_label(texts::MUTE.get())
        .next()
        .unwrap()
        .click();
    wait_until(&mut harness, "both mute sets", |_| {
        !sets(&kh120, MUTE_POINTER).is_empty() && !sets(&kh750, MUTE_POINTER).is_empty()
    });
}

#[test]
fn unlinked_mute_stays_with_its_speaker() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    harness
        .get_all_by_label(texts::MUTE.get())
        .next()
        .unwrap()
        .click();
    wait_until(&mut harness, "one mute set", |_| {
        !sets(&kh120, MUTE_POINTER).is_empty() || !sets(&kh750, MUTE_POINTER).is_empty()
    });
    harness.run_steps(5);
    barrier(&kh120);
    barrier(&kh750);
    let total = sets(&kh120, MUTE_POINTER).len() + sets(&kh750, MUTE_POINTER).len();
    assert_eq!(total, 1);
}

#[test]
fn group_and_master_mute_switch_all() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    harness.get_by_label(&texts::group_mute(GROUP_NAME)).click();
    wait_until(&mut harness, "group mute", |_| {
        sets(&kh120, MUTE_POINTER) == [Value::Bool(true)]
            && sets(&kh750, MUTE_POINTER) == [Value::Bool(true)]
    });
    // All muted now, so the master switches all back on.
    harness.get_by_label(texts::MUTE_ALL.get()).click();
    let unmuted = [Value::Bool(true), Value::Bool(false)];
    wait_until(&mut harness, "master unmute", |_| {
        sets(&kh120, MUTE_POINTER) == unmuted && sets(&kh750, MUTE_POINTER) == unmuted
    });
}

#[test]
fn link_buttons_toggle_and_are_saved() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    harness
        .get_by_label(&texts::link_label(linkable_label(Linkable::Level)))
        .click();
    harness.run_steps(2);
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(
        settings::load(&path).groups[0].linked,
        vec![Linkable::Level]
    );
    harness
        .get_by_label(&texts::link_label(linkable_label(Linkable::Level)))
        .click();
    harness.run_steps(2);
    assert!(settings::load(&path).groups[0].linked.is_empty());
}

/// The group strip's Details open the groups window on that group.
#[test]
fn the_group_strips_details_button_opens_the_groups_window_on_its_group() {
    let (_kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    harness
        .get_by_label(&texts::group_details(GROUP_NAME))
        .click();
    wait_for_label(&mut harness, texts::SHOW_GROUP_STRIP.get());
    assert_eq!(
        harness.get_by_role(Role::TextInput).value().as_deref(),
        Some(GROUP_NAME)
    );
}

/// With words and symbols (the default) the group strip's links stay low, so its fader starts on
/// the desk's line: two stood their symbol above the word, the strip grew and every fader of the
/// desk moved down. "Auto-Standby" fits on one line; a longer link breaks after its hyphen, its
/// symbol beside both lines.
#[test]
fn the_group_strips_links_keep_the_faders_line() {
    let (_kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    harness.run_steps(4);
    let height = |linkable| {
        let label = texts::link_label(linkable_label(linkable));
        harness
            .get_by_role_and_label(Role::CheckBox, &label)
            .rect()
            .height()
    };
    let one_line = height(Linkable::Level);
    assert_eq!(height(Linkable::Mute), one_line);
    assert_eq!(height(Linkable::Standby), one_line, "Auto-Standby");
    let input = height(Linkable::Input);
    assert!(input < 2.0 * one_line, "Eingangs-Interface: {input} pt");
}

/// As on a mixing desk the faders start on one line, the group's and the master's too, though
/// those strips have fewer controls above their fader.
#[test]
fn every_fader_of_the_desk_starts_on_one_line() {
    let (_kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    harness.run_steps(4);
    let top = |label: &str| {
        harness
            .query_all_by_role_and_label(Role::Slider, label)
            .map(|node| node.rect().top())
            .collect::<Vec<f32>>()
    };
    let mut tops = top(texts::LEVEL.get());
    assert_eq!(tops.len(), 2, "both speakers' faders");
    tops.extend(top(&texts::group_level(GROUP_NAME)));
    tops.extend(top(texts::MASTER_LEVEL.get()));
    assert_eq!(tops.len(), 4);
    for other in &tops {
        assert!((other - tops[0]).abs() < 0.5, "{tops:?}");
    }
}

/// The group's and the master's level look like the speakers': the number, its unit below. In
/// the narrow strips "100,0 dB SPL" once broke after "dB" instead.
#[test]
fn every_level_readout_has_the_same_shape() {
    let (_kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    harness.run_steps(4);
    let heights: Vec<f32> = harness
        .query_all_by_label(&readout(100.0))
        .map(|node| node.rect().height())
        .collect();
    assert_eq!(heights.len(), 4, "two speakers, the group and the master");
    for height in &heights {
        assert_eq!(*height, heights[0], "{heights:?}");
    }
}

/// Every level stands right under its own fader, the speakers' too: it used to stand under the
/// meters, a block away from the fader it belongs to.
#[test]
fn every_level_stands_right_under_its_fader() {
    let (_kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    harness.run_steps(4);
    let faders: Vec<egui::Rect> = [
        texts::LEVEL.get().to_owned(),
        texts::group_level(GROUP_NAME),
    ]
    .iter()
    .flat_map(|label| {
        harness
            .query_all_by_role_and_label(Role::Slider, label)
            .map(|node| node.rect())
            .collect::<Vec<_>>()
    })
    .collect();
    let readouts: Vec<egui::Rect> = harness
        .query_all_by_label(&readout(100.0))
        .map(|node| node.rect())
        .collect();
    for fader in &faders {
        let below = readouts.iter().find(|readout| {
            readout.left() <= fader.center().x && fader.center().x <= readout.right()
        });
        let below = below.unwrap_or_else(|| panic!("no level under the fader at {fader:?}"));
        assert!(below.top() - fader.bottom() < 12.0, "{fader:?} {below:?}");
    }
}

/// "100.0" under a fader is a digit wider than "99.5": the meters beside it moved, and a window
/// fitted to its strips changed its width while the fader was dragged.
#[test]
fn the_meters_stay_in_place_when_the_level_reaches_three_digits() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let mut meters_at = |level: f64| {
        simulator.set_value(paths::OUTPUT_LEVEL, json!(level));
        wait_for_level(&mut harness, level);
        harness.run_steps(4);
        harness
            .query_all_by_role(Role::ProgressIndicator)
            .map(|meter| meter.rect().left())
            .collect::<Vec<_>>()
    };
    let two_digits = meters_at(99.5);
    assert!(!two_digits.is_empty());
    assert_eq!(meters_at(9.5), two_digits);
    assert_eq!(meters_at(100.0), two_digits);
}

/// A change in the groups window counts at once; deleting asks first.
#[test]
fn the_groups_window_renames_and_deletes() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_groups(&mut harness);
    harness.get_by_role(Role::TextInput).click();
    harness.run_steps(1);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.get_by_role(Role::TextInput).type_text("Hinten");
    harness.run_steps(2);
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(settings::load(&path).groups[0].name, "Hinten");
    harness
        .get_by_role_and_label(Role::Button, texts::DELETE_GROUP.get())
        .click();
    harness.run_steps(2);
    // A group, its members and its links go at once: the window asks first.
    harness.get_by_label(&texts::delete_question("Hinten"));
    assert_eq!(settings::load(&path).groups.len(), 1);
    harness
        .get_by_role_and_label(Role::Button, texts::DELETE_GROUP.get())
        .click();
    harness.run_steps(2);
    assert!(settings::load(&path).groups.is_empty());
}

/// A speaker of another group says so when pointed at in the groups window; one of the group
/// shown does not.
#[test]
fn the_groups_window_names_the_other_group_of_a_speaker() {
    let group = |name: &str, member: &str| GroupSettings {
        name: name.to_owned(),
        color: 0,
        color_choice: ColorChoice::Default,
        members: vec![member.to_owned()],
        linked: Vec::new(),
        strip: GroupStrip::Shown,
    };
    let (_kh120, _kh750, _directory, mut harness) =
        two_speakers(vec![group("Vorne", KH120_ID), group("Hinten", KH750_ID)]);
    open_groups(&mut harness);
    harness
        .get_by_role_and_label(Role::CheckBox, KH750_DEVICE_NAME)
        .hover();
    wait_for_label(&mut harness, &texts::in_other_group("Hinten"));
    harness
        .get_by_role_and_label(Role::CheckBox, KH120_DEVICE_NAME)
        .hover();
    harness.run_steps(4);
    assert!(harness
        .query_by_label(&texts::in_other_group("Vorne"))
        .is_none());
}

/// A right click on the group strip offers to delete it; the groups window asks once more.
#[test]
fn a_right_click_on_the_group_strip_deletes_the_group() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    harness.get_by_label(GROUP_NAME).click_secondary();
    harness.run_steps(2);
    harness.get_by_label(texts::DELETE_GROUP_MENU.get()).click();
    harness.run_steps(2);
    harness.get_by_label(&texts::delete_question(GROUP_NAME));
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(settings::load(&path).groups.len(), 1);
    harness
        .get_by_role_and_label(Role::Button, texts::DELETE_GROUP.get())
        .click();
    harness.run_steps(2);
    assert!(settings::load(&path).groups.is_empty());
}

/// A group strip switched off in the groups window leaves the desk; the window stays in reach
/// from a member strip's name, and switches the strip back on.
#[test]
fn a_group_strip_switched_off_leaves_its_settings_in_reach() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    harness
        .get_by_label(&texts::group_details(GROUP_NAME))
        .click();
    wait_for_label(&mut harness, texts::SHOW_GROUP_STRIP.get());
    harness.get_by_label(texts::SHOW_GROUP_STRIP.get()).click();
    harness.run_steps(2);
    close_window(&mut harness);
    assert!(harness
        .query_by_label(&texts::group_details(GROUP_NAME))
        .is_none());
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(settings::load(&path).groups[0].strip, GroupStrip::Hidden);
    harness.get_by_label(KH120_DEVICE_NAME).click_secondary();
    harness.run_steps(2);
    harness.get_by_label(&texts::edit_group(GROUP_NAME)).click();
    wait_for_label(&mut harness, texts::SHOW_GROUP_STRIP.get());
    harness.get_by_label(texts::SHOW_GROUP_STRIP.get()).click();
    harness.run_steps(2);
    close_window(&mut harness);
    harness.get_by_label(&texts::group_details(GROUP_NAME));
    assert_eq!(settings::load(&path).groups[0].strip, GroupStrip::Shown);
}

/// An emptied name field is no name: once the field is left, the group has the one it had.
#[test]
fn a_group_name_cleared_stays_the_old_one() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_groups(&mut harness);
    harness.get_by_role(Role::TextInput).click();
    harness.run_steps(1);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.key_press(egui::Key::Backspace);
    harness.run_steps(1);
    harness.key_press(egui::Key::Tab);
    harness.run_steps(2);
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(settings::load(&path).groups[0].name, GROUP_NAME);
    assert_eq!(
        harness.get_by_role(Role::TextInput).value().as_deref(),
        Some(GROUP_NAME)
    );
}

/// When the settings cannot be written (the folder went read only), the toolbar says so.
#[test]
fn a_failed_save_is_told_in_the_toolbar() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    let path = directory.path().join(SETTINGS_FILE);
    // A folder where the file should be: the atomic rename onto it fails.
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("keep"), "").unwrap();
    open_groups(&mut harness);
    harness.get_by_label(texts::SHOW_GROUP_STRIP.get()).click();
    harness.run_steps(2);
    harness.get_by_label_contains(texts::SETTINGS_NOT_SAVED.get());
}

#[test]
fn a_group_added_in_the_window_takes_a_speaker_in_its_panel() {
    let (simulator, directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    open_groups(&mut harness);
    harness.get_by_label(texts::NO_GROUPS.get());
    harness.get_by_label(texts::ADD_GROUP.get()).click();
    harness.run_steps(2);
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(settings::load(&path).groups.len(), 1);
    close_window(&mut harness);
    open_panel_on(&mut harness, KH120_DEVICE_NAME, PanelTab::Group);
    harness
        .get_by_role_and_label(Role::ComboBox, texts::GROUP.get())
        .click();
    harness.run_steps(2);
    let name = settings::load(&path).groups[0].name.clone();
    harness.get_all_by_label(&name).last().unwrap().click();
    harness.run_steps(2);
    let saved = settings::load(&path);
    assert_eq!(saved.groups[0].members.len(), 1, "{:?}", saved.groups);
    drop(simulator);
}

#[test]
fn dragging_a_strip_onto_another_puts_it_in_front_and_saves_the_order() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    let handles: Vec<egui::Rect> = harness
        .query_all_by_label(texts::MOVE_STRIP.get())
        .map(|node| node.rect())
        .collect();
    assert_eq!(handles.len(), 2);
    let (first, second) = (handles[0], handles[1]);
    harness.drag_at(second.center());
    for frame in 1..=6 {
        let progress = frame as f32 / 6.0;
        harness.hover_at(second.center() + (first.center() - second.center()) * progress);
        harness.step();
    }
    harness.drop_at(first.center());
    harness.run_steps(2);
    let saved = settings::load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(saved.order, vec![KH750_ID.to_owned(), KH120_ID.to_owned()]);
}

#[test]
fn a_strip_can_be_dragged_behind_the_last_one_and_the_others_make_room_meanwhile() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    let handle = harness
        .get_all_by_label(texts::MOVE_STRIP.get())
        .next()
        .unwrap()
        .rect();
    let group_strip = harness
        .get_by_role_and_label(Role::Slider, &texts::group_level(GROUP_NAME))
        .rect();
    // Past the last member, over the group strip: no strip to drop "in front of" there.
    let target = egui::pos2(group_strip.center().x, handle.center().y);
    harness.drag_at(handle.center());
    for frame in 1..=6 {
        let progress = frame as f32 / 6.0;
        harness.hover_at(handle.center() + (target - handle.center()) * progress);
        harness.step();
    }
    let x_of = |harness: &Harness<'static, NeumannApp>, name: &str| {
        harness.get_by_label(name).rect().center().x
    };
    assert!(
        x_of(&harness, KH750_DEVICE_NAME) < x_of(&harness, KH120_DEVICE_NAME),
        "the other strip moves aside while dragging"
    );
    harness.drop_at(target);
    harness.run_steps(2);
    let saved = settings::load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(saved.order, vec![KH750_ID.to_owned(), KH120_ID.to_owned()]);
}

#[test]
fn escape_while_dragging_keeps_the_order() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    let handles: Vec<egui::Rect> = harness
        .query_all_by_label(texts::MOVE_STRIP.get())
        .map(|node| node.rect())
        .collect();
    let (first, second) = (handles[0], handles[1]);
    harness.drag_at(second.center());
    for frame in 1..=6 {
        let progress = frame as f32 / 6.0;
        harness.hover_at(second.center() + (first.center() - second.center()) * progress);
        harness.step();
    }
    harness.key_press(egui::Key::Escape);
    harness.drop_at(first.center());
    harness.run_steps(2);
    let saved = settings::load(&directory.path().join(SETTINGS_FILE));
    assert!(saved.order.is_empty(), "{:?}", saved.order);
}

#[test]
fn order_and_group_saved_by_address_follow_the_speaker_once_it_connects() {
    let kh120 = Simulator::start(SimulatedModel::Kh120Ii);
    let kh750 = Simulator::start(SimulatedModel::Kh750);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    // Added by address and never connected yet: no serial is known.
    let address_id =
        |simulator: &Simulator| format!("address:[::1]:{}", simulator.address().port());
    let settings = Settings {
        manual: vec![manual_for(&kh120), manual_for(&kh750)],
        groups: vec![GroupSettings {
            name: GROUP_NAME.to_owned(),
            color: 0,
            color_choice: ColorChoice::Default,
            members: vec![address_id(&kh120)],
            linked: Vec::new(),
            strip: GroupStrip::Shown,
        }],
        order: vec![address_id(&kh750), address_id(&kh120)],
        ..Settings::default()
    };
    settings::save(&settings, &path).unwrap();
    let mut harness = harness(path.clone(), Vec::new());
    harness.set_size(TWO_STRIP_WINDOW.into());
    wait_until(&mut harness, "both strips connected", |harness| {
        readouts(harness) == 2
    });
    harness.run_steps(2);
    let saved = settings::load(&path);
    assert_eq!(saved.order, vec![KH750_ID.to_owned(), KH120_ID.to_owned()]);
    assert_eq!(saved.groups[0].members, vec![KH120_ID.to_owned()]);
}

#[test]
fn removing_a_speaker_also_forgets_its_group() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_panel(&mut harness, KH120_DEVICE_NAME);
    scroll_to_and_click(&mut harness, texts::REMOVE.get());
    wait_for_label(&mut harness, texts::REMOVE_TITLE.get());
    harness
        .query_all_by_label(texts::REMOVE.get())
        .last()
        .expect("the dialog's button")
        .click();
    harness.run_steps(2);
    let saved = settings::load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(saved.groups[0].members, vec![KH750_ID.to_owned()]);
}

#[test]
fn group_mute_leaves_an_unreachable_member_alone() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    kh750.stop();
    wait_for_label(&mut harness, texts::UNREACHABLE.get());
    harness.get_by_label(&texts::group_mute(GROUP_NAME)).click();
    wait_until(&mut harness, "the reachable member's mute", |_| {
        !sets(&kh120, MUTE_POINTER).is_empty()
    });
    harness.run_steps(2);
    harness.get_by_label(texts::UNREACHABLE.get());
}

#[test]
fn a_new_group_never_repeats_the_name_or_colour_of_another() {
    let (_simulator, directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let path = directory.path().join(SETTINGS_FILE);
    open_groups(&mut harness);
    for _ in 0..2 {
        harness.get_by_label(texts::ADD_GROUP.get()).click();
        harness.run_steps(2);
    }
    // The new one is chosen: delete it, then add another.
    harness
        .get_by_role_and_label(Role::Button, texts::DELETE_GROUP.get())
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::DELETE_GROUP.get())
        .click();
    harness.run_steps(2);
    harness.get_by_label(texts::ADD_GROUP.get()).click();
    harness.run_steps(2);
    let groups = settings::load(&path).groups;
    assert_eq!(groups.len(), 2);
    assert_ne!(groups[0].name, groups[1].name);
    assert_ne!(groups[0].color, groups[1].color);
}

/// The member that may not write the setting keeps its own message: a refusal of a write it
/// never asked for stood on its strip.
#[test]
fn a_linked_setting_skips_a_model_that_may_not_write_it() {
    // The KH 750's auto standby follows its rear switch and refuses writes.
    let (kh120, kh750, _directory, mut harness) = grouped(vec![Linkable::Standby]);
    open_panel_on(&mut harness, KH120_DEVICE_NAME, PanelTab::Standby);
    harness
        .get_by_role_and_label(Role::CheckBox, "Auto-Standby")
        .click();
    wait_until(&mut harness, "the KH 120 II standby set", |_| {
        !sets(&kh120, &pointer(paths::STANDBY_ENABLED)).is_empty()
    });
    harness.run_steps(5);
    barrier(&kh750);
    assert!(sets(&kh750, &pointer(paths::STANDBY_ENABLED)).is_empty());
    let refusal = texts::describe_refusal(&Refusal::NotWritable);
    assert!(harness.query_by_label_contains(&refusal).is_none());
}

#[test]
fn a_linked_level_reaches_the_other_member_as_it_is() {
    let (kh120, kh750, _directory, mut harness) = grouped(vec![Linkable::Level]);
    let start = harness
        .query_all_by_role_and_label(Role::Slider, texts::LEVEL.get())
        .next()
        .unwrap()
        .rect()
        .center();
    harness.drag_at(start);
    for frame in 1..=4 {
        harness.hover_at(start + egui::vec2(0.0, 5.0 * frame as f32));
        harness.step();
    }
    harness.drop_at(start + egui::vec2(0.0, 20.0));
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
fn copy_to_group_sends_the_members_value_to_the_others() {
    let (kh120, kh750, _directory, mut harness) = grouped(vec![Linkable::Level]);
    kh120.set_value(paths::OUTPUT_LEVEL, serde_json::json!(90.0));
    wait_for_level(&mut harness, 90.0);
    open_panel_on(&mut harness, KH120_DEVICE_NAME, PanelTab::Group);
    let copy = texts::copy_to_group(linkable_label(Linkable::Level));
    harness.get_by_label(&copy).click();
    wait_until(&mut harness, "the copied level", |_| {
        !sets(&kh750, &pointer(paths::OUTPUT_LEVEL)).is_empty()
    });
    assert_eq!(
        sets(&kh750, &pointer(paths::OUTPUT_LEVEL)),
        vec![serde_json::json!(90.0)]
    );
    // Anything sent to the member copied from has arrived before "nothing" is asserted.
    barrier(&kh120);
    assert!(sets(&kh120, &pointer(paths::OUTPUT_LEVEL)).is_empty());
}

#[test]
fn ungrouped_strips_can_be_reordered_too() {
    let (_kh120, _kh750, directory, mut harness) = two_speakers(Vec::new());
    let path = directory.path().join(SETTINGS_FILE);
    let handles: Vec<egui::Rect> = harness
        .query_all_by_label(texts::MOVE_STRIP.get())
        .map(|node| node.rect())
        .collect();
    let (left, right) = (handles[0], handles[1]);
    let target = egui::pos2(right.right() + 200.0, left.center().y);
    harness.drag_at(left.center());
    for frame in 1..=6 {
        let progress = frame as f32 / 6.0;
        harness.hover_at(left.center() + (target - left.center()) * progress);
        harness.step();
    }
    harness.drop_at(target);
    harness.run_steps(2);
    assert_eq!(
        settings::load(&path).order,
        vec![KH750_ID.to_owned(), KH120_ID.to_owned()]
    );
}

/// A write still on its way is what the member will hold: the group gets that, not the value
/// the member reported before it.
#[test]
fn copy_to_group_right_after_a_change_sends_the_new_value() {
    let (kh120, kh750, _directory, mut harness) = grouped(vec![Linkable::Mute]);
    open_panel_on(&mut harness, KH120_DEVICE_NAME, PanelTab::Outputs);
    // Under the client's answer timeout, so the write stays unconfirmed without a disconnect.
    kh120.set_reply_delay(UNCONFIRMED_WRITE_DELAY);
    harness
        .get_by_role_and_label(Role::CheckBox, texts::MUTE.get())
        .click();
    wait_until(&mut harness, "the member's mute sent", |_| {
        !sets(&kh120, MUTE_POINTER).is_empty()
    });
    show_tab(&mut harness, PanelTab::Group);
    let copy = texts::copy_to_group(linkable_label(Linkable::Mute));
    harness.get_by_label(&copy).click();
    harness.run_steps(5);
    barrier(&kh750);
    // The link already sent the change; the copy must not follow it with the old value.
    let sent = sets(&kh750, MUTE_POINTER);
    assert!(
        !sent.is_empty() && sent.iter().all(|mute| *mute == Value::Bool(true)),
        "{sent:?}"
    );
}

/// Presets are listed with their model: one of the same name for another model is its own.
#[test]
fn a_settings_preset_of_another_model_keeps_its_name() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    for name in [KH120_DEVICE_NAME, KH750_DEVICE_NAME] {
        open_panel(&mut harness, name);
        scroll_to_and_click(&mut harness, texts::SAVE_PRESET.get());
        harness.run_steps(3);
        let field = || texts::PRESET_NAME.get();
        harness
            .get_by_role_and_label(Role::TextInput, field())
            .click();
        harness.run_steps(1);
        harness
            .get_by_role_and_label(Role::TextInput, field())
            .type_text("Studio");
        harness.run_steps(1);
        harness.get_by_label(texts::SAVE.get()).click();
        harness.run_steps(3);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
    }
    let presets = settings::load(&directory.path().join(SETTINGS_FILE)).presets;
    let models: Vec<&str> = presets
        .iter()
        .map(|preset| preset.product.as_str())
        .collect();
    assert_eq!(models, vec![KH120_PRODUCT, KH750_PRODUCT]);
}

/// "None" in the groups window takes the colour off the group's strips, saved at once.
#[test]
fn a_group_colour_switched_off_is_saved() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_groups(&mut harness);
    harness.get_by_label(texts::COLOR_OFF.get()).click();
    harness.run_steps(2);
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(
        settings::load(&path).groups[0].color_choice,
        ColorChoice::Off
    );
}

/// A speaker's own colour is kept by its identity; back to "As the group" it is forgotten.
#[test]
fn a_speaker_colour_is_kept_until_it_follows_the_group_again() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_panel(&mut harness, KH120_DEVICE_NAME);
    harness.get_by_label(texts::COLOR_OFF.get()).click();
    harness.run_steps(2);
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(
        settings::load(&path).strip_colors.get(KH120_ID),
        Some(&ColorChoice::Off)
    );
    harness.get_by_label(texts::COLOR_LIKE_GROUP.get()).click();
    harness.run_steps(2);
    assert!(settings::load(&path).strip_colors.is_empty());
}

/// The groups window lists the speakers: the ones checked are the chosen group's members.
#[test]
fn a_new_group_takes_the_speakers_checked_in_the_window() {
    let (_kh120, _kh750, directory, mut harness) = two_speakers(Vec::new());
    open_groups(&mut harness);
    harness.get_by_label(texts::ADD_GROUP.get()).click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::CheckBox, KH120_DEVICE_NAME)
        .click();
    harness.run_steps(2);
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(
        settings::load(&path).groups[0].members,
        vec![KH120_ID.to_owned()]
    );
}

/// Checking a speaker of another group moves it: a speaker is in one group at most.
#[test]
fn a_speaker_checked_for_another_group_moves_there() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_groups(&mut harness);
    harness.get_by_label(texts::ADD_GROUP.get()).click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::CheckBox, KH750_DEVICE_NAME)
        .click();
    harness.run_steps(2);
    let groups = settings::load(&directory.path().join(SETTINGS_FILE)).groups;
    assert_eq!(groups[0].members, vec![KH120_ID.to_owned()]);
    assert_eq!(groups[1].members, vec![KH750_ID.to_owned()]);
}

/// The speaker's panel has a tab of its own for its group: the group's settings change there.
#[test]
fn the_panels_group_tab_edits_the_speakers_group() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_panel(&mut harness, KH120_DEVICE_NAME);
    assert!(harness
        .query_by_role_and_label(Role::ComboBox, texts::GROUP.get())
        .is_none());
    show_tab(&mut harness, PanelTab::Group);
    harness.get_by_label(texts::SHOW_GROUP_STRIP.get()).click();
    harness.run_steps(2);
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(settings::load(&path).groups[0].strip, GroupStrip::Hidden);
    harness.get_by_label(texts::MANAGE_GROUPS.get()).click();
    wait_for_label(&mut harness, texts::ADD_GROUP.get());
}

/// A preset loaded on one member writes a linked setting to the others too, as every other
/// write of one speaker does: the partner kept its old level.
/// Long enough that the member's write comes after the partner's.
const REPLY_DELAY_MS: u64 = 300;

#[test]
fn a_preset_loaded_on_a_member_reaches_its_linked_partners() {
    let (kh120, kh750, _directory, mut harness) = grouped(vec![Linkable::Level]);
    open_panel(&mut harness, KH120_DEVICE_NAME);
    scroll_to_and_click(&mut harness, texts::SAVE_PRESET.get());
    harness.run_steps(3);
    let field = || texts::PRESET_NAME.get();
    harness
        .get_by_role_and_label(Role::TextInput, field())
        .click();
    harness.run_steps(1);
    harness
        .get_by_role_and_label(Role::TextInput, field())
        .type_text("Pair");
    harness.run_steps(1);
    harness.get_by_label(texts::SAVE.get()).click();
    harness.run_steps(3);
    kh120.set_value(paths::OUTPUT_LEVEL, serde_json::json!(70.0));
    kh750.set_value(paths::OUTPUT_LEVEL, serde_json::json!(70.0));
    wait_until(&mut harness, "both at 70", |harness| {
        harness.query_all_by_label(&readout(70.0)).count() >= 2
    });
    scroll_to_and_click(&mut harness, texts::LOAD_PRESET.get());
    harness.run_steps(3);
    harness
        .get_by_label(&texts::preset_entry("Pair", KH120_PRODUCT))
        .click();
    harness.run_steps(6);
    // The two speakers are written over their own connections, in no fixed order: with the
    // member answering slowly its write can land after the partner's, which the test once took
    // for a missing write.
    kh120.set_reply_delay(Duration::from_millis(REPLY_DELAY_MS));
    harness.get_by_label(texts::WRITE_PRESET.get()).click();
    wait_until(&mut harness, "both levels written", |_| {
        level_sets(&kh120) == [100.0] && level_sets(&kh750) == [100.0]
    });
}

/// The strip colour stood on one row, with an own colour about 520 points wide; the groups
/// window may be 420 narrow and cut off the end of it.
#[test]
fn the_strip_colour_row_wraps_in_a_narrow_groups_window() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let group = GroupSettings {
        name: GROUP_NAME.to_owned(),
        color: 0,
        color_choice: ColorChoice::Own(OWN_COLOUR.to_owned()),
        members: Vec::new(),
        linked: Vec::new(),
        strip: GroupStrip::Shown,
    };
    let narrow = settings::WindowGeometry {
        x: 16.0,
        y: 16.0,
        width: GROUPS_WINDOW_MIN_SIZE[0],
        height: GROUPS_WINDOW_MIN_SIZE[1],
        maximized: false,
    };
    let mut saved = Settings {
        groups: vec![group],
        ..Settings::default()
    };
    saved.windows.insert("groups".to_owned(), narrow);
    settings::save(&saved, &path).unwrap();
    let mut harness = harness(path, Vec::new());
    open_groups(&mut harness);
    let window = harness.get_by_role(Role::Window).rect();
    let right_edge = window.left() + GROUPS_WINDOW_MIN_SIZE[0];
    // The test's window grows to what it holds; the system's window keeps its size and cuts.
    let swatch = harness.get_by_role(Role::ColorWell).rect();
    assert!(swatch.right() <= right_edge, "{swatch:?} past {right_edge}");
}

/// Any colour, as an own choice stores it.
const OWN_COLOUR: &str = "#3080ff";

/// Types `code` into the hex field of the open colour picker.
fn type_hex(harness: &mut Harness<'static, NeumannApp>, code: &str) {
    harness.get_by_label(texts::HEX_CODE.get()).click();
    harness.run_steps(1);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.get_by_label(texts::HEX_CODE.get()).type_text(code);
    harness.run_steps(2);
}

/// Opens the colour wheel of the strip colour shown, after choosing an own colour.
fn open_own_strip_colour(harness: &mut Harness<'static, NeumannApp>) {
    harness.get_by_label(texts::COLOR_OWN.get()).click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::ColorWell, texts::STRIP_COLOR.get())
        .click();
    harness.run_steps(2);
}

/// An own strip colour is chosen on the colour wheel, as the colours in the settings are.
#[test]
fn an_own_group_colour_is_chosen_on_the_colour_wheel() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_groups(&mut harness);
    open_own_strip_colour(&mut harness);
    type_hex(&mut harness, "#123456");
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(
        settings::load(&path).groups[0].color_choice,
        ColorChoice::Own("#123456".to_owned())
    );
}

#[test]
fn an_own_speaker_colour_is_chosen_on_the_colour_wheel() {
    let (_kh120, _kh750, directory, mut harness) = grouped(Vec::new());
    open_panel(&mut harness, KH120_DEVICE_NAME);
    open_own_strip_colour(&mut harness);
    type_hex(&mut harness, "#123456");
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(
        settings::load(&path).strip_colors.get(KH120_ID),
        Some(&ColorChoice::Own("#123456".to_owned()))
    );
}
