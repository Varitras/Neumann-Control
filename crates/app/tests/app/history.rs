//! Every write lands in the session's history as one entry per user action, and each entry can
//! be taken back: the values before are written again, through the same rules as any write.

use crate::support::*;
use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::history::{is_open, Entry};
use neumann_control_app::paths;
use neumann_control_app::texts;
use neumann_control_core::settings::SettingsPreset;
use neumann_control_core::simulator::SimulatedModel;
use serde_json::{json, Value};

fn entries(harness: &Harness<'static, NeumannApp>) -> Vec<Entry> {
    harness.state().history().entries().cloned().collect()
}

fn drag_fader_down(harness: &mut Harness<'static, NeumannApp>) {
    let start = harness
        .get_by_role_and_label(Role::Slider, texts::LEVEL.get())
        .rect()
        .center();
    harness.drag_at(start);
    for frame in 1..=4 {
        harness.hover_at(start + egui::vec2(0.0, 5.0 * frame as f32));
        harness.step();
    }
    harness.drop_at(start + egui::vec2(0.0, 20.0));
    harness.run_steps(3);
}

fn take_back(harness: &mut Harness<'static, NeumannApp>, id: u64) {
    harness.state_mut().request_take_back(id);
    harness.run_steps(3);
}

#[test]
fn a_fader_drag_is_one_history_entry() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(90.0));
    wait_for_level(&mut harness, 90.0);
    drag_fader_down(&mut harness);
    wait_until(&mut harness, "the level write", |_| {
        !level_sets(&simulator).is_empty()
    });
    let entries = entries(&harness);
    assert_eq!(entries.len(), 1, "{entries:?}");
    let change = &entries[0].changes[0];
    assert_eq!(entries[0].changes.len(), 1);
    assert_eq!(change.path.to_string(), paths::OUTPUT_LEVEL);
    assert_eq!(change.before.as_ref().and_then(Value::as_f64), Some(90.0));
    assert_eq!(change.after.as_f64(), Some(level_sets(&simulator)[0]));
}

#[test]
fn a_group_mute_is_one_entry_with_every_sent_member() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    harness.get_by_label(&texts::group_mute(GROUP_NAME)).click();
    wait_until(&mut harness, "group mute", |_| {
        !sets(&kh120, MUTE_POINTER).is_empty() && !sets(&kh750, MUTE_POINTER).is_empty()
    });
    let entries = entries(&harness);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].changes.len(), 2);
}

#[test]
fn a_group_mute_leaves_an_unreachable_member_out_of_the_entry() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    kh750.stop();
    wait_for_label(&mut harness, texts::UNREACHABLE.get());
    harness.get_by_label(&texts::group_mute(GROUP_NAME)).click();
    wait_until(&mut harness, "the reachable member's mute", |_| {
        !sets(&kh120, MUTE_POINTER).is_empty()
    });
    let entries = entries(&harness);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].changes.len(), 1);
}

#[test]
fn identify_is_not_recorded() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::IDENTIFY.get()).click();
    wait_until(&mut harness, "the identify write", |_| {
        !sets(&simulator, "/device/identification/visual").is_empty()
    });
    harness.run_steps(2);
    assert!(entries(&harness).is_empty());
}

#[test]
fn taking_back_writes_the_value_before() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::MUTE.get()).click();
    wait_until(&mut harness, "mute", |_| {
        sets(&simulator, MUTE_POINTER) == [json!(true)]
    });
    let id = entries(&harness)[0].id;
    take_back(&mut harness, id);
    wait_until(&mut harness, "unmute", |_| {
        sets(&simulator, MUTE_POINTER) == [json!(true), json!(false)]
    });
    let entries = entries(&harness);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].takes_back, Some(id));
    assert!(entries[1].changes[0].taken_back);
}

/// A take-back the speaker refuses (the rear switch went to LOCAL) did not happen: the entry
/// stays open, so it can be taken back once the speaker accepts writes again.
#[test]
fn a_refused_take_back_leaves_the_entry_open() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::MUTE.get()).click();
    wait_until(&mut harness, "mute", |_| {
        sets(&simulator, MUTE_POINTER) == [json!(true)]
    });
    let id = entries(&harness)[0].id;
    simulator.set_value("ui/control_mode", json!("LOCAL"));
    take_back(&mut harness, id);
    wait_until(&mut harness, "the unmute sent", |_| {
        sets(&simulator, MUTE_POINTER).len() == 2
    });
    // Later polls answered means the refusal of the unmute reached the window too.
    barrier(&simulator);
    harness.run_steps(3);
    let original = harness.state().history().entry(id).unwrap().clone();
    assert!(is_open(&original.changes[0]), "{original:?}");
    // The refused take-back did not happen either: Ctrl+Z goes to the original again.
    assert_eq!(harness.state().history().newest_open(), Some(id));
    assert!(entries(&harness)[0].changes[0].refused);
}

/// A loaded preset is one entry with a change per setting; its unreachable speaker is named
/// once in the notice, not once per setting.
#[test]
fn a_speaker_left_out_of_a_take_back_is_named_once() {
    let evening = SettingsPreset {
        name: "Evening".to_owned(),
        product: KH120_PRODUCT.to_owned(),
        values: [
            (paths::OUTPUT_LEVEL.to_owned(), json!(90.0)),
            ("audio/out/delay".to_owned(), json!(10)),
        ]
        .into(),
    };
    let (simulator, _directory, mut harness) =
        connected_speaker_with_presets(SimulatedModel::Kh120Ii, vec![evening]);
    open_stored_preset(
        &mut harness,
        device_name(SimulatedModel::Kh120Ii),
        "Evening",
        KH120_PRODUCT,
    );
    harness.get_by_label(texts::WRITE_PRESET.get()).click();
    wait_until(&mut harness, "the preset written", |_| {
        level_sets(&simulator) == [90.0]
    });
    writes_answered(&mut harness, &simulator);
    let id = entries(&harness)[0].id;
    assert_eq!(entries(&harness)[0].changes.len(), 2);
    simulator.stop();
    wait_for_label(&mut harness, texts::UNREACHABLE.get());
    take_back(&mut harness, id);
    let notice = harness
        .state()
        .take_back_notice()
        .expect("a notice")
        .clone();
    assert_eq!(notice.skipped, vec![device_name(SimulatedModel::Kh120Ii)]);
}

#[test]
fn a_take_back_is_itself_an_entry_that_can_be_taken_back() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::MUTE.get()).click();
    wait_until(&mut harness, "mute", |_| {
        !sets(&simulator, MUTE_POINTER).is_empty()
    });
    let first = entries(&harness)[0].id;
    take_back(&mut harness, first);
    wait_until(&mut harness, "unmute", |_| {
        sets(&simulator, MUTE_POINTER).len() == 2
    });
    let newest = harness.state().history().newest_open();
    assert_eq!(newest, Some(entries(&harness)[0].id));
    take_back(&mut harness, newest.unwrap());
    wait_until(&mut harness, "mute again", |_| {
        sets(&simulator, MUTE_POINTER) == [json!(true), json!(false), json!(true)]
    });
}

/// Ctrl+Z waits while a "changed since" question waits for its answer: it would take back the
/// newest entry past the question.
#[test]
fn ctrl_z_waits_for_a_pending_question() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(90.0));
    wait_for_level(&mut harness, 90.0);
    drag_fader_down(&mut harness);
    wait_until(&mut harness, "the level write", |_| {
        !level_sets(&simulator).is_empty()
    });
    click_mute(&mut harness, &simulator, 1);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(70.0));
    wait_for_level(&mut harness, 70.0);
    let level = entries(&harness)
        .iter()
        .find(|entry| {
            entry.changes[0].path == neumann_control_app::paths::path(paths::OUTPUT_LEVEL)
        })
        .expect("the level entry")
        .id;
    take_back(&mut harness, level);
    assert_eq!(harness.state().take_back_question(), Some(level));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(5);
    barrier(&simulator);
    assert_eq!(sets(&simulator, MUTE_POINTER).len(), 1);
    assert_eq!(harness.state().take_back_question(), Some(level));
}

#[test]
fn a_changed_value_asks_before_taking_back() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(90.0));
    wait_for_level(&mut harness, 90.0);
    drag_fader_down(&mut harness);
    wait_until(&mut harness, "the level write", |_| {
        !level_sets(&simulator).is_empty()
    });
    // Someone else turns the speaker meanwhile.
    simulator.set_value(paths::OUTPUT_LEVEL, json!(70.0));
    wait_for_level(&mut harness, 70.0);
    let id = entries(&harness)[0].id;
    take_back(&mut harness, id);
    assert_eq!(harness.state().take_back_question(), Some(id));
    harness.state_mut().answer_take_back(false);
    harness.run_steps(3);
    barrier(&simulator);
    assert_eq!(level_sets(&simulator).len(), 1);
    assert_eq!(harness.state().take_back_question(), None);
    take_back(&mut harness, id);
    harness.state_mut().answer_take_back(true);
    wait_until(&mut harness, "the level written back", |_| {
        level_sets(&simulator).len() == 2
    });
    assert_eq!(level_sets(&simulator)[1], 90.0);
}

#[test]
fn an_unreachable_speaker_stays_open() {
    let (kh120, kh750, _directory, mut harness) = grouped(Vec::new());
    harness.get_by_label(&texts::group_mute(GROUP_NAME)).click();
    wait_until(&mut harness, "group mute", |_| {
        !sets(&kh120, MUTE_POINTER).is_empty() && !sets(&kh750, MUTE_POINTER).is_empty()
    });
    writes_answered(&mut harness, &kh750);
    kh750.stop();
    wait_for_label(&mut harness, texts::UNREACHABLE.get());
    let id = entries(&harness)[0].id;
    take_back(&mut harness, id);
    wait_until(&mut harness, "the reachable member unmuted", |_| {
        sets(&kh120, MUTE_POINTER).len() == 2
    });
    let original = harness.state().history().entry(id).unwrap().clone();
    let open: Vec<bool> = original.changes.iter().map(is_open).collect();
    assert_eq!(open.iter().filter(|open| **open).count(), 1, "{open:?}");
    assert!(harness.state().take_back_notice().is_some());
}

fn mute_label() -> String {
    let path = neumann_control_app::paths::path("audio/out/mute");
    let catalog = neumann_control_core::catalog::Catalog::embedded();
    let entry = neumann_control_app::paths::catalog_entry(catalog, &path).unwrap();
    entry
        .label(neumann_control_core::settings::Language::German)
        .to_owned()
}

fn mute_change(before: bool, after: bool) -> String {
    texts::history_change(
        device_name(SimulatedModel::Kh120Ii),
        &mute_label(),
        &texts::history_value(&json!(before), None),
        &texts::history_value(&json!(after), None),
    )
}

/// Long enough that the answer to a write is still on its way when the request has arrived.
const SLOW_ANSWER: std::time::Duration = std::time::Duration::from_millis(200);

fn click_mute(
    harness: &mut Harness<'static, NeumannApp>,
    simulator: &neumann_control_core::simulator::Simulator,
    count: usize,
) {
    harness.get_by_label(texts::MUTE.get()).click();
    wait_until(harness, "mute", |_| {
        sets(simulator, MUTE_POINTER).len() == count
    });
    writes_answered(harness, simulator);
}

#[test]
fn the_history_lists_the_newest_write_first() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    click_mute(&mut harness, &simulator, 1);
    wait_until(&mut harness, "the muted state", |_| {
        speaker_is_muted(&simulator)
    });
    click_mute(&mut harness, &simulator, 2);
    harness.get_by_label(texts::HISTORY.get()).click();
    wait_for_label(&mut harness, &mute_change(false, true));
    let older = harness.get_by_label(&mute_change(false, true)).rect().top();
    let newer = harness.get_by_label(&mute_change(true, false)).rect().top();
    assert!(newer < older, "newer {newer}, older {older}");
    assert_eq!(harness.query_all_by_label(texts::UNDO.get()).count(), 2);
    harness
        .query_all_by_label(texts::UNDO.get())
        .next()
        .unwrap()
        .click();
    wait_until(&mut harness, "the newest taken back", |_| {
        sets(&simulator, MUTE_POINTER).len() == 3
    });
}

fn speaker_is_muted(simulator: &neumann_control_core::simulator::Simulator) -> bool {
    simulator.value("audio/out/mute") == Some(json!(true))
}

#[test]
fn the_empty_history_says_so() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::HISTORY.get()).click();
    wait_for_label(&mut harness, texts::NO_HISTORY.get());
}

/// Ctrl+Z takes nothing back while the scan's list, the address dialog or the removal question
/// is open.
#[test]
fn ctrl_z_waits_for_the_address_dialog_and_the_removal_question() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    click_mute(&mut harness, &simulator, 1);
    harness.get_by_label(texts::SCAN.get()).click();
    wait_for_label(&mut harness, texts::SCAN_CHOICE_TITLE.get());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(5);
    barrier(&simulator);
    assert_eq!(sets(&simulator, MUTE_POINTER).len(), 1);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    harness.get_by_label(texts::ADD_ADDRESS.get()).click();
    wait_for_label(&mut harness, texts::ADD_ADDRESS_TITLE.get());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(5);
    barrier(&simulator);
    assert_eq!(sets(&simulator, MUTE_POINTER).len(), 1);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);

    open_panel(&mut harness, device_name(SimulatedModel::Kh120Ii));
    scroll_to_and_click(&mut harness, texts::REMOVE.get());
    wait_for_label(&mut harness, texts::REMOVE_TITLE.get());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(5);
    barrier(&simulator);
    assert_eq!(sets(&simulator, MUTE_POINTER).len(), 1);
}

#[test]
fn ctrl_z_takes_back_the_newest_write() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    click_mute(&mut harness, &simulator, 1);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_until(&mut harness, "unmute", |_| {
        sets(&simulator, MUTE_POINTER) == [json!(true), json!(false)]
    });
}

#[test]
fn a_take_back_before_the_speaker_confirmed_the_write_does_not_ask() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_reply_delay(UNCONFIRMED_WRITE_DELAY);
    harness.get_by_label(texts::MUTE.get()).click();
    wait_until(&mut harness, "mute", |_| {
        sets(&simulator, MUTE_POINTER) == [json!(true)]
    });
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(3);
    assert_eq!(harness.state().take_back_question(), None);
    let entries = entries(&harness);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].takes_back, Some(entries[1].id));
}

/// A button reached with Tab takes no keys: Ctrl+Z still takes back, as the other shortcuts
/// work then (keyboard and screen reader users move by Tab).
#[test]
fn ctrl_z_takes_back_while_a_button_has_the_focus() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    click_mute(&mut harness, &simulator, 1);
    harness.key_press(egui::Key::Tab);
    harness.run_steps(2);
    let focused = harness.ctx.memory(|memory| memory.focused().is_some());
    assert!(focused, "Tab gave a button the focus");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_until(&mut harness, "unmute", |_| {
        sets(&simulator, MUTE_POINTER) == [json!(true), json!(false)]
    });
}

/// A speaker added by address that first reported no usable serial gets its serial key later
/// (at a reconnect): its history goes with it, so Ctrl+Z still takes its write back.
#[test]
fn ctrl_z_takes_back_after_the_speaker_got_its_serial() {
    let (simulator, directory, mut harness) =
        connected_speaker_with(SimulatedModel::Kh120Ii, |simulator| {
            simulator.set_value("device/identity/serial", json!(7));
        });
    click_mute(&mut harness, &simulator, 1);
    simulator.set_value("device/identity/serial", json!("SIM0001234"));
    simulator.inject(neumann_control_core::simulator::Fault::CloseConnection);
    let settings = directory
        .path()
        .join(neumann_control_core::settings::SETTINGS_FILE);
    wait_until(&mut harness, "the serial kept", |_| {
        let stored = neumann_control_core::settings::load(&settings);
        stored
            .manual
            .iter()
            .any(|entry| entry.serial.as_deref() == Some("SIM0001234"))
    });
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_until(&mut harness, "unmute", |_| {
        sets(&simulator, MUTE_POINTER) == [json!(true), json!(false)]
    });
}

/// A speaker added by address gets its serial while its level is being typed: the strip stays
/// the same strip, so the typed text stays in the field.
#[test]
fn a_typed_value_stays_when_the_speaker_gets_its_serial() {
    let (simulator, directory, mut harness) =
        connected_speaker_with(SimulatedModel::Kh120Ii, |simulator| {
            simulator.set_value("device/identity/serial", json!(7));
        });
    let position = harness.get_by_label(&readout(100.0)).rect().center();
    double_click_at(&mut harness, position);
    harness.get_by_role(Role::TextInput).type_text("5");
    harness.run_steps(1);
    simulator.set_value("device/identity/serial", json!("SIM0001234"));
    simulator.inject(neumann_control_core::simulator::Fault::CloseConnection);
    let settings = directory
        .path()
        .join(neumann_control_core::settings::SETTINGS_FILE);
    wait_until(&mut harness, "the serial kept", |_| {
        let stored = neumann_control_core::settings::load(&settings);
        stored
            .manual
            .iter()
            .any(|entry| entry.serial.as_deref() == Some("SIM0001234"))
    });
    harness.run_steps(3);
    let field = harness.get_by_role(Role::TextInput);
    assert!(
        field.value().is_some_and(|text| text.ends_with('5')),
        "{:?}",
        field.value()
    );
}

#[test]
fn ctrl_z_in_a_text_field_does_not_take_back() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    click_mute(&mut harness, &simulator, 1);
    // Past the widened double-click allowance, so the mute click does not count as the first
    // click of the double click.
    let past_double_click = (TEST_DOUBLE_CLICK_SECONDS / FRAME_SECONDS) as usize + 4;
    harness.run_steps(past_double_click);
    let position = harness.get_by_label(&readout(100.0)).rect().center();
    double_click_at(&mut harness, position);
    harness.get_by_role(Role::TextInput);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(5);
    barrier(&simulator);
    assert_eq!(sets(&simulator, MUTE_POINTER).len(), 1);
}

/// Ctrl+Z with the history closed: what could not be taken back is still told, in the history
/// window it opens.
#[test]
fn ctrl_z_that_leaves_a_speaker_out_shows_the_notice() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    // A slow answer, as under load: the test must wait for it before the speaker goes away.
    simulator.set_reply_delay(SLOW_ANSWER);
    click_mute(&mut harness, &simulator, 1);
    simulator.stop();
    wait_for_label(&mut harness, texts::UNREACHABLE.get());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(3);
    let name = device_name(SimulatedModel::Kh120Ii).to_owned();
    harness.get_by_label(&texts::take_back_skipped(&[name]));
}

/// Cancel and Escape in the "changed since" question both leave the value as it is now.
#[test]
fn the_changed_since_question_cancels_by_button_and_escape() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(90.0));
    wait_for_level(&mut harness, 90.0);
    drag_fader_down(&mut harness);
    wait_until(&mut harness, "the level write", |_| {
        !level_sets(&simulator).is_empty()
    });
    simulator.set_value(paths::OUTPUT_LEVEL, json!(70.0));
    wait_for_level(&mut harness, 70.0);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_for_label(&mut harness, texts::REVERT.get());
    harness.get_by_label(texts::CANCEL.get()).click();
    harness.run_steps(3);
    assert!(harness.query_by_label(texts::REVERT.get()).is_none());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_for_label(&mut harness, texts::REVERT.get());
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(harness.query_by_label(texts::REVERT.get()).is_none());
    barrier(&simulator);
    assert_eq!(level_sets(&simulator).len(), 1);
}

#[test]
fn ctrl_z_on_a_changed_value_asks_and_reverts_on_confirm() {
    let (simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    simulator.set_value(paths::OUTPUT_LEVEL, json!(90.0));
    wait_for_level(&mut harness, 90.0);
    drag_fader_down(&mut harness);
    wait_until(&mut harness, "the level write", |_| {
        !level_sets(&simulator).is_empty()
    });
    simulator.set_value(paths::OUTPUT_LEVEL, json!(70.0));
    wait_for_level(&mut harness, 70.0);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_for_label(&mut harness, texts::REVERT.get());
    // The question names the setting and the value the speaker holds now.
    let now = texts::changed_now("", texts::LEVEL.get(), "70 dB SPL", "");
    assert!(harness.query_by_label_contains(&now).is_some(), "{now}");
    harness.get_by_label(texts::REVERT.get()).click();
    wait_until(&mut harness, "the level written back", |_| {
        level_sets(&simulator).len() == 2
    });
    assert_eq!(level_sets(&simulator)[1], 90.0);
}
