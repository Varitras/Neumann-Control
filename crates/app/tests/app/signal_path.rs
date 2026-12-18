//! The KH 750's outputs as a picture: the switch beside the columns, the marks that open the EQ
//! window or the editor, and the editor's writes.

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
    click_button(&mut harness, &texts::signal_input_on(1));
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
    assert!(harness
        .query_all_by_label(&phase)
        .all(|node| node.accesskit_node().role() != Role::Button));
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
    click_button(&mut harness, &texts::signal_input_on(1));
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
    wait_until(&mut harness, "the switches greyed", |harness| {
        harness
            .query_all_by_label(&texts::signal_input_on(1))
            .all(|node| node.accesskit_node().is_disabled())
    });
}
