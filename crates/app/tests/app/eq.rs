//! The EQ window: one per speaker, a graph of every container and a table of the chosen one.
//! A band edit writes that band only, at the end of the gesture, and lands in the history.

use crate::support::*;
use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::eq::Leaf;
use neumann_control_app::eq_file;
use neumann_control_app::paths;
use neumann_control_app::texts;
use neumann_control_app::ui_kit::theme::Tokens;
use neumann_control_app::writes::Refusal;
use neumann_control_core::settings::CrossoverGuard;
use neumann_control_core::simulator::{Fault, SimulatedModel, Simulator};
use serde_json::{json, Value};

const GAIN_LABEL: &str = "Pegel";
const BOOST_LABEL: &str = "Anhebung";
const ENABLED_LABEL: &str = "Ein";
const GAIN_POINTER: &str = "/audio/out/eq2/gain";
const BOOST_POINTER: &str = "/audio/out/eq2/boost";
const FREQUENCY_POINTER: &str = "/audio/out/eq2/frequency";
const ENABLED_POINTER: &str = "/audio/out/eq2/enabled";
const Q_POINTER: &str = "/audio/out/eq2/q";

/// Ten bands spread over the range, so every point has its own place.
fn spread(simulator: &Simulator) {
    let frequencies: Vec<f64> = (0..10).map(|band| 50.0 * 2f64.powi(band)).collect();
    simulator.set_value("audio/out/eq2/frequency", json!(frequencies));
    // Only bands that are on have a point to drag.
    simulator.set_value("audio/out/eq2/enabled", json!(vec![true; 10]));
}

/// Opened from the strip: the KH 750's panel is taller than the test window, so its EQ button
/// lies outside it.
fn open_eq(model: SimulatedModel) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    open_eq_with(model, |_| {})
}

/// Like `open_eq`, with values set on the simulator (after the spread) before the first read.
fn open_eq_with(
    model: SimulatedModel,
    prepare: impl FnOnce(&Simulator),
) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    let (simulator, directory, mut harness) = connected_speaker_with(model, |simulator| {
        spread(simulator);
        prepare(simulator);
    });
    // The embedded window is cut off in the small window, its close button with it.
    harness.set_size(EXPANDED_WINDOW_SIZE.into());
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
    (simulator, directory, harness)
}

/// Each speaker gets its own EQ window; opening one again shows the open one, no second.
/// Clicked through accesskit: the first EQ window covers the other strip's button.
#[test]
fn each_speaker_has_one_eq_window() {
    let (_kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    harness.set_size(EXPANDED_WINDOW_SIZE.into());
    harness.run_steps(2);
    let eq_buttons = |harness: &Harness<'static, NeumannApp>| {
        harness
            .query_all_by_role_and_label(Role::Button, texts::EQ.get())
            .count()
    };
    let speakers = eq_buttons(&harness);
    assert_eq!(speakers, 2);
    for place in 0..speakers {
        harness
            .query_all_by_role_and_label(Role::Button, texts::EQ.get())
            .nth(place)
            .unwrap()
            .click_accesskit();
        harness.run_steps(4);
    }
    wait_until(&mut harness, "both EQ windows", |harness| {
        harness.query_all_by_label(texts::EQ_COMPUTED.get()).count() == 2
    });
    harness
        .query_all_by_role_and_label(Role::Button, texts::EQ.get())
        .next()
        .unwrap()
        .click_accesskit();
    harness.run_steps(4);
    assert_eq!(
        harness.query_all_by_label(texts::EQ_COMPUTED.get()).count(),
        2
    );
}

/// The EQ window closes by its title bar's X or Escape; it has no button of its own for it.
fn close_eq(harness: &mut Harness<'static, NeumannApp>) {
    harness.key_press(egui::Key::Escape);
}

/// A window of its own, the preset load dialog closes by its X too: its Close button went.
#[test]
fn the_preset_load_dialog_has_no_close_button_of_its_own() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_PRESET_LOAD_TITLE.get());
    assert!(harness.query_by_label(texts::CLOSE.get()).is_none());
}

/// The window's X closes it already: a second, own Close button was one too many.
#[test]
fn the_eq_window_has_no_close_button_of_its_own() {
    let (_simulator, _directory, harness) = open_eq(SimulatedModel::Kh120Ii);
    assert!(harness.query_by_label(texts::CLOSE.get()).is_none());
}

/// The panel's EQ button (the strip has one too): the one inside the panel's window.
fn click_panel_eq(harness: &mut Harness<'static, NeumannApp>, name: &str) {
    fn in_panel<'h>(
        harness: &'h Harness<'static, NeumannApp>,
        name: &str,
    ) -> egui_kittest::Node<'h> {
        let window = harness
            .get_by_label(&texts::panel_window_title(name))
            .rect();
        harness
            .query_all_by_role_and_label(Role::Button, texts::EQ.get())
            // The strip's EQ chip may lie under the embedded window; the panel's comes later.
            .rfind(|button| window.contains_rect(button.rect()))
            .expect("an EQ button in the panel")
    }
    in_panel(harness, name).scroll_to_me();
    harness.run_steps(SCROLL_FRAMES);
    in_panel(harness, name).click();
}

fn drag(harness: &mut Harness<'static, NeumannApp>, from: egui::Pos2, by: egui::Vec2) {
    harness.drag_at(from);
    for frame in 1..=5 {
        harness.hover_at(from + by * (frame as f32 / 5.0));
        harness.step();
    }
    harness.drop_at(from + by);
    harness.run_steps(3);
}

fn gain_fields(harness: &Harness<'static, NeumannApp>) -> Vec<bool> {
    harness
        .query_all_by_role_and_label(Role::SpinButton, GAIN_LABEL)
        .map(|field| field.accesskit_node().is_disabled())
        .collect()
}

#[test]
fn the_panels_eq_button_opens_the_window_with_both_containers() {
    let (_simulator, _directory, mut harness) =
        connected_speaker_with(SimulatedModel::Kh120Ii, spread);
    open_panel(&mut harness, device_name(SimulatedModel::Kh120Ii));
    click_panel_eq(&mut harness, device_name(SimulatedModel::Kh120Ii));
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
    harness.get_by_label("EQ 2");
    harness.get_by_label("EQ 3");
    assert_eq!(gain_fields(&harness), vec![false; 10]);
}

#[test]
fn dragging_a_point_writes_frequency_and_boost_of_that_band_only() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let point = harness.get_by_label(&texts::eq_band(3)).rect().center();
    drag(&mut harness, point, egui::vec2(30.0, -40.0));
    wait_until(&mut harness, "the band writes", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
            && !sets(&simulator, FREQUENCY_POINTER).is_empty()
    });
    // Whatever the drag sent has arrived before "no gain" is asserted.
    barrier(&simulator);
    // The flat gain stays: dragging a point shapes the filter, not the level of everything.
    assert!(sets(&simulator, GAIN_POINTER).is_empty());
    let boost = sets(&simulator, BOOST_POINTER)[0].clone();
    let entries = boost.as_array().unwrap();
    assert_eq!(entries.len(), 10);
    let only_band_3 = entries
        .iter()
        .enumerate()
        .all(|(band, entry)| (band == 2) != entry.is_null());
    assert!(only_band_3, "{boost}");
    assert!(entries[2].as_f64().unwrap() > 0.0);
    let frequency = sets(&simulator, FREQUENCY_POINTER)[0][2].as_f64().unwrap();
    assert!(frequency > 200.0, "{frequency}");
    let history: Vec<_> = harness.state().history().entries().cloned().collect();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].changes.len(), 2);
}

#[test]
fn a_drag_beyond_the_edge_stays_in_the_limits() {
    // With the band's level at -12 dB the top of the graph means a boost of 36 dB, past the
    // limit: only the boost's own limit keeps it at 24 dB, not the graph's edge.
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let mut gains = simulator.value("audio/out/eq2/gain").unwrap();
        gains[9] = json!(-12.0);
        simulator.set_value("audio/out/eq2/gain", gains);
    });
    let point = harness.get_by_label(&texts::eq_band(10)).rect().center();
    drag(&mut harness, point, egui::vec2(2000.0, -2000.0));
    wait_until(&mut harness, "the band writes", |_| {
        !sets(&simulator, FREQUENCY_POINTER).is_empty()
            && !sets(&simulator, BOOST_POINTER).is_empty()
    });
    let frequency = sets(&simulator, FREQUENCY_POINTER)[0][9].as_f64().unwrap();
    assert!(frequency <= 24000.0, "{frequency}");
    let boost = sets(&simulator, BOOST_POINTER)[0][9].as_f64().unwrap();
    assert_eq!(boost, 24.0);
}

/// The colour the number of `band` (from 1) is written in, in the table.
fn number_color(harness: &Harness<'static, NeumannApp>, band: usize) -> egui::Color32 {
    let label = band.to_string();
    let number = harness.get_by_role_and_label(Role::Button, &label).rect();
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == label && number.contains(text.pos) => {
                let written = text.galley.job.sections[0].format.color;
                Some(match written {
                    egui::Color32::PLACEHOLDER => text.fallback_color,
                    color => color,
                })
            }
            _ => None,
        })
        .expect("the band's number")
}

/// The chosen band's number lies on the accent colour. Written in the band's own colour, the
/// first band's was blue on blue.
#[test]
fn the_chosen_bands_number_is_written_in_the_text_colour_of_the_accent() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let on_accent = Tokens::current(&harness.ctx).accent_text;
    let second = number_color(&harness, 2);
    assert_ne!(second, on_accent);
    assert_eq!(number_color(&harness, 1), on_accent);
    harness.get_by_role_and_label(Role::Button, "2").click();
    harness.run_steps(3);
    assert_eq!(number_color(&harness, 2), on_accent);
    assert_ne!(number_color(&harness, 1), on_accent, "its own colour again");
}

#[test]
fn a_typed_gain_out_of_range_is_refused() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    harness
        .query_all_by_role_and_label(Role::SpinButton, GAIN_LABEL)
        .next()
        .unwrap()
        .click();
    harness.run_steps(1);
    harness
        .query_all_by_role_and_label(Role::SpinButton, GAIN_LABEL)
        .next()
        .unwrap()
        .type_text("30");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    barrier(&simulator);
    assert!(sets(&simulator, GAIN_POINTER).is_empty());
    let range = Refusal::OutOfRange {
        min: -99.0,
        max: 24.0,
        unit: "dB".to_owned(),
    };
    harness.get_by_label_contains(&texts::describe_refusal(&range));
}

#[test]
fn undo_of_a_band_edit_writes_that_band_back() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(&mut harness, point, egui::vec2(0.0, -40.0));
    wait_until(&mut harness, "the boost write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
    });
    let id = harness.state().history().newest_open().unwrap();
    harness.state_mut().request_take_back(id);
    wait_until(&mut harness, "the boost written back", |_| {
        sets(&simulator, BOOST_POINTER).len() == 2
    });
    let mut expected = vec![Value::Null; 10];
    expected[1] = json!(0.0);
    assert_eq!(sets(&simulator, BOOST_POINTER)[1], Value::Array(expected));
}

#[test]
fn the_crossovers_of_the_outputs_can_be_edited() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh750);
    // "Ausgang A" is also a heading in the device panel; the choice is a button.
    harness
        .get_by_role_and_label(Role::Button, "Ausgang A")
        .click();
    harness.run_steps(2);
    harness.get_by_label("Weiche A").click();
    harness.run_steps(2);
    assert_eq!(gain_fields(&harness), vec![false; 2]);
}

#[test]
fn the_kh120_eq3_can_be_edited() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    harness.get_by_label("EQ 3").click();
    harness.run_steps(2);
    assert_eq!(gain_fields(&harness), vec![false; 20]);
}

#[test]
fn the_crossover_is_shown_on_the_kh750() {
    let (_simulator, _directory, harness) = open_eq(SimulatedModel::Kh750);
    harness.get_by_label("Weiche A");
    harness.get_by_label("Weiche B");
    // Measured: `out` is the KH 750's own driver, `out1`/`out2` the sockets A and B.
    harness.get_by_label("Subwoofer");
}

#[test]
fn an_unreachable_speaker_greys_the_window() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    simulator.stop();
    wait_until(&mut harness, "the fields greyed", |harness| {
        gain_fields(harness).iter().all(|disabled| *disabled)
    });
}

#[test]
fn a_band_change_reads_as_one_band_in_the_history() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(&mut harness, point, egui::vec2(0.0, -40.0));
    wait_until(&mut harness, "the boost write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
    });
    close_eq(&mut harness);
    harness.run_steps(2);
    harness.get_by_label(texts::HISTORY.get()).click();
    harness.run_steps(2);
    harness.get_by_label_contains(&texts::eq_change_setting("EQ 2", 2, BOOST_LABEL));
}

#[test]
fn the_strip_opens_the_eq_window() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh750);
    // With the panel closed, the strip's button is the only "EQ".
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
    harness.get_by_label("Subwoofer");
}

#[test]
fn the_eq_button_waits_for_the_speakers_model() {
    // Never connected, the model is unknown: which containers it has is not known either.
    let simulator = Simulator::start(SimulatedModel::Kh750);
    let directory = tempfile::tempdir().unwrap();
    let path = settings_file(directory.path(), vec![manual_for(&simulator)]);
    simulator.stop();
    let mut harness = harness(path, Vec::new());
    harness.run_steps(5);
    harness.get_by_label(texts::MUTE.get());
    assert!(harness
        .query_by_role_and_label(Role::Button, texts::EQ.get())
        .is_none());
}

fn shaped(simulator: &Simulator) {
    spread(simulator);
    simulator.set_value("audio/out/eq2/gain", json!(vec![1.5; 10]));
    simulator.set_value("audio/out/eq2/boost", json!(vec![-3.0; 10]));
}

fn reset_buttons(harness: &Harness<'static, NeumannApp>) -> usize {
    harness
        .query_all_by_role_and_label(Role::Button, texts::EQ_RESET.get())
        .count()
}

#[test]
fn reset_asks_then_flattens_gain_and_boost() {
    let (simulator, _directory, mut harness) =
        connected_speaker_with(SimulatedModel::Kh120Ii, shaped);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_RESET.get())
        .click();
    harness.run_steps(2);
    harness.get_by_label_contains(&texts::eq_reset_question("EQ 2"));
    barrier(&simulator);
    assert!(sets(&simulator, GAIN_POINTER).is_empty());
    // Asking replaces the button by the confirming one.
    assert_eq!(reset_buttons(&harness), 1);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_RESET.get())
        .click();
    wait_until(&mut harness, "both arrays written", |_| {
        !sets(&simulator, GAIN_POINTER).is_empty() && !sets(&simulator, BOOST_POINTER).is_empty()
    });
    barrier(&simulator);
    assert_eq!(sets(&simulator, GAIN_POINTER), vec![json!(vec![0.0; 10])]);
    assert_eq!(sets(&simulator, BOOST_POINTER), vec![json!(vec![0.0; 10])]);
    assert!(sets(&simulator, FREQUENCY_POINTER).is_empty());
    let history: Vec<_> = harness.state().history().entries().cloned().collect();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].changes.len(), 2);
    assert_eq!(history[0].changes[0].before, Some(json!(vec![1.5; 10])));
}

#[test]
fn a_reset_can_be_cancelled() {
    let (simulator, _directory, mut harness) =
        connected_speaker_with(SimulatedModel::Kh120Ii, shaped);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_RESET.get())
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::CANCEL.get())
        .click();
    harness.run_steps(3);
    barrier(&simulator);
    assert!(sets(&simulator, GAIN_POINTER).is_empty());
    assert!(harness
        .query_by_label_contains(&texts::eq_reset_question("EQ 2"))
        .is_none());
    assert_eq!(reset_buttons(&harness), 1);
}

#[test]
fn reset_is_not_offered_on_a_crossover() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh750);
    assert_eq!(reset_buttons(&harness), 1);
    harness.get_by_label("Weiche A").click();
    harness.run_steps(2);
    assert_eq!(reset_buttons(&harness), 0);
}

#[test]
fn reset_is_not_offered_while_the_speaker_is_unreachable() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    assert_eq!(reset_buttons(&harness), 1);
    simulator.stop();
    wait_until(&mut harness, "the reset withdrawn", |harness| {
        reset_buttons(harness) == 0
    });
}

/// A band edit, then a newer mute from the strip (with the window closed, as it covers the
/// strip), then the window open again.
fn eq_change_then_mute(harness: &mut Harness<'static, NeumannApp>, simulator: &Simulator) {
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(harness, point, egui::vec2(0.0, -40.0));
    wait_until(harness, "the band write", |_| {
        !sets(simulator, BOOST_POINTER).is_empty()
    });
    close_eq(harness);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::MUTE.get())
        .click();
    wait_until(harness, "the mute write", |_| {
        !sets(simulator, &pointer(paths::MUTE)).is_empty()
    });
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(harness, texts::EQ_COMPUTED.get());
}

fn assert_band_2_written_back(simulator: &Simulator) {
    let boost = sets(simulator, BOOST_POINTER);
    assert_eq!(boost.len(), 2, "{boost:?}");
    let mut expected = vec![Value::Null; 10];
    expected[1] = json!(0.0);
    assert_eq!(boost[1], Value::Array(expected));
    assert_eq!(sets(simulator, &pointer(paths::MUTE)).len(), 1);
}

#[test]
fn eq_undo_takes_back_the_speakers_last_eq_change() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    eq_change_then_mute(&mut harness, &simulator);
    harness.get_by_label_contains(&texts::eq_change_setting("EQ 2", 2, BOOST_LABEL));
    harness
        .get_by_role_and_label(Role::Button, texts::UNDO.get())
        .click();
    wait_until(&mut harness, "the band written back", |_| {
        sets(&simulator, BOOST_POINTER).len() == 2
    });
    assert_band_2_written_back(&simulator);
}

#[test]
fn ctrl_z_in_the_eq_window_undoes_eq_only() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    eq_change_then_mute(&mut harness, &simulator);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_until(&mut harness, "the band written back", |_| {
        sets(&simulator, BOOST_POINTER).len() == 2
    });
    harness.run_steps(3);
    barrier(&simulator);
    assert_band_2_written_back(&simulator);
}

/// As in the main window, Ctrl+Z waits while a "changed since" question waits for its answer:
/// in the EQ window it took the EQ change back past the question.
#[test]
fn ctrl_z_in_the_eq_window_waits_for_a_pending_question() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(&mut harness, point, egui::vec2(0.0, -40.0));
    wait_until(&mut harness, "the band write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
    });
    close_eq(&mut harness);
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::ArrowUp);
    wait_until(&mut harness, "the level write", |_| {
        !level_sets(&simulator).is_empty()
    });
    // Someone else turns the speaker meanwhile: taking the level back asks first.
    simulator.set_value(neumann_control_app::paths::OUTPUT_LEVEL, json!(70.0));
    wait_for_level(&mut harness, 70.0);
    let level = harness.state().history().newest(0).expect("the level").id;
    harness.state_mut().request_take_back(level);
    wait_until(&mut harness, "the question", |harness| {
        harness.state().take_back_question() == Some(level)
    });
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(5);
    barrier(&simulator);
    assert_eq!(sets(&simulator, BOOST_POINTER).len(), 1);
    assert_eq!(harness.state().take_back_question(), Some(level));
}

/// As in the main window: a button reached with Tab does not keep Ctrl+Z from the EQ window.
#[test]
fn ctrl_z_in_the_eq_window_works_while_a_button_has_the_focus() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    eq_change_then_mute(&mut harness, &simulator);
    harness.key_press(egui::Key::Tab);
    harness.run_steps(2);
    let focused = harness.ctx.memory(|memory| memory.focused().is_some());
    assert!(focused, "Tab gave a button the focus");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_until(&mut harness, "the band written back", |_| {
        sets(&simulator, BOOST_POINTER).len() == 2
    });
}

#[test]
fn eq_undo_is_disabled_without_eq_changes() {
    let (_simulator, _directory, harness) = open_eq(SimulatedModel::Kh120Ii);
    let undo = harness.get_by_role_and_label(Role::Button, texts::UNDO.get());
    assert!(undo.accesskit_node().is_disabled());
}

#[test]
fn a_reset_reads_as_all_bands_in_the_history() {
    let (simulator, _directory, mut harness) =
        connected_speaker_with(SimulatedModel::Kh120Ii, shaped);
    harness.set_size(EXPANDED_WINDOW_SIZE.into());
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
    for _ in 0..2 {
        harness
            .get_by_role_and_label(Role::Button, texts::EQ_RESET.get())
            .click();
        harness.run_steps(2);
    }
    wait_until(&mut harness, "both arrays written", |_| {
        !sets(&simulator, GAIN_POINTER).is_empty() && !sets(&simulator, BOOST_POINTER).is_empty()
    });
    close_eq(&mut harness);
    harness.run_steps(2);
    harness.get_by_label(texts::HISTORY.get()).click();
    harness.run_steps(2);
    // The changes of an entry stand in the tooltip of its line.
    harness
        .get_by_label_contains(&texts::history_changes(None, 2))
        .hover();
    let all_bands = texts::eq_all_bands_setting("EQ 2", GAIN_LABEL);
    wait_until(&mut harness, "the tooltip", |harness| {
        harness.query_by_label_contains(&all_bands).is_some()
    });
    let one_band = texts::eq_change_setting("EQ 2", 1, GAIN_LABEL);
    assert!(harness.query_by_label_contains(&one_band).is_none());
}

/// A KH 750 with its EQ window open, crossover protection switched off in the settings.
fn open_eq_with_open_crossovers() -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    let simulator = Simulator::start(SimulatedModel::Kh750);
    simulator.set_reply_delay(REPLY_DELAY);
    spread(&simulator);
    let directory = tempfile::tempdir().unwrap();
    let path = settings_file(directory.path(), vec![manual_for(&simulator)]);
    let mut settings = neumann_control_core::settings::load(&path);
    settings.desk.crossovers = CrossoverGuard::Open;
    neumann_control_core::settings::save(&settings, &path).unwrap();
    let mut harness = harness(path, Vec::new());
    wait_for_level(&mut harness, 100.0);
    wait_for_initial_read(&mut harness, &simulator);
    harness.set_size(EXPANDED_WINDOW_SIZE.into());
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ.get())
        .click();
    wait_for_label(&mut harness, texts::EQ_COMPUTED.get());
    (simulator, directory, harness)
}

#[test]
fn with_open_crossovers_flat_is_offered_with_a_warning() {
    let (_simulator, _directory, mut harness) = open_eq_with_open_crossovers();
    harness.get_by_label("Weiche A").click();
    harness.run_steps(2);
    assert_eq!(reset_buttons(&harness), 1);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_RESET.get())
        .click();
    harness.run_steps(2);
    harness.get_by_label_contains(texts::CROSSOVER_WARNING.get());
}

#[test]
fn eq_2_has_no_crossover_warning() {
    let (_simulator, _directory, mut harness) = open_eq_with_open_crossovers();
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_RESET.get())
        .click();
    harness.run_steps(2);
    assert!(harness
        .query_by_label_contains(texts::CROSSOVER_WARNING.get())
        .is_none());
}

/// The EQ window of the strip whose name is `name`, with two speakers on the desk.
fn open_eq_of(harness: &mut Harness<'static, NeumannApp>, name: &str) {
    harness.set_size(EXPANDED_WINDOW_SIZE.into());
    harness.run_steps(2);
    let column = harness.get_by_label(name).rect().center().x;
    let button = harness
        .query_all_by_role_and_label(Role::Button, texts::EQ.get())
        .min_by(|a, b| {
            let distance = |node: &egui_kittest::Node| (node.rect().center().x - column).abs();
            distance(a).total_cmp(&distance(b))
        })
        .expect("an EQ button");
    button.click();
    wait_for_label(harness, texts::EQ_COMPUTED.get());
}

#[test]
fn another_speakers_curve_can_be_compared() {
    let (_kh120, _kh750, _directory, mut harness) = grouped(Vec::new());
    open_eq_of(&mut harness, KH750_DEVICE_NAME);
    let compared = texts::compared_curve(KH120_DEVICE_NAME);
    assert!(harness.query_by_label(&compared).is_none());
    harness
        .get_by_role_and_label(Role::CheckBox, KH120_DEVICE_NAME)
        .click();
    wait_until(&mut harness, "the compared curve", |harness| {
        harness.query_by_label(&compared).is_some()
    });
    // Output A has no counterpart on the KH 120 II, so nothing to compare there.
    harness
        .get_by_role_and_label(Role::Button, "Ausgang A")
        .click();
    harness.run_steps(2);
    assert!(harness
        .query_by_role_and_label(Role::CheckBox, KH120_DEVICE_NAME)
        .is_none());
}

fn save_eq_preset(harness: &mut Harness<'static, NeumannApp>, name: &str) {
    type_eq_preset_name(harness, name);
    harness.get_by_label(texts::SAVE.get()).click();
    harness.run_steps(3);
}

/// Opens the save dialog and types `name`, leaving the dialog open.
fn type_eq_preset_name(harness: &mut Harness<'static, NeumannApp>, name: &str) {
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_SAVE.get())
        .click();
    harness.run_steps(3);
    let field = || texts::PRESET_NAME.get();
    harness
        .get_by_role_and_label(Role::TextInput, field())
        .click();
    harness.run_steps(1);
    harness
        .get_by_role_and_label(Role::TextInput, field())
        .type_text(name);
    harness.run_steps(1);
}

#[test]
fn an_eq_preset_is_saved_and_written_back_as_one_entry() {
    let (simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    save_eq_preset(&mut harness, "Warm");
    let saved = neumann_control_core::settings::load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(saved.eq_presets.len(), 1);
    assert_eq!(saved.eq_presets[0].bands, 10);
    assert_eq!(saved.eq_presets[0].leaves.len(), 6);

    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(&mut harness, point, egui::vec2(0.0, -40.0));
    wait_until(&mut harness, "the band write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
    });
    harness.run_steps(3);
    let entries_before = harness.state().history().len();
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness
        .get_by_label(&texts::eq_preset_entry("Warm", 10))
        .click();
    harness.run_steps(6);
    // Side by side per band and value: only band 2's boost moved.
    harness.get_by_label(texts::PRESET_WRITTEN.get());
    harness.get_by_label(&format!("Band 2 · {BOOST_LABEL}"));
    assert!(harness
        .query_by_label(&format!("Band 3 · {BOOST_LABEL}"))
        .is_none());
    harness.get_by_label(texts::WRITE_PRESET.get()).click();
    wait_until(&mut harness, "the preset's boost written", |_| {
        sets(&simulator, BOOST_POINTER).len() == 2
    });
    assert_eq!(sets(&simulator, BOOST_POINTER)[1], json!(vec![0.0; 10]));
    harness.run_steps(2);
    assert_eq!(harness.state().history().len(), entries_before + 1);
}

/// Bands switched on and off at once go out as two writes to one speaker, the off part first:
/// the history called them "2 speakers", each part "all bands", with `null` for the bands it
/// left alone.
#[test]
fn bands_switched_on_and_off_at_once_read_as_such_in_the_history() {
    let alternating: Vec<bool> = (0..10).map(|band| band % 2 == 0).collect();
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        simulator.set_value("audio/out/eq2/enabled", json!(alternating));
    });
    save_eq_preset(&mut harness, "Mixed");
    let opposite: Vec<bool> = alternating.iter().map(|on| !on).collect();
    simulator.set_value("audio/out/eq2/enabled", json!(opposite));
    wait_until(&mut harness, "the bands switched over", |harness| {
        harness.query_by_label(&texts::eq_band(1)).is_none()
    });
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness
        .get_by_label(&texts::eq_preset_entry("Mixed", 10))
        .click();
    harness.run_steps(6);
    scroll_to_and_click(&mut harness, texts::WRITE_PRESET.get());
    wait_until(&mut harness, "both parts written", |_| {
        sets(&simulator, ENABLED_POINTER).len() == 2
    });
    close_eq(&mut harness);
    harness.run_steps(2);
    harness.get_by_label(texts::HISTORY.get()).click();
    harness.run_steps(2);
    harness
        .get_by_label_contains(&texts::history_changes(None, 2))
        .hover();
    let off = texts::eq_bands_setting("EQ 2", &[2, 4, 6, 8, 10], ENABLED_LABEL);
    wait_until(&mut harness, "the tooltip", |harness| {
        harness.query_by_label_contains(&off).is_some()
    });
    assert!(harness.query_by_label_contains("null").is_none());
}

/// A speaker first known by its address gets its serial at a reconnect: its open EQ window
/// stays. The test of the window's id alone did not show that the window survives.
#[test]
fn an_open_eq_window_stays_when_the_speaker_gets_its_serial() {
    let (simulator, directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        simulator.set_value(neumann_control_app::paths::SERIAL, json!(7));
    });
    simulator.set_value(neumann_control_app::paths::SERIAL, json!("SIM0001234"));
    simulator.inject(Fault::CloseConnection);
    let settings = directory
        .path()
        .join(neumann_control_core::settings::SETTINGS_FILE);
    wait_until(&mut harness, "the serial kept", |_| {
        neumann_control_core::settings::load(&settings)
            .manual
            .iter()
            .any(|entry| entry.serial.as_deref() == Some("SIM0001234"))
    });
    harness.run_steps(3);
    harness.get_by_label(texts::EQ_COMPUTED.get());
}

/// A preset taken while the speaker reported a value outside the range: loading it writes no
/// leaf, not the ones before the refused one, and says why.
#[test]
fn an_eq_preset_with_a_refused_value_writes_nothing() {
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let mut frequencies = simulator.value("audio/out/eq2/frequency").unwrap();
        frequencies[0] = json!(30000.0);
        simulator.set_value("audio/out/eq2/frequency", frequencies);
    });
    save_eq_preset(&mut harness, "Far");
    // Band 2 moved in boost and frequency: the preset differs in both leaves, and its
    // frequencies hold the refused one.
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(&mut harness, point, egui::vec2(30.0, -40.0));
    wait_until(&mut harness, "the band write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
            && !sets(&simulator, FREQUENCY_POINTER).is_empty()
    });
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness
        .get_by_label(&texts::eq_preset_entry("Far", 10))
        .click();
    harness.run_steps(6);
    harness.get_by_label(texts::WRITE_PRESET.get()).click();
    harness.run_steps(3);
    let range = Refusal::OutOfRange {
        min: 10.0,
        max: 24000.0,
        unit: "Hz".to_owned(),
    };
    harness.get_by_label_contains(&texts::describe_refusal(&range));
    barrier(&simulator);
    assert_eq!(sets(&simulator, BOOST_POINTER).len(), 1);
    assert_eq!(sets(&simulator, FREQUENCY_POINTER).len(), 1);
}

/// Frequencies exactly halfway between two steps of the three-digit grid. A vertical drag must
/// not write a frequency: the pixel round trip rounded some to the other step.
#[test]
fn a_vertical_drag_writes_no_frequency_even_halfway_between_steps() {
    const HALFWAY: [f64; 10] = [
        12.35, 25.25, 50.55, 101.5, 202.5, 404.5, 1235.0, 2465.0, 4935.0, 9875.0,
    ];
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        simulator.set_value("audio/out/eq2/frequency", json!(HALFWAY));
    });
    for band in 1..=HALFWAY.len() {
        let point = harness.get_by_label(&texts::eq_band(band)).rect().center();
        drag(&mut harness, point, egui::vec2(0.0, -30.0));
    }
    wait_until(&mut harness, "the boost writes", |_| {
        sets(&simulator, BOOST_POINTER).len() >= HALFWAY.len()
    });
    barrier(&simulator);
    assert_eq!(sets(&simulator, FREQUENCY_POINTER), Vec::<Value>::new());
}

/// Band 1 was outside the range before a drag moved it: its frequency cannot be taken back, so
/// the boost is not either; taking back the rest alone left a band that never existed.
#[test]
fn a_take_back_with_a_refused_value_writes_nothing() {
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let mut frequencies = simulator.value("audio/out/eq2/frequency").unwrap();
        frequencies[0] = json!(30000.0);
        simulator.set_value("audio/out/eq2/frequency", frequencies);
    });
    let point = harness.get_by_label(&texts::eq_band(1)).rect().center();
    drag(&mut harness, point, egui::vec2(-60.0, -40.0));
    wait_until(&mut harness, "the band write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
            && !sets(&simulator, FREQUENCY_POINTER).is_empty()
    });
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::Button, texts::UNDO.get())
        .click();
    harness.run_steps(4);
    barrier(&simulator);
    assert_eq!(sets(&simulator, BOOST_POINTER).len(), 1);
    assert_eq!(sets(&simulator, FREQUENCY_POINTER).len(), 1);
}

#[test]
fn eq_presets_of_another_band_count_are_not_offered() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    save_eq_preset(&mut harness, "Warm");
    harness.get_by_label("EQ 3").click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness.get_by_label(texts::NO_PRESETS.get());
    assert!(harness
        .query_by_label(&texts::eq_preset_entry("Warm", 10))
        .is_none());
}

#[test]
fn a_protected_crossover_has_no_eq_presets() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh750);
    harness.get_by_role_and_label(Role::Button, texts::EQ_PRESET_SAVE.get());
    harness.get_by_label("Weiche A").click();
    harness.run_steps(2);
    assert!(harness
        .query_by_role_and_label(Role::Button, texts::EQ_PRESET_SAVE.get())
        .is_none());
}

#[test]
fn with_open_crossovers_loading_an_eq_preset_warns() {
    let (_simulator, _directory, mut harness) = open_eq_with_open_crossovers();
    harness.get_by_label("Weiche A").click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness.get_by_label_contains(texts::CROSSOVER_WARNING.get());
}

/// With the crossovers open, a preset loaded onto one is planned as for any EQ, not refused as
/// protected.
#[test]
fn with_open_crossovers_a_preset_on_one_is_not_called_protected() {
    let (_simulator, _directory, mut harness) = open_eq_with_open_crossovers();
    harness.get_by_label("Weiche A").click();
    harness.run_steps(2);
    save_eq_preset(&mut harness, "Split");
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness
        .query_all_by_label_contains("Split")
        .next()
        .expect("the stored preset")
        .click();
    harness.run_steps(4);
    assert!(harness
        .query_by_label_contains(texts::CROSSOVER_PROTECTED.get())
        .is_none());
}

#[test]
fn a_switched_off_band_has_no_point_in_the_graph() {
    let (_simulator, _directory, harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let mut enabled = vec![true; 10];
        enabled[2] = false;
        simulator.set_value("audio/out/eq2/enabled", serde_json::json!(enabled));
    });
    harness.get_by_label(&texts::eq_band(2));
    assert!(harness.query_by_label(&texts::eq_band(3)).is_none());
}

#[test]
fn the_eq_display_is_chosen_and_reset_in_the_settings() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_reply_delay(REPLY_DELAY);
    let directory = tempfile::tempdir().unwrap();
    let path = settings_file(directory.path(), vec![manual_for(&simulator)]);
    let mut stored = neumann_control_core::settings::load(&path);
    stored
        .eq_display
        .band_colors
        .insert("3".to_owned(), "#ff0000".to_owned());
    neumann_control_core::settings::save(&stored, &path).unwrap();
    let mut harness = harness(path.clone(), Vec::new());
    harness.set_size(EXPANDED_WINDOW_SIZE.into());
    wait_for_level(&mut harness, 100.0);
    open_settings_tab(&mut harness, texts::EQ_DISPLAY.get());
    scroll_to_and_click(&mut harness, texts::BAND_CURVES_CHOSEN.get());
    harness.run_steps(2);
    scroll_to_and_click(&mut harness, texts::DEFAULT_COLORS.get());
    harness.run_steps(2);
    let stored = neumann_control_core::settings::load(&path).eq_display;
    assert_eq!(
        stored.band_curves,
        neumann_control_core::settings::BandCurves::ChosenAndHovered
    );
    assert!(stored.band_colors.is_empty(), "{:?}", stored.band_colors);
}

#[test]
fn a_full_reset_switches_every_band_off_and_back_to_the_start_values() {
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        simulator.set_value("audio/out/eq2/gain", json!(vec![1.5; 10]));
        simulator.set_value("audio/out/eq2/q", json!(vec![2.0; 10]));
    });
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_FULL_RESET.get())
        .click();
    harness.run_steps(2);
    // The values the README promises for a reset.
    harness.get_by_label_contains(&texts::eq_full_reset_question(
        "EQ 2",
        "PARAMETRIC",
        100.0,
        0.7,
    ));
    barrier(&simulator);
    assert!(sets(&simulator, ENABLED_POINTER).is_empty());
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_FULL_RESET.get())
        .click();
    wait_until(&mut harness, "all six leaves written", |_| {
        Leaf::ALL
            .map(Leaf::name)
            .iter()
            .all(|leaf| !sets(&simulator, &format!("/audio/out/eq2/{leaf}")).is_empty())
    });
    assert_eq!(
        sets(&simulator, ENABLED_POINTER),
        vec![json!(vec![false; 10])]
    );
    assert_eq!(
        sets(&simulator, FREQUENCY_POINTER),
        vec![json!(vec![100.0; 10])]
    );
    assert_eq!(sets(&simulator, Q_POINTER), vec![json!(vec![0.7; 10])]);
    assert_eq!(sets(&simulator, GAIN_POINTER), vec![json!(vec![0.0; 10])]);
    let history: Vec<_> = harness.state().history().entries().cloned().collect();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].changes.len(), 6);
    assert!(history[0].changes[0].path.to_string().ends_with("enabled"));
}

#[test]
fn a_full_reset_is_not_offered_on_a_protected_crossover() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh750);
    harness.get_by_role_and_label(Role::Button, texts::EQ_FULL_RESET.get());
    harness.get_by_label("Weiche A").click();
    harness.run_steps(2);
    assert!(harness
        .query_by_role_and_label(Role::Button, texts::EQ_FULL_RESET.get())
        .is_none());
}

/// The EQ window's file dialog hands out `files` from now on.
/// Ten band frequencies from 40 Hz up, all within the speakers' range: a preset or import
/// writes the whole frequency list, and the spread's tenth band lies above it.
fn in_range_frequencies() -> Vec<f64> {
    (0..10).map(|band| 40.0 * 2f64.powi(band)).collect()
}

fn use_files(harness: &mut Harness<'static, NeumannApp>, files: &FakeFiles) {
    harness.state_mut().set_file_dialog(Box::new(files.clone()));
}

/// Writes `text` as `name` into `directory` and imports it.
fn import_file(
    harness: &mut Harness<'static, NeumannApp>,
    directory: &tempfile::TempDir,
    name: &str,
    text: &str,
) {
    let path = directory.path().join(name);
    std::fs::write(&path, text).unwrap();
    use_files(
        harness,
        &FakeFiles {
            open: Some(path),
            ..FakeFiles::default()
        },
    );
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_IMPORT.get())
        .click();
    // The preview is a modal; it centres itself over a few frames.
    harness.run_steps(6);
}

/// The speaker goes while the import preview is open: the preview says why nothing can be
/// written instead of "already on the speaker", and still lists what would change.
#[test]
fn an_import_preview_of_a_speaker_gone_says_why() {
    let (simulator, directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let frequencies = in_range_frequencies();
        simulator.set_value("audio/out/eq2/frequency", json!(frequencies));
    });
    let text = "Filter 1: ON PK Fc 120 Hz Gain -4 dB Q 2\r\n";
    import_file(&mut harness, &directory, "room.txt", text);
    harness.get_by_label(&texts::eq_preset_band(1));
    simulator.stop();
    wait_until(&mut harness, "the outage", |harness| {
        harness
            .query_all_by_label(texts::UNREACHABLE.get())
            .next()
            .is_some()
    });
    assert!(harness
        .query_by_label(texts::IMPORT_UNCHANGED.get())
        .is_none());
    harness.get_by_label(&texts::eq_preset_band(1));
    assert!(harness
        .query_all_by_label_contains(&texts::describe_refusal(&Refusal::NotConnected))
        .next()
        .is_some());
}

/// How often the speaker was asked for the boost array.
fn boost_reads(simulator: &Simulator) -> usize {
    simulator
        .requests()
        .iter()
        .filter(|request| request.pointer(BOOST_POINTER).is_some_and(Value::is_null))
        .count()
}

/// The container stops reporting a leaf while the import preview is open (a reconnect without
/// the gain array): the preview says why and cannot write. Clicking Write closed it without
/// writing anything.
#[test]
fn an_import_preview_of_a_container_gone_stays_and_says_why() {
    let (simulator, directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let frequencies = in_range_frequencies();
        simulator.set_value("audio/out/eq2/frequency", json!(frequencies));
    });
    import_file(
        &mut harness,
        &directory,
        "room.txt",
        "Filter 1: ON PK Fc 120 Hz Gain -4 dB Q 2\n",
    );
    simulator.remove_value("audio/out/eq2/gain");
    simulator.inject(Fault::CloseConnection);
    // Said in the EQ window and in the preview.
    wait_until(&mut harness, "the container gone", |harness| {
        harness
            .query_all_by_label(texts::EQ_NOT_REPORTED.get())
            .count()
            >= 1
    });
    harness.run_steps(2);
    let write = harness.get_by_role_and_label(Role::Button, texts::WRITE_PRESET.get());
    assert!(write.accesskit_node().is_disabled());
    barrier(&simulator);
    assert!(sets(&simulator, FREQUENCY_POINTER).is_empty());
}

/// Bands the file leaves out are switched off with their other values as they are. A band that
/// changed while the preview was open was written back to its value from when the file was read.
#[test]
fn an_import_keeps_what_changed_in_untouched_bands_meanwhile() {
    let (simulator, directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let frequencies = in_range_frequencies();
        simulator.set_value("audio/out/eq2/frequency", json!(frequencies));
    });
    import_file(
        &mut harness,
        &directory,
        "room.txt",
        "Filter 1: ON PK Fc 120 Hz Gain -4 dB Q 2\n",
    );
    let mut boosts = simulator.value("audio/out/eq2/boost").unwrap();
    boosts[2] = json!(5.0);
    simulator.set_value("audio/out/eq2/boost", boosts);
    // A reconnect reads the container at once; its own poll is slow.
    let reads_before = boost_reads(&simulator);
    simulator.inject(Fault::CloseConnection);
    // Until the lists are read in the new connection the import waits for them.
    wait_until(&mut harness, "the EQ read anew", |harness| {
        boost_reads(&simulator) > reads_before
            && !harness
                .get_by_role_and_label(Role::Button, texts::WRITE_PRESET.get())
                .accesskit_node()
                .is_disabled()
    });
    harness.run_steps(4);
    harness
        .get_by_role_and_label(Role::Button, texts::WRITE_PRESET.get())
        .click();
    wait_until(&mut harness, "the import written", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
    });
    barrier(&simulator);
    for boost in sets(&simulator, BOOST_POINTER) {
        assert!(
            matches!(boost[2], Value::Null) || boost[2] == json!(5.0),
            "{boost}"
        );
    }
}

/// The speaker goes while the load dialog shows a preset it already holds: with nothing to
/// write, the dialog still says why instead of "already on the speaker".
#[test]
fn a_preset_already_on_a_speaker_gone_says_why() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    save_eq_preset(&mut harness, "Same");
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness
        .get_by_label(&texts::eq_preset_entry("Same", 10))
        .click();
    harness.run_steps(6);
    harness.get_by_label(texts::PRESET_UNCHANGED.get());
    simulator.stop();
    wait_until(&mut harness, "the outage", |harness| {
        harness
            .query_all_by_label(texts::UNREACHABLE.get())
            .next()
            .is_some()
    });
    assert!(harness
        .query_by_label(texts::PRESET_UNCHANGED.get())
        .is_none());
    assert!(harness
        .query_all_by_label_contains(&texts::describe_refusal(&Refusal::NotConnected))
        .next()
        .is_some());
}

/// A value of the EQ goes missing on the speaker while the load dialog shows a preset: nothing
/// can be compared any more, so nothing is said to be on the speaker already.
#[test]
fn a_preset_compared_with_a_value_gone_is_not_called_the_same() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    save_eq_preset(&mut harness, "Same");
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness
        .get_by_label(&texts::eq_preset_entry("Same", 10))
        .click();
    harness.run_steps(6);
    harness.get_by_label(texts::PRESET_UNCHANGED.get());
    simulator.remove_value("audio/out/eq2/gain");
    simulator.inject(neumann_control_core::simulator::Fault::CloseConnection);
    wait_until(&mut harness, "the preset no longer fits", |harness| {
        harness
            .query_by_label(&texts::eq_preset_entry("Same", 10))
            .is_none()
    });
    assert!(harness
        .query_by_label(texts::PRESET_UNCHANGED.get())
        .is_none());
    assert!(harness.query_by_label(texts::NO_PRESETS.get()).is_none());
    harness.get_by_label(texts::EQ_VALUES_MISSING.get());
}

/// An import previewed when the speaker goes away is refused only for as long: once it is back,
/// the preview can be written, without reading the file again.
#[test]
fn an_import_refused_while_away_can_be_written_once_back() {
    let (simulator, directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let frequencies = in_range_frequencies();
        simulator.set_value("audio/out/eq2/frequency", json!(frequencies));
    });
    let text = "Filter 1: ON PK Fc 120 Hz Gain -4 dB Q 2
";
    import_file(&mut harness, &directory, "room.txt", text);
    let refused = |harness: &Harness<'static, NeumannApp>| {
        harness
            .get_by_role_and_label(Role::Button, texts::WRITE_PRESET.get())
            .accesskit_node()
            .is_disabled()
    };
    assert!(!refused(&harness), "refused while there");
    let address = simulator.address();
    simulator.stop();
    wait_until(&mut harness, "refused while away", |harness| {
        refused(harness)
    });
    let back = Simulator::start_on(SimulatedModel::Kh120Ii, address).unwrap();
    let frequencies = in_range_frequencies();
    back.set_value("audio/out/eq2/frequency", json!(frequencies));
    wait_until(&mut harness, "writable again", |harness| !refused(harness));
}

/// Taking back an import that switched band 2 on beside band 1, which was on already: band 2
/// goes off before its other values are written back, as the import switched it on last.
#[test]
fn taking_back_an_import_switches_its_new_band_off_first() {
    let (simulator, directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let frequencies = in_range_frequencies();
        simulator.set_value("audio/out/eq2/frequency", json!(frequencies));
        let mut enabled = vec![false; 10];
        enabled[0] = true;
        simulator.set_value("audio/out/eq2/enabled", json!(enabled));
    });
    let text =
        "Filter 1: ON PK Fc 100 Hz Gain -4 dB Q 2\r\nFilter 2: ON PK Fc 200 Hz Gain 3 dB Q 1\r\n";
    import_file(&mut harness, &directory, "room.txt", text);
    harness
        .get_by_role_and_label(Role::Button, texts::WRITE_PRESET.get())
        .click();
    wait_until(&mut harness, "the import written", |_| {
        sets(&simulator, ENABLED_POINTER).len() == 2
    });
    barrier(&simulator);
    harness.run_steps(3);
    let written = simulator.requests().len();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    wait_until(&mut harness, "the take-back", |_| {
        sets(&simulator, ENABLED_POINTER).len() >= 3
    });
    barrier(&simulator);
    let requests = simulator.requests();
    let tail = &requests[written..];
    let band_2_off = tail
        .iter()
        .position(|request| request.pointer("/audio/out/eq2/enabled/1") == Some(&json!(false)));
    let other_leaf = tail.iter().position(|request| {
        ["gain", "boost", "frequency", "q", "type"]
            .iter()
            .any(|leaf| {
                request
                    .pointer(&format!("/audio/out/eq2/{leaf}"))
                    .is_some_and(|value| !value.is_null())
            })
    });
    assert!(band_2_off.is_some() && other_leaf.is_some(), "{tail:?}");
    assert!(
        band_2_off < other_leaf,
        "band 2 went off after its other values"
    );
}

#[test]
fn an_apo_file_is_previewed_then_written_as_one_history_entry() {
    let (simulator, directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let frequencies = in_range_frequencies();
        simulator.set_value("audio/out/eq2/frequency", json!(frequencies));
    });
    let text = "Preamp: -3 dB\r\nFilter 1: ON PK Fc 120 Hz Gain -4 dB Q 2\r\n";
    import_file(&mut harness, &directory, "room.txt", text);
    harness.get_by_label(&texts::eq_import_from("room.txt"));
    harness.get_by_label(&texts::eq_import_ignored(&["Preamp".to_owned()]));
    harness.get_by_label(&texts::eq_preset_band(1));
    harness.get_by_label(&texts::eq_preset_band(10));
    barrier(&simulator);
    assert!(sets(&simulator, ENABLED_POINTER).is_empty());
    // Slow answers space the import's writes as a loaded CI runner did: the boost had arrived,
    // the frequency not yet.
    simulator.set_reply_delay(std::time::Duration::from_millis(200));
    harness
        .get_by_role_and_label(Role::Button, texts::WRITE_PRESET.get())
        .click();
    // Band 1 goes on only after its other leaves: the switching on is the last write.
    wait_until(&mut harness, "the import written", |_| {
        sets(&simulator, ENABLED_POINTER).len() == 2
    });
    barrier(&simulator);
    let mut switched_off = vec![json!(false); 10];
    switched_off[0] = Value::Null;
    let mut switched_on = vec![Value::Null; 10];
    switched_on[0] = json!(true);
    assert_eq!(
        sets(&simulator, ENABLED_POINTER),
        vec![json!(switched_off), json!(switched_on)]
    );
    assert_eq!(sets(&simulator, BOOST_POINTER)[0][0], json!(-4.0));
    assert_eq!(sets(&simulator, FREQUENCY_POINTER)[0][0], json!(120.0));
    let history: Vec<_> = harness.state().history().entries().cloned().collect();
    assert_eq!(history.len(), 1);
    assert!(history[0].changes[0].path.to_string().ends_with("enabled"));
}

#[test]
fn a_file_the_speaker_would_refuse_writes_nothing() {
    let (simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    // 5 Hz is below the speakers' 10 Hz.
    let text = "Filter 1: ON PK Fc 5 Hz Gain -4 dB Q 2\n";
    import_file(&mut harness, &directory, "low.txt", text);
    let write = harness.get_by_role_and_label(Role::Button, texts::WRITE_PRESET.get());
    assert!(write.accesskit_node().is_disabled());
    harness
        .get_by_role_and_label(Role::Button, texts::CANCEL.get())
        .click();
    harness.run_steps(2);
    barrier(&simulator);
    assert!(sets(&simulator, ENABLED_POINTER).is_empty());
    assert!(sets(&simulator, FREQUENCY_POINTER).is_empty());
}

#[test]
fn a_shelf_by_slope_in_the_file_is_named_and_refused() {
    let (_simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let text =
        "Filter 1: ON PK Fc 120 Hz Gain -4 dB Q 2\nFilter 2: ON LSC 10.8 dB Fc 80 Hz Gain 3 dB\n";
    import_file(&mut harness, &directory, "shelf.txt", text);
    let error = eq_file::ImportError::Line {
        line: 2,
        problem: eq_file::LineProblem::UnsupportedForm("LSC 10.8".to_owned()),
    };
    harness.get_by_label(&texts::eq_import_error(&error));
    let write = harness.get_by_role_and_label(Role::Button, texts::WRITE_PRESET.get());
    assert!(write.accesskit_node().is_disabled());
}

#[test]
fn import_is_not_offered_on_a_protected_crossover_but_export_is() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh750);
    harness.get_by_role_and_label(Role::Button, texts::EQ_IMPORT.get());
    harness.get_by_label("Weiche A").click();
    harness.run_steps(2);
    assert!(harness
        .query_by_role_and_label(Role::Button, texts::EQ_IMPORT.get())
        .is_none());
    harness.get_by_role_and_label(Role::Button, texts::EQ_EXPORT.get());
}

#[test]
fn the_export_saves_the_chosen_eq_as_apo_lines() {
    let (_simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let path = directory.path().join("export.txt");
    let files = FakeFiles {
        save: Some(path.clone()),
        ..FakeFiles::default()
    };
    use_files(&mut harness, &files);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_EXPORT.get())
        .click();
    harness.run_steps(2);
    assert_eq!(*files.suggested.lock().unwrap(), ["KH 120 II EQ 2.txt"]);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("# Neumann Control EQ export: EQ 2, 10 bands"),
        "{text}"
    );
    assert!(text.contains("Filter 1: ON PK Fc 50 Hz"), "{text}");
    harness.get_by_label(&texts::eq_export_report("export.txt", &[])[0]);
}

/// A failed export must leave the file it was to replace: writing it in place lost the old
/// filters once the write broke off (a full disk). A folder where the temporary file goes makes
/// the write fail here.
#[test]
fn a_failed_export_keeps_the_file_it_was_to_replace() {
    let (_simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let path = directory.path().join("export.txt");
    std::fs::write(&path, "old filters").unwrap();
    std::fs::create_dir(directory.path().join("export.txt.tmp")).unwrap();
    let files = FakeFiles {
        save: Some(path.clone()),
        ..FakeFiles::default()
    };
    use_files(&mut harness, &files);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_EXPORT.get())
        .click();
    harness.run_steps(2);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "old filters");
    harness.get_by_label_contains(&texts::eq_file_unwritable("export.txt", "")[0]);
}

#[test]
fn a_cancelled_file_dialog_changes_nothing() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_IMPORT.get())
        .click();
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_EXPORT.get())
        .click();
    harness.run_steps(6);
    assert!(harness
        .query_by_label(texts::EQ_IMPORT_TITLE.get())
        .is_none());
    assert!(harness
        .query_by_label_contains(&texts::eq_export_report("", &[])[0])
        .is_none());
}

/// The KH 120 II refuses a request of more than 29 JSON tokens (413), and every write of its
/// 20-band EQ 3 with the transaction id has more: "Reset" there was refused on the speaker.
#[test]
fn a_full_reset_of_the_twenty_band_eq_3_is_taken() {
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        simulator.set_value("audio/out/eq3/enabled", json!(vec![true; 20]));
        simulator.set_value("audio/out/eq3/q", json!(vec![2.0; 20]));
    });
    harness.get_by_label("EQ 3").click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_FULL_RESET.get())
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_FULL_RESET.get())
        .click();
    wait_until(&mut harness, "all six leaves of EQ 3 written", |_| {
        Leaf::ALL
            .map(Leaf::name)
            .iter()
            .all(|leaf| !sets(&simulator, &format!("/audio/out/eq3/{leaf}")).is_empty())
    });
    barrier(&simulator);
    assert_eq!(
        simulator.value("audio/out/eq3/enabled"),
        Some(json!(vec![false; 20]))
    );
    assert_eq!(
        simulator.value("audio/out/eq3/q"),
        Some(json!(vec![0.7; 20]))
    );
}

/// Hardly anyone grabs a point at its very centre: the point keeps its offset to the pointer, so
/// an upward drag changes the boost only.
#[test]
fn a_point_grabbed_beside_its_centre_writes_only_the_moved_axis() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(
        &mut harness,
        point + egui::vec2(5.0, 5.0),
        egui::vec2(0.0, -40.0),
    );
    wait_until(&mut harness, "the boost write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
    });
    barrier(&simulator);
    assert!(sets(&simulator, FREQUENCY_POINTER).is_empty());
}

/// A drag cut off by the band switching off leaves its state behind, unseen by its end: the
/// next drag of that point starts afresh instead of taking the old offset.
#[test]
fn a_drag_cut_off_by_switching_the_band_off_leaves_no_offset_for_the_next_one() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    // Grabbed off its centre: this gesture's offset is far from the next one's.
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    let grabbed = point + egui::vec2(-6.0, -6.0);
    harness.drag_at(grabbed);
    for frame in 1..=5 {
        harness.hover_at(grabbed + egui::vec2(25.0 * frame as f32, 0.0));
        harness.step();
    }
    let mut enabled = vec![true; 10];
    enabled[1] = false;
    simulator.set_value("audio/out/eq2/enabled", json!(enabled));
    wait_until(&mut harness, "the point gone", |harness| {
        harness.query_by_label(&texts::eq_band(2)).is_none()
    });
    harness.drop_at(point + egui::vec2(125.0, 0.0));
    harness.run_steps(3);
    simulator.set_value("audio/out/eq2/enabled", json!(vec![true; 10]));
    wait_until(&mut harness, "the point back", |harness| {
        harness.query_by_label(&texts::eq_band(2)).is_some()
    });
    barrier(&simulator);
    // The same move on band 2 and, as the measure, on band 3, which no gesture was cut off on.
    for band in [2, 3] {
        let boosts_before = sets(&simulator, BOOST_POINTER).len();
        let point = harness.get_by_label(&texts::eq_band(band)).rect().center();
        drag(
            &mut harness,
            point + egui::vec2(6.0, 6.0),
            egui::vec2(0.0, -20.0),
        );
        wait_until(&mut harness, "the boost write", |_| {
            sets(&simulator, BOOST_POINTER).len() > boosts_before
        });
        barrier(&simulator);
    }
    let boosts = sets(&simulator, BOOST_POINTER);
    let [.., band_2, band_3] = boosts.as_slice() else {
        panic!("{boosts:?}");
    };
    assert_eq!(band_2[1], band_3[2], "{boosts:?}");
    assert!(sets(&simulator, FREQUENCY_POINTER).is_empty());
}

#[test]
fn a_point_dragged_away_and_back_writes_nothing() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let start = harness.get_by_label(&texts::eq_band(2)).rect().center() + egui::vec2(4.0, -3.0);
    harness.drag_at(start);
    for offset in [(10.0, -10.0), (30.0, -30.0), (10.0, -10.0), (0.0, 0.0)] {
        harness.hover_at(start + egui::Vec2::from(offset));
        harness.step();
    }
    harness.drop_at(start);
    harness.run_steps(3);
    barrier(&simulator);
    assert!(sets(&simulator, FREQUENCY_POINTER).is_empty());
    assert!(sets(&simulator, BOOST_POINTER).is_empty());
}

#[test]
fn escape_during_a_point_drag_writes_nothing() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let start = harness.get_by_label(&texts::eq_band(2)).rect().center();
    harness.drag_at(start);
    for frame in 1..=3 {
        harness.hover_at(start + egui::vec2(10.0, -15.0) * frame as f32);
        harness.step();
    }
    harness.key_press(egui::Key::Escape);
    harness.step();
    harness.drop_at(start + egui::vec2(30.0, -45.0));
    harness.run_steps(3);
    barrier(&simulator);
    assert!(sets(&simulator, FREQUENCY_POINTER).is_empty());
    assert!(sets(&simulator, BOOST_POINTER).is_empty());
    // The Escape went to the drag, not to the window.
    harness.get_by_label(texts::EQ_COMPUTED.get());
}

#[test]
fn the_wheel_during_a_point_drag_leaves_q_alone() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let start = harness.get_by_label(&texts::eq_band(2)).rect().center();
    harness.drag_at(start);
    // Just past egui's drag threshold, so the pointer is still over the point's resting place.
    for offset in [-2.0, -4.0, -6.5] {
        harness.hover_at(start + egui::vec2(0.0, offset));
        harness.step();
    }
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 3.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(40);
    harness.drop_at(start + egui::vec2(0.0, -6.5));
    harness.run_steps(3);
    barrier(&simulator);
    assert!(sets(&simulator, Q_POINTER).is_empty());
}

/// Two points on one spot: the wheel turns the one drawn on top, not both.
#[test]
fn the_wheel_over_overlapping_points_turns_one_band() {
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let mut frequencies: Vec<f64> = (0..10).map(|band| 50.0 * 2f64.powi(band)).collect();
        frequencies[2] = frequencies[1];
        simulator.set_value("audio/out/eq2/frequency", json!(frequencies));
    });
    let point = harness.get_by_label(&texts::eq_band(3)).rect().center();
    harness.hover_at(point);
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 2.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    wait_until(&mut harness, "a Q write", |_| {
        !sets(&simulator, Q_POINTER).is_empty()
    });
    harness.run_steps(40);
    barrier(&simulator);
    let written: Vec<Value> = sets(&simulator, Q_POINTER);
    let bands: usize = written
        .iter()
        .map(|set| {
            set.as_array()
                .unwrap()
                .iter()
                .filter(|q| !q.is_null())
                .count()
        })
        .sum();
    assert_eq!(bands, 1, "{written:?}");
}

/// A table field dragged away and back to where it started writes nothing, even though egui
/// rounds a dragged value to the shown decimals.
#[test]
fn a_table_field_dragged_away_and_back_writes_nothing() {
    let (simulator, _directory, mut harness) = open_eq_with(SimulatedModel::Kh120Ii, |simulator| {
        let mut boosts = vec![0.0; 10];
        boosts[1] = 1.234567;
        simulator.set_value("audio/out/eq2/boost", json!(boosts));
    });
    let field = harness
        .query_all_by_role_and_label(Role::SpinButton, BOOST_LABEL)
        .nth(1)
        .expect("band 2's boost")
        .rect()
        .center();
    harness.drag_at(field);
    for offset in [10.0, 30.0, 10.0, 0.0] {
        harness.hover_at(field + egui::vec2(offset, 0.0));
        harness.step();
    }
    harness.drop_at(field);
    harness.run_steps(3);
    barrier(&simulator);
    let written = sets(&simulator, BOOST_POINTER);
    assert!(written.is_empty(), "{written:?}");
}

/// A refusal belongs to the EQ it was written to: it stood on under another EQ's tab.
#[test]
fn a_refusal_goes_with_a_switch_to_another_eq() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    harness
        .query_all_by_role_and_label(Role::SpinButton, GAIN_LABEL)
        .next()
        .unwrap()
        .click();
    harness.run_steps(1);
    harness
        .query_all_by_role_and_label(Role::SpinButton, GAIN_LABEL)
        .next()
        .unwrap()
        .type_text("30");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    let range = Refusal::OutOfRange {
        min: -99.0,
        max: 24.0,
        unit: "dB".to_owned(),
    };
    let refusal = texts::describe_refusal(&range);
    harness.get_by_label_contains(&refusal);
    harness.get_by_label("EQ 3").click();
    harness.run_steps(3);
    assert!(harness.query_by_label_contains(&refusal).is_none());
}

/// An undo from the EQ window is a write too: an older refusal goes with it.
#[test]
fn a_refusal_goes_with_an_undo_in_the_eq_window() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(&mut harness, point, egui::vec2(0.0, -40.0));
    wait_until(&mut harness, "the band write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
    });
    writes_answered(&mut harness, &simulator);
    harness
        .query_all_by_role_and_label(Role::SpinButton, GAIN_LABEL)
        .next()
        .unwrap()
        .click();
    harness.run_steps(1);
    harness
        .query_all_by_role_and_label(Role::SpinButton, GAIN_LABEL)
        .next()
        .unwrap()
        .type_text("30");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    let range = Refusal::OutOfRange {
        min: -99.0,
        max: 24.0,
        unit: "dB".to_owned(),
    };
    let refusal = texts::describe_refusal(&range);
    harness.get_by_label_contains(&refusal);
    harness
        .get_by_role_and_label(Role::Button, texts::UNDO.get())
        .click();
    wait_until(&mut harness, "the band written back", |_| {
        sets(&simulator, BOOST_POINTER).len() == 2
    });
    harness.run_steps(2);
    assert!(harness.query_by_label_contains(&refusal).is_none());
}

/// Leaving a table field by clicking another EQ's tab writes the value to the EQ it was typed in.
#[test]
fn a_value_typed_before_switching_the_eq_goes_to_the_eq_it_was_typed_in() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    harness
        .query_all_by_role_and_label(Role::SpinButton, BOOST_LABEL)
        .nth(1)
        .expect("band 2's boost")
        .click();
    harness.run_steps(1);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness
        .query_all_by_role_and_label(Role::SpinButton, BOOST_LABEL)
        .nth(1)
        .unwrap()
        .type_text("3");
    harness.run_steps(1);
    harness.get_by_label("EQ 3").click();
    harness.run_steps(3);
    wait_until(&mut harness, "a boost write", |_| {
        !sets(&simulator, BOOST_POINTER).is_empty()
            || !sets(&simulator, "/audio/out/eq3/boost").is_empty()
    });
    barrier(&simulator);
    assert!(sets(&simulator, "/audio/out/eq3/boost").is_empty());
    assert_eq!(sets(&simulator, BOOST_POINTER).len(), 1);
}

fn saved_eq_presets(directory: &tempfile::TempDir) -> Vec<(String, usize)> {
    neumann_control_core::settings::load(&directory.path().join(SETTINGS_FILE))
        .eq_presets
        .iter()
        .map(|preset| (preset.name.clone(), preset.bands))
        .collect()
}

/// A preset of another band count is not offered in this EQ's load dialog, so saving one of
/// the same name here must not silently replace it.
#[test]
fn an_eq_preset_of_another_band_count_keeps_its_name() {
    let (_simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    save_eq_preset(&mut harness, "Warm");
    harness.get_by_label("EQ 3").click();
    harness.run_steps(2);
    save_eq_preset(&mut harness, "Warm");
    assert_eq!(saved_eq_presets(&directory).len(), 2);
}

#[test]
fn saving_an_eq_preset_under_a_taken_name_says_it_replaces() {
    let (_simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    save_eq_preset(&mut harness, "Warm");
    type_eq_preset_name(&mut harness, "Warm");
    // The typed name reaches the window's state after the frame that drew it.
    harness.run_steps(1);
    harness.get_by_label(texts::PRESET_REPLACES.get());
    harness.get_by_label(texts::REPLACE_PRESET.get()).click();
    harness.run_steps(3);
    assert_eq!(saved_eq_presets(&directory), vec![("Warm".to_owned(), 10)]);
}

#[test]
fn deleting_an_eq_preset_asks_first() {
    let (_simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    save_eq_preset(&mut harness, "Warm");
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness
        .get_by_label(&texts::eq_preset_entry("Warm", 10))
        .click();
    harness.run_steps(6);
    harness.get_by_label(texts::DELETE_PRESET.get()).click();
    harness.run_steps(3);
    harness.get_by_label(&texts::delete_question("Warm"));
    assert_eq!(saved_eq_presets(&directory).len(), 1);
    harness.get_by_label(texts::DELETE_PRESET.get()).click();
    harness.run_steps(3);
    assert!(saved_eq_presets(&directory).is_empty());
}

/// Of two stored presets the one chosen is the one deleted, not the first in the list.
#[test]
fn the_chosen_of_two_eq_presets_is_deleted() {
    let (_simulator, directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    save_eq_preset(&mut harness, "Bright");
    save_eq_preset(&mut harness, "Warm");
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_PRESET_LOAD.get())
        .click();
    harness.run_steps(3);
    harness
        .get_by_label(&texts::eq_preset_entry("Warm", 10))
        .click();
    harness.run_steps(6);
    harness.get_by_label(texts::DELETE_PRESET.get()).click();
    harness.run_steps(3);
    harness.get_by_label(texts::DELETE_PRESET.get()).click();
    harness.run_steps(3);
    assert_eq!(saved_eq_presets(&directory), [("Bright".to_owned(), 10)]);
}

/// The KH 750's crossovers lie side by side, one per input: its sum is drawn per input.
#[test]
fn the_kh750_sum_is_drawn_per_input() {
    let (_simulator, _directory, harness) = open_eq(SimulatedModel::Kh750);
    harness.get_by_label(&texts::eq_input_sum("A"));
    harness.get_by_label(&texts::eq_input_sum("B"));
    assert!(harness.query_by_label(texts::EQ_SUM.get()).is_none());
}

#[test]
fn a_monitor_has_one_sum() {
    let (_simulator, _directory, harness) = open_eq(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::EQ_SUM.get());
}

/// "EQ 2 Band 2" is on every output of a KH 750: the history names the output too.
#[test]
fn the_history_names_the_output_of_a_kh750_eq_change() {
    let (simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh750);
    let point = harness.get_by_label(&texts::eq_band(2)).rect().center();
    drag(&mut harness, point, egui::vec2(0.0, -40.0));
    wait_until(&mut harness, "the band write", |_| {
        simulator.requests().iter().any(|request| {
            request
                .pointer(BOOST_POINTER)
                .is_some_and(|value| !value.is_null())
        })
    });
    close_eq(&mut harness);
    harness.run_steps(2);
    harness.get_by_label(texts::HISTORY.get()).click();
    harness.run_steps(2);
    harness.get_by_label_contains(texts::EQ_OUTPUT_SUBWOOFER.get());
}

/// The KH 750 has an EQ 2 on each of its three outputs: the suggested file name tells them apart.
#[test]
fn an_eq_export_of_a_kh750_names_the_output() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh750);
    let files = FakeFiles::default();
    use_files(&mut harness, &files);
    harness
        .get_by_role_and_label(Role::Button, texts::EQ_EXPORT.get())
        .click();
    harness.run_steps(2);
    let suggested = files.suggested.lock().unwrap().clone();
    assert_eq!(suggested.len(), 1);
    assert!(
        suggested[0].contains(texts::EQ_OUTPUT_SUBWOOFER.get()),
        "{suggested:?}"
    );
}

/// The type choice of each band is named by its band, as its column title says it.
#[test]
fn each_bands_type_choice_is_named() {
    let (_simulator, _directory, harness) = open_eq(SimulatedModel::Kh120Ii);
    harness.get_by_role_and_label(Role::ComboBox, &texts::eq_band_leaf(1, "Typ"));
}

/// Bands that do not fit below each other go into a column to the right while the window has
/// room there, instead of all of them scrolling in one narrow column.
#[test]
fn bands_that_do_not_fit_below_go_into_a_column_to_the_right() {
    let (_simulator, _directory, mut harness) = open_eq(SimulatedModel::Kh120Ii);
    harness.get_by_label("EQ 3").click();
    harness.run_steps(4);
    let type_of = |band: usize| {
        harness
            .get_by_role_and_label(Role::ComboBox, &texts::eq_band_leaf(band, "Typ"))
            .rect()
    };
    let (first, last) = (type_of(1), type_of(20));
    assert!(last.left() > first.right(), "{last:?} beside {first:?}");
    assert!(
        last.top() < first.top() + 300.0,
        "{last:?} near the top, not scrolled below"
    );
}
