//! Words, symbols or both on the buttons: chosen in the settings, every button keeps its word
//! for screen readers.

use crate::support::*;
use eframe::egui::accesskit::Role;
use eframe::egui::{Key, Modifiers};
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

/// Where the window has room, the toolbar shows words and symbols; it fell back to symbols alone
/// already in windows that had room for both (its estimate was a sixth too high).
#[test]
fn the_toolbar_shows_words_with_symbols_where_they_fit() {
    let (_simulator, _directory, mut harness) = desk_with(ButtonLabels::TextAndSymbols);
    harness.set_size(eframe::egui::vec2(1000.0, 700.0));
    // The widest toolbar: with "Dim", which shows while dimmed.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::D);
    wait_for_label(&mut harness, texts::DIM.get());
    harness.run_steps(4);
    let scan = harness
        .get_by_role_and_label(Role::Button, texts::SCAN.get())
        .rect();
    assert!(
        scan.width() > 2.0 * scan.height(),
        "only the symbol: {scan:?}"
    );
}

/// Around the width where words and symbols just fit, no toolbar button runs into another or
/// past the window: the measurement errs on the safe side.
#[test]
fn the_toolbar_never_overlaps_while_falling_back() {
    let (_simulator, _directory, mut harness) = desk_with(ButtonLabels::TextAndSymbols);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::D);
    wait_for_label(&mut harness, texts::DIM.get());
    let names = [
        texts::SCAN.get(),
        texts::ADD_ADDRESS.get(),
        texts::GROUPS.get(),
        texts::CUSTOMIZE_STRIPS.get(),
        texts::DIM.get(),
        texts::COMPACT.get(),
        texts::HISTORY.get(),
        texts::SETTINGS.get(),
        texts::HELP.get(),
    ];
    for width in (860..=1100).step_by(20) {
        harness.set_size(eframe::egui::vec2(width as f32, 700.0));
        harness.run_steps(4);
        let rects: Vec<eframe::egui::Rect> = names
            .iter()
            .map(|name| harness.get_by_role_and_label(Role::Button, name).rect())
            .collect();
        for (index, rect) in rects.iter().enumerate() {
            assert!(rect.right() <= width as f32, "{} at {width}", names[index]);
            for (later, other) in rects.iter().enumerate().skip(index + 1) {
                let message = format!("{} and {} at {width}", names[index], names[later]);
                assert!(!rect.intersects(*other), "{message}");
            }
        }
    }
}

/// The toolbar names no speaker count: the strips show how many there are.
#[test]
fn the_toolbar_shows_no_speaker_count() {
    let (_simulator, _directory, harness) = connected_speaker(SimulatedModel::Kh120Ii);
    assert!(harness.query_by_label("1 Lautsprecher").is_none());
}

/// Short of room, the left buttons (search, address, groups) drop their words first; the right
/// ones keep theirs as long as they fit.
#[test]
fn the_left_buttons_drop_their_words_first() {
    let (_simulator, _directory, mut harness) = desk_with(ButtonLabels::TextAndSymbols);
    let symbol_only = |harness: &Harness<'static, NeumannApp>, name: &str| {
        let rect = harness.get_by_role_and_label(Role::Button, name).rect();
        rect.width() < 2.0 * rect.height()
    };
    let mut left_alone_shortened = false;
    for width in (660..=1100).step_by(20) {
        harness.set_size(eframe::egui::vec2(width as f32, 700.0));
        harness.run_steps(4);
        let left = symbol_only(&harness, texts::SCAN.get());
        let right = symbol_only(&harness, texts::SETTINGS.get());
        assert!(!right || left, "the right side shortened first at {width}");
        left_alone_shortened |= left && !right;
    }
    assert!(left_alone_shortened, "never only the left side shortened");
}
