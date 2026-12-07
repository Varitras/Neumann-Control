//! The EQ window's import and export of filter files (Equalizer APO, REW): reading and writing
//! the file here, the format in `eq_file`, the preview and the write as for an EQ preset.

use std::fs;
use std::path::Path;

use neumann_control_core::catalog::Catalog;
use neumann_control_core::files;
use neumann_control_core::settings::EqPreset;
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

use super::eq::PendingImport;
use super::NeumannApp;
use crate::eq::{bands_of, output_group, several_outputs};
use crate::eq_file::{self, Imported, MAX_FILE_BYTES};
use crate::presets::eq_plan;
use crate::texts;

/// Characters Windows does not allow in a file name. The suggested name is made of the model and
/// the EQ's label, which come from the speaker and the catalog and are not checked for them.
const FORBIDDEN_IN_FILE_NAMES: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
const FILE_NAME_REPLACEMENT: char = '-';
const FILE_EXTENSION: &str = "txt";

impl NeumannApp {
    /// Asks for a file and shows what it would change; nothing is written yet.
    pub(super) fn import_eq_file(&mut self, index: usize) {
        let Some(path) = self.file_dialog.open() else {
            return;
        };
        let file = file_name(&path);
        let pending = match self.read_import(index, &path, &file) {
            Ok((imported, notes)) => PendingImport {
                file,
                imported: Some(imported),
                notes,
                refusal: None,
            },
            Err(refusal) => PendingImport {
                file,
                imported: None,
                notes: Vec::new(),
                refusal: Some(refusal),
            },
        };
        let window = &mut self.eq_windows[index];
        window.file_report.clear();
        window.import = Some(pending);
    }

    /// The file as read, checked once against the container, with the notes on what it holds
    /// beyond it.
    fn read_import(
        &self,
        index: usize,
        path: &Path,
        file: &str,
    ) -> Result<(Imported, Vec<String>), String> {
        let text = read_text(path, file)?;
        let imported = eq_file::parse(&text).map_err(|error| texts::eq_import_error(&error))?;
        self.import_preset(index, file, &imported)?;
        let mut notes = Vec::new();
        if !imported.ignored.is_empty() {
            notes.push(texts::eq_import_ignored(&imported.ignored));
        }
        Ok((imported, notes))
    }

    /// The container after the import, from the speaker's values now: the bands the file leaves
    /// out keep what they have at this moment, not when the file was read. Preview and Write
    /// both ask this, so one cannot offer what the other refuses.
    pub(super) fn import_preset(
        &self,
        index: usize,
        file: &str,
        imported: &Imported,
    ) -> Result<EqPreset, String> {
        let current = self
            .chosen_container(index)
            .and_then(|(container, _)| {
                let speaker = self.eq_speaker(index)?;
                bands_of(&speaker.latest_values(), &container)
            })
            .ok_or_else(|| texts::EQ_NOT_REPORTED.get().to_owned())?;
        eq_file::imported_preset(file, imported, &current)
            .map_err(|error| texts::eq_import_error(&error))
    }

    fn import_writes(&self, index: usize, preset: &EqPreset) -> Vec<(SscPath, Value)> {
        let Some((container, _)) = self.chosen_container(index) else {
            return Vec::new();
        };
        let Some(speaker) = self.eq_speaker(index) else {
            return Vec::new();
        };
        eq_plan(preset, &speaker.latest_values(), &container).writes
    }

    /// The previewed import as one history entry; the speaker's values are compared again, so
    /// only what still differs is written.
    pub(super) fn write_eq_import(&mut self, index: usize, now: f64) {
        let Some(pending) = &self.eq_windows[index].import else {
            return;
        };
        let Some(imported) = &pending.imported else {
            return;
        };
        // Refused, the preview stays open and says why.
        let Ok(preset) = self.import_preset(index, &pending.file, imported) else {
            return;
        };
        self.eq_windows[index].import = None;
        let writes = self.import_writes(index, &preset);
        self.write_eq_leaves(index, writes, now);
    }

    /// Asks where to save the chosen container as APO filter lines and says what was left out.
    pub(super) fn export_eq_file(&mut self, index: usize) {
        let Some((suggested, export)) = self.eq_export(index) else {
            return;
        };
        let Some(path) = self.file_dialog.save(&suggested) else {
            return;
        };
        let file = file_name(&path);
        // Replaced whole: a write that breaks off must not cost the user's old filters.
        let report = match files::replace(&path, export.text.as_bytes()) {
            Ok(()) => texts::eq_export_report(&file, &export.notes),
            Err(error) => texts::eq_file_unwritable(&file, &error.to_string()),
        };
        self.eq_windows[index].file_report = report;
    }

    /// The file name to suggest and the export of the chosen container.
    fn eq_export(&self, index: usize) -> Option<(String, eq_file::Export)> {
        let catalog = Catalog::embedded();
        let (container, _) = self.chosen_container(index)?;
        let speaker = self.eq_speaker(index)?;
        let bands = bands_of(&speaker.values, &container)?;
        let product = speaker.product();
        let known = catalog
            .eq_containers(product)
            .into_iter()
            .find(|known| known.path == container);
        let label = known.map_or_else(
            || container.to_string(),
            |known| known.label(texts::language()).to_owned(),
        );
        let label = match (known, several_outputs(catalog, product)) {
            (Some(known), true) => {
                texts::eq_on_output(texts::eq_output(output_group(known)), &label)
            }
            _ => label,
        };
        let suggested = safe_file_name(&format!("{} {label}.{FILE_EXTENSION}", speaker.product()));
        Some((suggested, eq_file::export(&bands, &label)))
    }
}

fn read_text(path: &Path, file: &str) -> Result<String, String> {
    let unreadable = |error: std::io::Error| texts::eq_file_unreadable(file, &error.to_string());
    let size = fs::metadata(path).map_err(unreadable)?.len();
    if size > MAX_FILE_BYTES {
        return Err(texts::EQ_FILE_TOO_LARGE.get().to_owned());
    }
    let bytes = fs::read(path).map_err(unreadable)?;
    // Filter files are ASCII; an editor's other code page must not refuse the whole file.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
        .into_owned()
}

fn safe_file_name(name: &str) -> String {
    name.chars()
        .map(|character| {
            if FORBIDDEN_IN_FILE_NAMES.contains(&character) {
                return FILE_NAME_REPLACEMENT;
            }
            character
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file far larger than any filter list is refused before it is read.
    #[test]
    fn a_file_over_the_limit_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("huge.txt");
        let size = usize::try_from(MAX_FILE_BYTES).unwrap() + 1;
        fs::write(&path, vec![b'#'; size]).unwrap();
        assert_eq!(
            read_text(&path, "huge.txt"),
            Err(texts::EQ_FILE_TOO_LARGE.get().to_owned())
        );
    }

    /// A long filter list with comments, as Room EQ Wizard writes one, is far from the limit.
    #[test]
    fn a_filter_file_of_some_kilobytes_is_read() {
        const LONG_FILE_BYTES: usize = 64 * 1024;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("long.txt");
        fs::write(&path, vec![b'#'; LONG_FILE_BYTES]).unwrap();
        assert!(read_text(&path, "long.txt").is_ok());
    }

    #[test]
    fn a_file_of_exactly_the_limit_is_read() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("full.txt");
        let size = usize::try_from(MAX_FILE_BYTES).unwrap();
        fs::write(&path, vec![b'#'; size]).unwrap();
        assert_eq!(
            read_text(&path, "full.txt").map(|text| text.len()),
            Ok(size)
        );
    }

    /// An editor's code page ("Höhen" in Latin-1) costs that character, not the file.
    #[test]
    fn a_file_in_another_code_page_is_still_read() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("latin.txt");
        let mut bytes = b"# H".to_vec();
        bytes.push(0xF6);
        bytes.extend_from_slice(b"hen\nFilter 1: ON PK Fc 100 Hz Gain -3 dB Q 1\n");
        fs::write(&path, bytes).unwrap();
        let text = read_text(&path, "latin.txt").unwrap();
        assert!(text.contains("Filter 1: ON PK Fc 100 Hz"), "{text}");
    }
}
