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

#[test]
fn a_lost_speaker_shows_unreachable_in_the_event_list() {
    let (simulator, _directory, mut harness) = device_tab(SimulatedModel::Kh120Ii);
    simulator.stop();
    wait_until(&mut harness, "unreachable in the list", |harness| {
        harness
            .query_by_label(texts::STATE_UNREACHABLE.get())
            .is_some()
    });
}
