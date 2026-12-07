//! Words, symbols or both on the buttons: chosen in the settings, every button keeps its word
//! for screen readers.

use crate::support::*;
use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::texts;
use neumann_control_core::settings::{self, ButtonLabels, SETTINGS_FILE};
use neumann_control_core::simulator::{SimulatedModel, Simulator};

fn desk_with(labels: ButtonLabels) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    let (simulator, directory, mut harness) = connected_speaker(SimulatedModel::Kh750);
    let path = directory.path().join(SETTINGS_FILE);
    let mut stored = settings::load(&path);
    stored.desk.button_labels = labels;
    settings::save(&stored, &path).unwrap();
    drop(harness);
    harness = crate::support::harness(path, Vec::new());
    wait_for_initial_read(&mut harness, &simulator);
    (simulator, directory, harness)
}

#[test]
fn the_button_labels_are_chosen_in_the_appearance_settings() {
    let (_simulator, directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    open_settings_tab(&mut harness, texts::THEME.get());
    harness.get_by_label(texts::LABELS_SYMBOLS.get()).click();
    harness.run_steps(2);
    let stored = settings::load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(stored.desk.button_labels, ButtonLabels::Symbols);
}

/// A symbol alone is no name: the strip's switches, EQ, Details and the toolbar's buttons are
/// still found (and read out) by their words.
#[test]
fn buttons_with_symbols_alone_keep_their_words() {
    let (_simulator, _directory, harness) = desk_with(ButtonLabels::Symbols);
    for word in [
        texts::MUTE.get(),
        texts::IDENTIFY.get(),
        texts::EQ.get(),
        texts::DETAILS.get(),
        texts::SCAN.get(),
        texts::ADD_ADDRESS.get(),
        texts::GROUPS.get(),
        texts::SETTINGS.get(),
        texts::HISTORY.get(),
        texts::COMPACT.get(),
        texts::CUSTOMIZE_STRIPS.get(),
    ] {
        assert!(
            harness
                .query_all_by_role_and_label(Role::Button, word)
                .next()
                .is_some(),
            "{word}"
        );
    }
}
