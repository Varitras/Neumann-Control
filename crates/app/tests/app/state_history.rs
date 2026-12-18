//! The device panel's state history: the band of warnings, standby and unreachable, its
//! hover text, and the event list under it, for every model.

use crate::support::*;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::panel_tabs::PanelTab;
use neumann_control_app::texts;
use neumann_control_core::simulator::{SimulatedModel, Simulator};
use serde_json::json;

const WARNING: &str = "OVERTEMPERATURE";

fn device_tab(
    model: SimulatedModel,
) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    let (simulator, directory, mut harness) = connected_speaker(model);
    open_panel_on(&mut harness, device_name(model), PanelTab::Device);
    (simulator, directory, harness)
}

fn warned(simulator: &Simulator, harness: &mut Harness<'static, NeumannApp>) {
    simulator.set_value("warnings", json!([WARNING]));
    let row = texts::state_warning(&[WARNING.to_owned()]);
    wait_until(harness, "the warning in the event list", |harness| {
        harness.query_by_label(&row).is_some()
    });
}

/// It was hidden for a model without a temperature, although its warnings were recorded.
#[test]
fn the_kh120_device_tab_shows_the_state_history() {
    let (_simulator, _directory, harness) = device_tab(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::STATE_TREND.get());
}

#[test]
fn a_warning_shows_in_the_event_list_with_its_text() {
    let (simulator, _directory, mut harness) = device_tab(SimulatedModel::Kh120Ii);
    warned(&simulator, &mut harness);
}

/// The band tells the time and, inside a warning, the speaker's own text when hovered.
#[test]
fn hovering_a_warning_shows_its_time_and_text() {
    let (simulator, _directory, mut harness) = device_tab(SimulatedModel::Kh750);
    warned(&simulator, &mut harness);
    let band = harness.get_by_label(texts::STATE_TREND.get()).rect();
    harness.hover_at(egui::pos2(band.right() - 1.0, band.center().y));
    // The clock time differs by machine; the rest of the hover text is fixed.
    let hover = texts::state_hover("", 0, &texts::state_warning(&[WARNING.to_owned()]));
    wait_until(
        &mut harness,
        "the tooltip with time and warning",
        |harness| {
            harness
                .query_by_label_contains(hover.trim_start())
                .is_some()
        },
    );
}

/// The panel closes while the speaker cannot be reached; back again, its list names the gap
/// (the legend names "unreachable" too, so the list adds a second one).
#[test]
fn a_speaker_back_after_a_gap_shows_unreachable_in_the_event_list() {
    let model = SimulatedModel::Kh120Ii;
    let (simulator, _directory, mut harness) = connected_speaker(model);
    let address = simulator.address();
    simulator.stop();
    wait_for_label(&mut harness, texts::UNREACHABLE.get());
    let _back = Simulator::start_on(model, address).unwrap();
    wait_until(&mut harness, "reachable again", |harness| {
        harness.query_by_label(texts::UNREACHABLE.get()).is_none()
    });
    open_panel_on(&mut harness, device_name(model), PanelTab::Device);
    let unreachable = harness
        .query_all_by_label(texts::STATE_UNREACHABLE.get())
        .count();
    assert_eq!(unreachable, 2, "legend and one event");
    // Reachable is a colour of its own on the band, so the legend names it.
    assert!(harness
        .query_by_label(texts::STATE_REACHABLE.get())
        .is_some());
}
