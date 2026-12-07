//! The settings presets on the app side: the open dialog, saving into the settings file, and
//! writing a loaded preset in one frame, so the history files it as one entry.

use eframe::egui::{Id, Ui, Vec2, ViewportId};
use neumann_control_core::catalog::Catalog;
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

use super::window_places::WindowKind;
use super::NeumannApp;
use crate::display::shown_value;
use crate::paths;
use crate::presets::{capture, chosen_by_default, plan, presettable, saved_value};
use crate::state::SpeakerKey;
use crate::texts;
use crate::views::preset_dialog::{
    self, Changes, ComparedChange, LoadAction, LoadView, SaveAction, SaveContents, SaveRow,
};
use crate::writes::{self, Intent};

const PRESET_WINDOW_ID: &str = "preset_window";

/// The preset dialogs' window: one at a time, saving or loading.
fn preset_viewport() -> ViewportId {
    ViewportId::from_hash_of(Id::unique(PRESET_WINDOW_ID))
}

impl PresetDialog {
    pub(super) fn rename_speaker(&mut self, before: &SpeakerKey, after: &SpeakerKey) {
        let (PresetDialog::Save { key, .. } | PresetDialog::Load { key, .. }) = self;
        if *key == *before {
            *key = after.clone();
        }
    }
}

pub(super) enum PresetDialog {
    Save {
        key: SpeakerKey,
        name: String,
        chosen: Vec<SscPath>,
    },
    Load {
        key: SpeakerKey,
        selected: Option<usize>,
        /// While the selected preset's deletion is being confirmed.
        deleting: bool,
    },
}

impl NeumannApp {
    pub(super) fn open_preset_save(&mut self, key: SpeakerKey) {
        let catalog = Catalog::embedded();
        let Some(speaker) = self
            .speakers
            .iter()
            .find(|speaker| speaker.state.key == key)
        else {
            return;
        };
        let chosen = presettable(catalog, &speaker.state)
            .into_iter()
            .filter(|entry| chosen_by_default(entry))
            .map(|entry| entry.path.clone())
            .collect();
        self.preset_dialog = Some(PresetDialog::Save {
            key,
            name: String::new(),
            chosen,
        });
    }

    pub(super) fn open_preset_load(&mut self, key: SpeakerKey) {
        self.preset_dialog = Some(PresetDialog::Load {
            key,
            selected: None,
            deleting: false,
        });
    }

    /// In a window of its own, so it opens in front of the panel it was asked from.
    pub(super) fn show_preset_dialog(&mut self, ui: &mut Ui) {
        let Some(dialog) = self.preset_dialog.take() else {
            return;
        };
        let context = ui.ctx().clone();
        let now = ui.input(|input| input.time);
        let viewport = preset_viewport();
        let size = Vec2::from(preset_dialog::WINDOW_SIZE);
        let opening = self.opening(&context, viewport, WindowKind::Preset, 0, size);
        let title = match dialog {
            PresetDialog::Save { .. } => texts::SAVE_PRESET_TITLE.get(),
            PresetDialog::Load { .. } => texts::LOAD_PRESET_TITLE.get(),
        };
        // A pass run again draws the dialog as the last one left it; once an action closed it,
        // a further pass draws nothing.
        let mut state = Some(dialog);
        let (_, closed) = preset_dialog::in_window(&context, viewport, opening, title, |ui| {
            state = match state.take()? {
                PresetDialog::Save { key, name, chosen } => self.show_save(ui, key, name, chosen),
                PresetDialog::Load {
                    key,
                    selected,
                    deleting,
                } => self.show_load(ui, key, selected, deleting, now),
            };
            Some(())
        });
        self.remember_place(&context, viewport, WindowKind::Preset);
        self.preset_dialog = state.filter(|_| !closed);
    }

    /// Returns the dialog as it stays open, or `None` when it closed.
    fn show_save(
        &mut self,
        ui: &mut Ui,
        key: SpeakerKey,
        mut name: String,
        mut chosen: Vec<SscPath>,
    ) -> Option<PresetDialog> {
        let catalog = Catalog::embedded();
        let speaker = &self
            .speakers
            .iter()
            .find(|speaker| speaker.state.key == key)?
            .state;
        let entries = presettable(catalog, speaker);
        let rows: Vec<SaveRow> = entries
            .iter()
            .map(|entry| {
                let value = saved_value(speaker, &entry.path);
                SaveRow {
                    label: entry.label(texts::language()).to_owned(),
                    value: value.map_or_else(
                        || texts::UNKNOWN_VALUE.to_owned(),
                        |value| shown_value(entry, value),
                    ),
                    chosen: chosen.contains(&entry.path),
                    unread: value.is_none(),
                }
            })
            .collect();
        let product = speaker.product().to_owned();
        let replacing = self
            .settings
            .presets
            .iter()
            .any(|preset| preset.name == name.trim() && preset.product == product);
        let title = texts::SAVE_PRESET_TITLE.get();
        match preset_dialog::save_body(ui, title, SaveContents::Chosen(&rows), &mut name, replacing)
        {
            SaveAction::None => {}
            SaveAction::Toggle(place, on) => {
                let path = entries[place].path.clone();
                chosen.retain(|known| *known != path);
                if on {
                    chosen.push(path);
                }
            }
            SaveAction::Save => {
                let preset = capture(name.trim(), speaker, &chosen);
                // Listed with their model: one of the same name for another model is another.
                let presets = &mut self.settings.presets;
                presets
                    .retain(|known| known.name != preset.name || known.product != preset.product);
                presets.push(preset);
                self.save_settings();
                return None;
            }
            SaveAction::Cancel => return None,
        }
        Some(PresetDialog::Save { key, name, chosen })
    }

    fn show_load(
        &mut self,
        ui: &mut Ui,
        key: SpeakerKey,
        mut selected: Option<usize>,
        mut deleting: bool,
        now: f64,
    ) -> Option<PresetDialog> {
        let catalog = Catalog::embedded();
        let index = self
            .speakers
            .iter()
            .position(|speaker| speaker.state.key == key)?;
        let names: Vec<String> = self
            .settings
            .presets
            .iter()
            .map(|preset| texts::preset_entry(&preset.name, &preset.product))
            .collect();
        let speaker = &self.speakers[index].state;
        let loading = selected
            .and_then(|place| self.settings.presets.get(place))
            .map(|preset| plan(preset, speaker, catalog))
            .unwrap_or_default();
        let shown = |path: &SscPath, value: Option<&Value>| {
            let entry = paths::catalog_entry(catalog, path);
            match (entry, value) {
                (Some(entry), Some(value)) => shown_value(entry, value),
                _ => texts::UNKNOWN_VALUE.to_owned(),
            }
        };
        let changes: Vec<ComparedChange> = loading
            .changes
            .iter()
            .map(|change| ComparedChange {
                label: paths::setting_label(catalog, &change.path),
                now: shown(&change.path, change.current.as_ref()),
                written: shown(&change.path, Some(&change.preset)),
            })
            .collect();
        // All or nothing, as for EQ presets: a refused value would otherwise leave the preset
        // half written, its message wiped by the next write.
        let gone = writes::connected(speaker).err();
        let gone = gone.map(|refusal| texts::describe_refusal(&refusal));
        let refused = loading.changes.iter().find_map(|change| {
            let refusal = writes::check(speaker, catalog, &change.path, &change.preset).err()?;
            let label = paths::setting_label(catalog, &change.path);
            Some(texts::setting_refusal(
                &label,
                &texts::describe_refusal(&refusal),
            ))
        });
        let refusal = gone.or(refused);
        let skipped: Vec<String> = loading
            .skipped
            .iter()
            .map(|text| match SscPath::parse(text) {
                Ok(path) => paths::setting_label(catalog, &path),
                Err(_) => text.clone(),
            })
            .collect();
        let view = LoadView {
            title: texts::LOAD_PRESET_TITLE.get(),
            presets: &names,
            empty: texts::NO_PRESETS.get(),
            selected,
            changes: Changes::Compared(&changes),
            skipped: &skipped,
            warning: None,
            refusal: refusal.as_deref(),
            deleting: selected
                .filter(|_| deleting)
                .and_then(|place| self.settings.presets.get(place))
                .map(|preset| preset.name.as_str()),
        };
        match preset_dialog::load_body(ui, &view) {
            LoadAction::None => {}
            LoadAction::Select(place) => {
                selected = Some(place);
                deleting = false;
            }
            LoadAction::Write => {
                let ids = self.member_ids();
                for change in loading.changes {
                    let intent = Intent::restoring(&change.path, change.preset);
                    let state = &mut self.speakers[index].state;
                    if let Some(command) = state.request(intent, catalog, now) {
                        self.send_with_links(index, command, catalog, &ids, now);
                    }
                }
                return None;
            }
            LoadAction::Delete => deleting = true,
            LoadAction::CancelDelete => deleting = false,
            LoadAction::ConfirmDelete => {
                deleting = false;
                if let Some(place) = selected.take() {
                    self.settings.presets.remove(place);
                    self.save_settings();
                }
            }
            LoadAction::Close => return None,
        }
        Some(PresetDialog::Load {
            key,
            selected,
            deleting,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn serial(text: &str) -> SpeakerKey {
        SpeakerKey::Serial(text.to_owned())
    }

    fn key_of(dialog: &PresetDialog) -> &SpeakerKey {
        let (PresetDialog::Save { key, .. } | PresetDialog::Load { key, .. }) = dialog;
        key
    }

    /// An open dialog follows its speaker to a new key and ignores another speaker's.
    #[test]
    fn an_open_dialog_follows_its_speakers_new_key_only() {
        let mut dialog = PresetDialog::Load {
            key: serial("A"),
            selected: None,
            deleting: false,
        };
        dialog.rename_speaker(&serial("B"), &serial("C"));
        assert_eq!(key_of(&dialog), &serial("A"));
        dialog.rename_speaker(&serial("A"), &serial("D"));
        assert_eq!(key_of(&dialog), &serial("D"));
    }
}
