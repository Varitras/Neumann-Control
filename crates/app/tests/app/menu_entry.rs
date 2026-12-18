//! The application menu entry in Settings → System: what it shows for each state of the entry
//! and what its buttons write.

use std::fs;
use std::path::Path;

use crate::support::*;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::desktop_entry::{self, Places, ICON_PNG};
use neumann_control_app::texts;
use neumann_control_core::settings::SETTINGS_FILE;
use neumann_control_core::simulator::{SimulatedModel, Simulator};

/// A harness whose menu entry goes below `data`.
fn with_menu_entry(
    data: &Path,
) -> (
    Simulator,
    tempfile::TempDir,
    Harness<'static, NeumannApp>,
    Places,
) {
    let (simulator, directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    let places = desktop_entry::places(Some(data.as_os_str()), None).unwrap();
    harness
        .state_mut()
        .set_menu_entry_places(Some(places.clone()));
    (simulator, directory, harness, places)
}

fn open_system(harness: &mut Harness<'static, NeumannApp>) {
    open_settings_tab(harness, texts::SETTINGS_SYSTEM.get());
}

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn shows(harness: &Harness<'static, NeumannApp>, text: &str) -> bool {
    harness.query_by_label(text).is_some()
}

#[test]
fn without_a_data_home_the_system_tab_has_no_menu_entry() {
    let (_simulator, _directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    open_system(&mut harness);
    assert!(!shows(&harness, texts::MENU_ENTRY_ADD.get()));
    assert!(!shows(&harness, texts::MENU_ENTRY_TITLE.get()));
}

/// The button writes outside the settings: it must not save `settings.json` again.
#[test]
fn the_menu_entry_button_writes_the_entry_without_saving_the_settings() {
    let data = tempfile::tempdir().unwrap();
    let (_simulator, directory, mut harness, places) = with_menu_entry(data.path());
    open_system(&mut harness);
    let settings_file = directory.path().join(SETTINGS_FILE);
    let _ = fs::remove_file(&settings_file);
    scroll_to_and_click(&mut harness, texts::MENU_ENTRY_ADD.get());
    harness.run_steps(2);
    assert!(places.entry.is_file());
    assert_eq!(fs::read(&places.icon).unwrap(), ICON_PNG);
    assert!(shows(&harness, texts::MENU_ENTRY_CURRENT.get()));
    assert!(shows(&harness, texts::MENU_ENTRY_WRITTEN.get()));
    harness.key_press(eframe::egui::Key::Escape);
    harness.run_steps(4);
    assert!(!settings_file.exists(), "the settings were saved again");
}

#[test]
fn a_foreign_menu_entry_offers_no_button() {
    let data = tempfile::tempdir().unwrap();
    let (_simulator, _directory, mut harness, places) = with_menu_entry(data.path());
    put(&places.entry, b"[Desktop Entry]\nName=Other\n");
    open_system(&mut harness);
    assert!(shows(&harness, texts::MENU_ENTRY_FOREIGN.get()));
    for button in [
        texts::MENU_ENTRY_ADD,
        texts::MENU_ENTRY_UPDATE,
        texts::MENU_ENTRY_REMOVE,
    ] {
        assert!(!shows(&harness, button.get()), "{}", button.get());
    }
}

#[test]
fn removing_the_menu_entry_from_the_settings() {
    let data = tempfile::tempdir().unwrap();
    let (_simulator, _directory, mut harness, places) = with_menu_entry(data.path());
    desktop_entry::write(&places, &std::env::current_exe().unwrap()).unwrap();
    open_system(&mut harness);
    assert!(shows(&harness, texts::MENU_ENTRY_CURRENT.get()));
    scroll_to_and_click(&mut harness, texts::MENU_ENTRY_REMOVE.get());
    harness.run_steps(2);
    assert!(!places.entry.exists());
    assert!(!places.icon.exists());
    assert!(shows(&harness, texts::MENU_ENTRY_ADD.get()));
    assert!(shows(&harness, texts::MENU_ENTRY_REMOVED.get()));
}

#[test]
fn an_out_of_date_menu_entry_is_updated() {
    let data = tempfile::tempdir().unwrap();
    let (_simulator, _directory, mut harness, places) = with_menu_entry(data.path());
    let elsewhere = data.path().join("elsewhere");
    fs::write(&elsewhere, b"").unwrap();
    desktop_entry::write(&places, &elsewhere).unwrap();
    open_system(&mut harness);
    assert!(shows(&harness, texts::MENU_ENTRY_OUT_OF_DATE.get()));
    scroll_to_and_click(&mut harness, texts::MENU_ENTRY_UPDATE.get());
    harness.run_steps(2);
    assert!(shows(&harness, texts::MENU_ENTRY_CURRENT.get()));
    let current = std::env::current_exe().unwrap();
    assert_eq!(
        desktop_entry::read_state(&places, &current),
        desktop_entry::EntryState::Current
    );
}

#[test]
fn an_unreadable_menu_entry_shows_why_and_offers_no_button() {
    let data = tempfile::tempdir().unwrap();
    let (_simulator, _directory, mut harness, places) = with_menu_entry(data.path());
    fs::create_dir_all(&places.entry).unwrap();
    let error = fs::read(&places.entry).unwrap_err();
    open_system(&mut harness);
    let problem = desktop_entry::Problem::from(&error);
    assert!(shows(&harness, &texts::menu_entry_unreadable(&problem)));
    assert!(!shows(&harness, texts::MENU_ENTRY_ADD.get()));
}

/// The state is read when the settings open, so an entry changed meanwhile shows as it is.
#[test]
fn the_menu_entry_state_is_read_when_the_settings_open() {
    let data = tempfile::tempdir().unwrap();
    let (_simulator, _directory, mut harness, places) = with_menu_entry(data.path());
    open_system(&mut harness);
    assert!(shows(&harness, texts::MENU_ENTRY_ADD.get()));
    harness.key_press(eframe::egui::Key::Escape);
    harness.run_steps(2);
    desktop_entry::write(&places, &std::env::current_exe().unwrap()).unwrap();
    open_system(&mut harness);
    assert!(shows(&harness, texts::MENU_ENTRY_CURRENT.get()));
}

/// The executable cannot be named (here: a data folder whose name holds a line break), but our
/// entry from before can still be removed.
#[cfg(unix)]
#[test]
fn a_refused_executable_still_offers_removing_our_entry() {
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data\nhome");
    let (_simulator, _directory, mut harness, places) = with_menu_entry(&data);
    put(
        &places.entry,
        b"[Desktop Entry]\nX-Neumann-Control-Entry=true\n",
    );
    open_system(&mut harness);
    assert!(shows(&harness, texts::MENU_ENTRY_PATH.get()));
    assert!(!shows(&harness, texts::MENU_ENTRY_ADD.get()));
    scroll_to_and_click(&mut harness, texts::MENU_ENTRY_REMOVE.get());
    harness.run_steps(2);
    assert!(!places.entry.exists());
}
