//! The outputs as a picture, for the KH 750 and the monitors: the switch beside the columns, the
//! marks that open the EQ window or the editor, and the editor's writes.

use crate::support::*;
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::panel_tabs::PanelTab;
use neumann_control_app::paths;
use neumann_control_app::signal_path::{Socket, StageKind};
use neumann_control_app::texts;
use neumann_control_app::views::signal_path as signal_path_view;
use neumann_control_core::catalog::Catalog;
use neumann_control_core::settings::{self, OutputsView, SETTINGS_FILE};
use neumann_control_core::simulator::{SimulatedModel, Simulator};
use neumann_control_core::ssc::wire::DeviceError;
use serde_json::json;

/// The KH 750's factory mix (measured), with input B at -6 dB on socket B so one route carries
/// a mark; the simulator's own file has another mix.
fn factory(simulator: &Simulator) {
    simulator.set_value("audio/out/mixer/levels", json!([0.0, 0.0]));
    simulator.set_value("audio/out1/mixer/levels", json!([0.0, -100.0]));
    simulator.set_value("audio/out2/mixer/levels", json!([-100.0, -6.0]));
}

fn outputs_tab(
    model: SimulatedModel,
) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    let (simulator, directory, mut harness) = connected_speaker_with(model, factory);
    wait_for_initial_read(&mut harness, &simulator);
    open_panel_on(&mut harness, device_name(model), PanelTab::Outputs);
    (simulator, directory, harness)
}

fn picture() -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    picture_of(SimulatedModel::Kh750)
}

fn picture_of(
    model: SimulatedModel,
) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    let (simulator, directory, mut harness) = outputs_tab(model);
    harness
        .get_by_label(texts::OUTPUTS_SIGNAL_PATH.get())
        .click();
    harness.run_steps(4);
    (simulator, directory, harness)
}

/// A KH 750 output's name.
fn socket_name(socket: Socket) -> &'static str {
    signal_path_view::socket_name(socket, true)
}

/// A monitor's single output.
fn monitor_output() -> &'static str {
    signal_path_view::socket_name(Socket::Own, false)
}

/// The editor's switch named like the catalog's setting at `text`.
fn click_switch(harness: &mut Harness<'static, NeumannApp>, text: &str) {
    let label = paths::setting_label(Catalog::embedded(), &paths::path(text));
    harness
        .query_all_by_role_and_label(Role::CheckBox, &label)
        .last()
        .unwrap_or_else(|| panic!("no switch {label}"))
        .click();
    harness.run_steps(4);
}

fn click_button(harness: &mut Harness<'static, NeumannApp>, label: &str) {
    harness
        .query_all_by_role_and_label(Role::Button, label)
        .last()
        .unwrap_or_else(|| panic!("no button {label}"))
        .click();
    harness.run_steps(4);
}

fn selected(harness: &Harness<'static, NeumannApp>, label: &str) -> bool {
    harness
        .query_all_by_label(label)
        .any(|node| node.accesskit_node().toggled() == Some(Toggled::True))
}

#[test]
fn the_kh750_s_outputs_can_be_shown_as_a_picture() {
    let (_simulator, _directory, harness) = picture();
    for socket in Socket::ALL {
        let name = texts::signal_stage(StageKind::Eq, socket_name(socket));
        assert!(harness.query_by_label(&name).is_some(), "{name}");
    }
    assert!(harness
        .query_by_label(&texts::clip_channel(true, "A"))
        .is_some());
}

/// A monitor has no block diagram: its own output with the stages its catalog has, in an order
/// the picture does not claim.
#[test]
fn a_kh120_shows_its_own_picture() {
    let (_simulator, _directory, harness) = picture_of(SimulatedModel::Kh120Ii);
    let mark = |kind| texts::signal_stage(kind, monitor_output());
    for kind in [
        StageKind::Eq,
        StageKind::Delay,
        StageKind::Level,
        StageKind::Polarity,
    ] {
        assert!(harness.query_by_label(&mark(kind)).is_some(), "{kind:?}");
    }
    for kind in [StageKind::Phase, StageKind::Limiter, StageKind::Fir] {
        assert!(harness.query_by_label(&mark(kind)).is_none(), "{kind:?}");
    }
    assert!(harness
        .query_by_label(texts::SIGNAL_PATH_HINT_WITHOUT_DIAGRAM.get())
        .is_some());
}

/// Without crossovers a route opens the output's settings; its polarity switch writes.
#[test]
fn a_monitor_s_route_opens_its_settings() {
    let (simulator, _directory, mut harness) = picture_of(SimulatedModel::Kh120Ii);
    click_button(&mut harness, &texts::signal_route_into(0, monitor_output()));
    click_switch(&mut harness, "audio/out/phaseinversion");
    barrier(&simulator);
    assert_eq!(
        sets(&simulator, &pointer("audio/out/phaseinversion")),
        vec![json!(true)]
    );
}

/// The polarity switch is the monitors'; the KH 750's woofer has none in its settings.
#[test]
fn the_kh750_s_settings_have_no_polarity_switch() {
    let (_simulator, _directory, mut harness) = picture();
    open_editor(&mut harness, Socket::Own);
    let label = paths::setting_label(
        Catalog::embedded(),
        &paths::path("audio/out/phaseinversion"),
    );
    assert!(harness
        .query_all_by_role_and_label(Role::CheckBox, &label)
        .next()
        .is_none());
}

#[test]
fn the_choice_of_the_picture_is_saved() {
    let (_simulator, directory, mut harness) = picture();
    harness.run_steps(2);
    let stored = settings::load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(stored.desk.outputs_view, OutputsView::SignalPath);
}

/// Only the mixes' open entries are routes; input B does not reach socket A.
#[test]
fn the_picture_draws_the_routes_the_mixes_open() {
    let (_simulator, _directory, harness) = picture();
    let route = |input: usize, socket: Socket| {
        harness
            .query_by_label(&texts::signal_route(input, socket_name(socket)))
            .is_some()
    };
    assert!(route(0, Socket::A));
    assert!(route(1, Socket::B));
    assert!(route(0, Socket::Own));
    assert!(route(1, Socket::Own));
    assert!(!route(1, Socket::A));
    assert!(!route(0, Socket::B));
}

#[test]
fn the_eq_mark_opens_the_eq_window_on_that_output() {
    let (_simulator, _directory, mut harness) = picture();
    let mark = texts::signal_stage(StageKind::Eq, socket_name(Socket::Own));
    click_button(&mut harness, &mark);
    wait_until(&mut harness, "the EQ window", |harness| {
        selected(harness, socket_name(Socket::Own)) && selected(harness, "EQ 2")
    });
}

/// The window was open on socket A with a reset question; a route jumps to its crossover and
/// the question goes.
#[test]
fn a_route_opens_its_crossover_also_in_an_open_eq_window() {
    let (_simulator, _directory, mut harness) = picture();
    click_button(
        &mut harness,
        &texts::signal_stage(StageKind::Eq, socket_name(Socket::A)),
    );
    wait_until(&mut harness, "socket A", |harness| {
        selected(harness, socket_name(Socket::A))
    });
    click_button(&mut harness, texts::EQ_RESET.get());
    assert!(
        harness.query_by_label(texts::CANCEL.get()).is_some(),
        "the question"
    );
    click_button(
        &mut harness,
        &texts::signal_route(0, socket_name(Socket::Own)),
    );
    wait_until(&mut harness, "the crossover", |harness| {
        selected(harness, socket_name(Socket::Own)) && selected(harness, "Weiche A")
    });
    assert!(harness.query_by_label(texts::CANCEL.get()).is_none());
}

/// A route's dB mark answers a click wherever it is painted: its edge lay beyond the small
/// target, and a curve passing there opened another crossover.
#[test]
fn a_click_on_the_edge_of_a_db_mark_opens_its_route() {
    let (_simulator, _directory, mut harness) = picture();
    let route = texts::signal_route(1, socket_name(Socket::B));
    let rect = harness.get_by_label(&route).rect();
    assert!(rect.width() > 30.0, "the mark's target {rect:?}");
    let edge = eframe::egui::pos2(rect.left() + 2.0, rect.center().y);
    harness.hover_at(edge);
    for pressed in [true, false] {
        harness.event(eframe::egui::Event::PointerButton {
            pos: edge,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: eframe::egui::Modifiers::NONE,
        });
    }
    harness.run_steps(2);
    wait_until(&mut harness, "the crossover", |harness| {
        selected(harness, socket_name(Socket::B)) && selected(harness, "Weiche B")
    });
}

/// In a narrow panel the picture scrolls sideways; a part reached with Tab is scrolled into
/// view instead of taking the focus out of sight.
#[test]
fn tab_scrolls_a_part_out_of_sight_into_view() {
    let (_simulator, _directory, mut harness) = picture();
    harness.set_size(eframe::egui::vec2(420.0, 900.0));
    harness.run_steps(4);
    let output = socket_name(Socket::B);
    let outside = harness.get_by_label(output).rect();
    let view = harness.get_by_label(texts::SIGNAL_PATH_HINT.get()).rect();
    assert!(
        outside.right() > view.right(),
        "already in view {outside:?} {view:?}"
    );
    harness
        .get_by_label(&texts::clip_channel(true, "B"))
        .focus();
    harness.run_steps(2);
    // From input B past output A to output B.
    for _ in 0..2 {
        harness.key_press(eframe::egui::Key::Tab);
        harness.run_steps(2);
    }
    let focused = harness.get_by_label(output);
    assert!(focused.accesskit_node().is_focused(), "the focus");
    let rect = focused.rect();
    // The hint above the picture is wrapped to the panel's width, short of its edge by at most
    // a word: the box ends near it, not a box width beyond.
    let view = harness.get_by_label(texts::SIGNAL_PATH_HINT.get()).rect();
    let edge = view.right() + rect.width() / 2.0;
    assert!(rect.right() < edge, "out of sight {rect:?} {view:?}");
}

#[test]
fn the_limiter_mark_shows_the_device_tab() {
    let (_simulator, _directory, mut harness) = picture();
    let mark = texts::signal_stage(StageKind::Limiter, socket_name(Socket::Own));
    click_button(&mut harness, &mark);
    harness.run_steps(4);
    assert!(selected(&harness, PanelTab::Device.title().get()));
}

fn open_editor(harness: &mut Harness<'static, NeumannApp>, socket: Socket) {
    click_button(harness, socket_name(socket));
}

#[test]
fn the_editor_mutes_an_output_through_the_write_policy() {
    let (simulator, _directory, mut harness) = picture();
    open_editor(&mut harness, Socket::B);
    click_switch(&mut harness, "audio/out2/mute");
    barrier(&simulator);
    assert_eq!(
        sets(&simulator, &pointer("audio/out2/mute")),
        vec![json!(true)]
    );
}

/// Switching input B on for socket A keeps input A's share as the speaker holds it.
#[test]
fn switching_an_input_on_writes_the_whole_mix() {
    let (simulator, _directory, mut harness) = picture();
    open_editor(&mut harness, Socket::A);
    click_button(
        &mut harness,
        &texts::signal_input_on(1, socket_name(Socket::A)),
    );
    barrier(&simulator);
    assert_eq!(
        sets(&simulator, &pointer("audio/out1/mixer/levels")),
        vec![json!([0.0, 0.0])]
    );
}

#[test]
fn a_mark_with_a_rear_switch_opens_nothing() {
    let (_simulator, _directory, harness) = picture();
    let phase = texts::signal_stage(StageKind::Phase, socket_name(Socket::Own));
    let marks: Vec<Role> = harness
        .query_all_by_label(&phase)
        .map(|node| node.accesskit_node().role())
        .collect();
    assert!(!marks.is_empty(), "the phase mark");
    assert!(marks.iter().all(|role| *role != Role::Button), "{marks:?}");
}

#[test]
fn a_speaker_on_local_answers_in_the_editor() {
    let (simulator, _directory, mut harness) = picture();
    simulator.set_value(paths::CONTROL_MODE, json!("LOCAL"));
    open_editor(&mut harness, Socket::A);
    click_switch(&mut harness, "audio/out1/mute");
    // The strip shows the message too; the second one is the editor's.
    let message = texts::describe_rejection(DeviceError::LOCAL_MODE);
    wait_until(&mut harness, "the refusal in the editor", |harness| {
        harness.query_all_by_label(&message).count() >= 2
    });
}

#[test]
fn the_picture_speaks_english() {
    let (_simulator, _directory, mut harness) = picture();
    texts::set_language(neumann_control_core::settings::Language::English);
    harness.run_steps(4);
    let name = texts::signal_stage(StageKind::Eq, socket_name(Socket::Own));
    assert_eq!(name, "EQ · Subwoofer");
    assert!(harness.query_by_label(&name).is_some());
    texts::set_language(neumann_control_core::settings::Language::German);
}

/// A change in the picture is one entry of the history like a change in the columns.
#[test]
fn ctrl_z_takes_back_a_change_made_in_the_picture() {
    let (simulator, _directory, mut harness) = picture();
    open_editor(&mut harness, Socket::A);
    click_button(
        &mut harness,
        &texts::signal_input_on(1, socket_name(Socket::A)),
    );
    barrier(&simulator);
    harness.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::Z);
    let mix = pointer("audio/out1/mixer/levels");
    wait_until(&mut harness, "the mix written back", |_| {
        sets(&simulator, &mix).len() == 2
    });
    assert_eq!(sets(&simulator, &mix)[1], json!([0.0, -100.0]));
}

/// The woofer's mute is the speaker's mute, which a group links; the sockets' mutes are not.
#[test]
fn the_woofer_s_mute_follows_a_linked_group() {
    let (kh120, kh750, _directory, mut harness) =
        grouped(vec![neumann_control_core::settings::Linkable::Mute]);
    open_panel_on(&mut harness, KH750_DEVICE_NAME, PanelTab::Outputs);
    harness
        .get_by_label(texts::OUTPUTS_SIGNAL_PATH.get())
        .click();
    harness.run_steps(4);
    open_editor(&mut harness, Socket::Own);
    click_switch(&mut harness, paths::MUTE);
    barrier(&kh750);
    wait_until(&mut harness, "the partner muted", |_| {
        sets(&kh120, &pointer(paths::MUTE)) == vec![json!(true)]
    });
}

/// Without a connection the switches are greyed like every field beside them.
#[test]
fn the_input_switches_are_greyed_without_a_connection() {
    let (simulator, _directory, mut harness) = picture();
    open_editor(&mut harness, Socket::A);
    simulator.stop();
    let switch = texts::signal_input_on(1, socket_name(Socket::A));
    wait_until(&mut harness, "the switch greyed", |harness| {
        let nodes: Vec<bool> = harness
            .query_all_by_label(&switch)
            .map(|node| node.accesskit_node().is_disabled())
            .collect();
        !nodes.is_empty() && nodes.iter().all(|disabled| *disabled)
    });
}

/// Every part of the picture and its editors a screen reader or the Tab key reaches has a name;
/// the share fields had none.
#[test]
fn every_part_of_the_picture_has_a_name() {
    let (_simulator, _directory, mut harness) = picture();
    let unnamed = |harness: &Harness<'static, NeumannApp>| -> Vec<Role> {
        let roles = [Role::Button, Role::CheckBox, Role::SpinButton];
        harness
            .root()
            .query_all(egui_kittest::kittest::By::default())
            .map(|node| node.accesskit_node())
            .filter(|node| roles.contains(&node.role()))
            .filter(|node| node.label().is_none_or(|label| label.trim().is_empty()))
            .map(|node| node.role())
            .collect()
    };
    open_editor(&mut harness, Socket::A);
    let output_switch = texts::signal_input_on(1, socket_name(Socket::A));
    assert!(
        harness.query_by_label(&output_switch).is_some(),
        "output editor"
    );
    assert!(unnamed(&harness).is_empty(), "{:?}", unnamed(&harness));
    click_button(&mut harness, &texts::clip_channel(true, "B"));
    // Input B reaches socket B at -6 dB: its share, named after the output.
    assert!(
        harness
            .query_all_by_role_and_label(Role::SpinButton, socket_name(Socket::B))
            .next()
            .is_some(),
        "input editor"
    );
    assert!(unnamed(&harness).is_empty(), "{:?}", unnamed(&harness));
}

/// An arrow key held a changed share until the field lost focus; the click on "aus" took the
/// focus and the held share switched the input on again.
#[test]
fn a_share_being_edited_does_not_undo_switching_its_input_off() {
    let (simulator, _directory, mut harness) = picture();
    open_editor(&mut harness, Socket::A);
    let share = texts::clip_channel(true, "A");
    harness
        .get_by_role_and_label(Role::SpinButton, &share)
        .focus();
    harness.run_steps(2);
    harness.key_press(eframe::egui::Key::ArrowDown);
    harness.run_steps(2);
    click_button(
        &mut harness,
        &texts::signal_input_off(0, socket_name(Socket::A)),
    );
    harness.run_steps(6);
    barrier(&simulator);
    assert_eq!(
        sets(&simulator, &pointer("audio/out1/mixer/levels")),
        vec![json!([-100.0, -100.0])]
    );
}

/// A held share and a click on the other input's switch wrote the mix twice in one action;
/// taking it back restored the first value before last, which left the input on, and asked
/// about a change no one else had made.
#[test]
fn ctrl_z_after_two_writes_to_one_mix_restores_the_mix_of_before() {
    let (simulator, _directory, mut harness) = picture();
    open_editor(&mut harness, Socket::B);
    let share = texts::clip_channel(true, "B");
    harness
        .get_by_role_and_label(Role::SpinButton, &share)
        .focus();
    harness.run_steps(2);
    harness.key_press(eframe::egui::Key::ArrowDown);
    harness.run_steps(2);
    click_button(
        &mut harness,
        &texts::signal_input_on(0, socket_name(Socket::B)),
    );
    harness.run_steps(6);
    barrier(&simulator);
    let mix = pointer("audio/out2/mixer/levels");
    let written = sets(&simulator, &mix);
    assert_eq!(written.len(), 2, "{written:?}");
    harness.key_press_modifiers(eframe::egui::Modifiers::COMMAND, eframe::egui::Key::Z);
    harness.run_steps(4);
    assert_eq!(harness.state().take_back_question(), None);
    wait_until(&mut harness, "the mix written back", |_| {
        sets(&simulator, &mix).len() >= 4
    });
    barrier(&simulator);
    let all = sets(&simulator, &mix);
    assert_eq!(all.last(), Some(&json!([-100.0, -6.0])), "{all:?}");
}

/// The editor belongs to the picture as it is shown. With the keyboard alone (no click
/// elsewhere) the limiter switched to the device tab and back, and the editor of before
/// came back with the picture.
#[test]
fn the_editor_does_not_come_back_with_the_picture() {
    let (_simulator, _directory, mut harness) = picture();
    open_editor(&mut harness, Socket::A);
    assert!(harness
        .query_by_label(texts::SIGNAL_EDITOR_CLOSE.get())
        .is_some());
    let press = |harness: &mut Harness<'static, NeumannApp>, label: &str| {
        harness
            .query_all_by_role_and_label(Role::Button, label)
            .last()
            .unwrap_or_else(|| panic!("no button {label}"))
            .focus();
        harness.run_steps(1);
        harness.key_press(eframe::egui::Key::Enter);
        harness.run_steps(4);
    };
    press(
        &mut harness,
        &texts::signal_stage(StageKind::Limiter, socket_name(Socket::Own)),
    );
    assert!(
        selected(&harness, PanelTab::Device.title().get()),
        "device tab"
    );
    let outputs = PanelTab::Outputs.title().get();
    harness
        .query_all_by_label(outputs)
        .last()
        .expect("the outputs tab")
        .focus();
    harness.run_steps(1);
    harness.key_press(eframe::egui::Key::Enter);
    harness.run_steps(4);
    assert!(selected(&harness, outputs), "outputs tab");
    assert!(harness
        .query_by_label(texts::SIGNAL_EDITOR_CLOSE.get())
        .is_none());
}

/// An inverted phase shows on its mark, to the eye and to a screen reader, not only when
/// pointing at it.
#[test]
fn an_inverted_phase_lights_its_mark() {
    let model = SimulatedModel::Kh120Ii;
    let (simulator, _directory, mut harness) = connected_speaker_with(model, |simulator| {
        simulator.set_value("audio/out/phaseinversion", json!(true));
    });
    wait_for_initial_read(&mut harness, &simulator);
    open_panel_on(&mut harness, device_name(model), PanelTab::Outputs);
    harness
        .get_by_label(texts::OUTPUTS_SIGNAL_PATH.get())
        .click();
    harness.run_steps(4);
    let mark = texts::signal_stage(StageKind::Polarity, monitor_output());
    let toggled = |harness: &Harness<'static, NeumannApp>| {
        harness.get_by_label(&mark).accesskit_node().toggled()
    };
    assert_eq!(toggled(&harness), Some(Toggled::True));
    simulator.set_value("audio/out/phaseinversion", json!(false));
    wait_until(&mut harness, "the mark off", |harness| {
        toggled(harness) == Some(Toggled::False)
    });
}

/// A path the speaker answers 404 for has no mark, as its field is left out of the editor.
#[test]
fn a_path_the_speaker_lacks_has_no_mark() {
    let (simulator, directory, harness) = {
        let (simulator, directory, mut harness) =
            connected_speaker_with(SimulatedModel::Kh120Ii, |simulator| {
                simulator.remove_value("audio/out/phaseinversion");
            });
        wait_for_initial_read(&mut harness, &simulator);
        open_panel_on(
            &mut harness,
            device_name(SimulatedModel::Kh120Ii),
            PanelTab::Outputs,
        );
        harness
            .get_by_label(texts::OUTPUTS_SIGNAL_PATH.get())
            .click();
        harness.run_steps(4);
        (simulator, directory, harness)
    };
    let mark = |kind| texts::signal_stage(kind, monitor_output());
    assert!(harness.query_by_label(&mark(StageKind::Level)).is_some());
    assert!(harness.query_by_label(&mark(StageKind::Polarity)).is_none());
    drop((simulator, directory));
}

/// A mix that is not two numbers is unknown, not "every input off".
#[test]
fn an_unknown_mix_is_shown_as_unknown() {
    let (simulator, _directory, mut harness) = picture();
    simulator.set_value("audio/out/mixer/levels", json!("broken"));
    let unknown = texts::signal_mix_unknown(socket_name(Socket::Own));
    wait_until(&mut harness, "the unknown mix", |harness| {
        harness.query_by_label(&unknown).is_some()
    });
}

/// The woofer's level is the strip's: written as a level, so a group linking the level follows.
#[test]
fn the_woofer_s_level_follows_a_linked_group() {
    let (kh120, kh750, _directory, mut harness) =
        grouped(vec![neumann_control_core::settings::Linkable::Level]);
    open_panel_on(&mut harness, KH750_DEVICE_NAME, PanelTab::Outputs);
    harness
        .get_by_label(texts::OUTPUTS_SIGNAL_PATH.get())
        .click();
    harness.run_steps(4);
    open_editor(&mut harness, Socket::Own);
    let level = paths::setting_label(Catalog::embedded(), &paths::path(paths::OUTPUT_LEVEL));
    let field = harness.get_by_role_and_label(Role::SpinButton, &level);
    field.click();
    harness.run_steps(1);
    harness
        .get_by_role_and_label(Role::SpinButton, &level)
        .type_text("90");
    harness.key_press(eframe::egui::Key::Enter);
    harness.run_steps(4);
    barrier(&kh750);
    wait_until(&mut harness, "the partner's level", |_| {
        level_sets(&kh120).contains(&90.0)
    });
    barrier(&kh120);
    assert_eq!(level_sets(&kh750), vec![90.0]);
    assert_eq!(level_sets(&kh120), vec![90.0]);
}
