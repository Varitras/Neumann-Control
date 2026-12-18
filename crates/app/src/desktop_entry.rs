//! The app's entry in the Linux application menu. Wayland shows a window's icon only through the
//! desktop entry named after the window's app id (winit 0.30 cannot hand the icon over itself),
//! and the app is portable, so it writes the entry only when the user asks for it in the
//! settings. Compiled everywhere so that its tests run on every platform; only Linux offers it.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Every window's app id: the Wayland app id and the X11 window class. The desktop finds the
/// window's entry by this name, and through the entry the icon.
pub const APP_ID: &str = "io.github.varitras.NeumannControl";

/// Title bar and taskbar, and the icon of the menu entry; the executable's own icon comes from
/// `build.rs`.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/brand/icon.png");

/// Tells an entry this app wrote from one of the same name it must not touch.
const MARKER_LINE: &str = "X-Neumann-Control-Entry=true";
const APPLICATIONS_FOLDER: &str = "applications";
/// `ICON_PNG` is 512 by 512 pixels: the icon theme's folder of that size, where menus that look
/// icons up by name would find it too.
const ICON_FOLDER: [&str; 4] = ["icons", "hicolor", "512x512", "apps"];
/// Where the data home is when `XDG_DATA_HOME` does not say, below `HOME`.
const DEFAULT_DATA_HOME: [&str; 2] = [".local", "share"];

/// Where the entry and its icon go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub entry: PathBuf,
    pub icon: PathBuf,
}

/// Why no entry can point at the executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not an existing file: replaced while the app runs, as an update does.
    NotAFile,
    NotUnicode,
    /// A control character, or `%`, which the menu would read as a placeholder.
    ForbiddenCharacter,
}

/// A failed file access, kept comparable so the state can hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: io::ErrorKind,
    pub message: String,
}

impl From<&io::Error> for Problem {
    fn from(error: &io::Error) -> Problem {
        Problem {
            kind: error.kind(),
            message: error.to_string(),
        }
    }
}

/// The entry as found, compared with what the app would write now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryState {
    Absent,
    Current,
    /// This app's entry, but older or for an executable elsewhere, or its icon is missing.
    OutOfDate,
    /// An entry of the same name the app did not write.
    Foreign,
    Unreadable(Problem),
    /// No entry can point at the executable; `removable` when one of ours is there.
    Refused {
        refusal: Refusal,
        removable: bool,
    },
}

/// The places below the XDG data home: `xdg_data_home` when it is an absolute path, else
/// `DEFAULT_DATA_HOME` below an absolute `home`. The specification ignores a relative one.
pub fn places(xdg_data_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<Places> {
    let absolute =
        |value: Option<&OsStr>| value.map(PathBuf::from).filter(|path| path.is_absolute());
    let data_home = absolute(xdg_data_home).or_else(|| {
        absolute(home).map(|home| {
            DEFAULT_DATA_HOME
                .iter()
                .fold(home, |path, part| path.join(part))
        })
    })?;
    let icon_folder = ICON_FOLDER
        .iter()
        .fold(data_home.clone(), |path, part| path.join(part));
    Some(Places {
        entry: data_home
            .join(APPLICATIONS_FOLDER)
            .join(format!("{APP_ID}.desktop")),
        icon: icon_folder.join(format!("{APP_ID}.png")),
    })
}

/// The executable's path as the entry can name it.
pub fn checked_executable(executable: &Path) -> Result<&str, Refusal> {
    if !executable.is_file() {
        return Err(Refusal::NotAFile);
    }
    executable.to_str().ok_or(Refusal::NotUnicode)
}

/// The entry's text for `executable` and the icon at `icon`. The icon is named by its path: a
/// running KWin found one added by its theme name only after its own restart. Only `Exec` reads
/// `%` as a placeholder.
pub fn entry_text(executable: &str, icon: &str) -> Result<String, Refusal> {
    let placeholder = executable.contains('%');
    let control = executable.chars().chain(icon.chars()).any(char::is_control);
    if placeholder || control {
        return Err(Refusal::ForbiddenCharacter);
    }
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         Comment={comment}\n\
         Comment[de]={comment_german}\n\
         Exec={exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=AudioVideo;Audio;\n\
         StartupWMClass={APP_ID}\n\
         {MARKER_LINE}\n",
        name = crate::texts::WINDOW_TITLE,
        comment = crate::texts::MENU_ENTRY_COMMENT.english(),
        comment_german = crate::texts::MENU_ENTRY_COMMENT.german(),
        exec = quoted_argument(executable),
        icon = escaped_string(icon),
    ))
}

/// Quoted as the Desktop Entry Specification asks of an `Exec` argument, then escaped as every
/// string value is, which doubles the backslashes the quoting added.
fn quoted_argument(argument: &str) -> String {
    let mut quoted = String::from("\"");
    for character in argument.chars() {
        if matches!(character, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    escaped_string(&quoted)
}

/// Escaped as the specification asks of a string value (control characters are refused before).
fn escaped_string(value: &str) -> String {
    value.replace('\\', "\\\\")
}

/// The state from what reading the entry and the icon gave, against `wanted`, the entry text the
/// app would write now.
pub fn state_of(entry: io::Result<Vec<u8>>, icon: io::Result<Vec<u8>>, wanted: &str) -> EntryState {
    let entry = match entry {
        Ok(entry) => entry,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return EntryState::Absent,
        Err(error) => return EntryState::Unreadable(Problem::from(&error)),
    };
    if !is_ours(&entry) {
        return EntryState::Foreign;
    }
    let icon = match icon {
        Ok(icon) => icon,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return EntryState::OutOfDate,
        Err(error) => return EntryState::Unreadable(Problem::from(&error)),
    };
    if entry == wanted.as_bytes() && icon == ICON_PNG {
        EntryState::Current
    } else {
        EntryState::OutOfDate
    }
}

/// Why the entry was not written or removed.
#[derive(Debug)]
pub enum WriteError {
    Foreign,
    Unreadable(Problem),
    Refused(Refusal),
    Io(io::Error),
}

/// The entry's state on disk for `executable`.
pub fn read_state(places: &Places, executable: &Path) -> EntryState {
    match wanted_text(places, executable) {
        Ok(wanted) => state_of(fs::read(&places.entry), fs::read(&places.icon), &wanted),
        Err(refusal) => EntryState::Refused {
            refusal,
            removable: is_removable(places),
        },
    }
}

/// Writes the icon and the entry for `executable`, unless an entry of the same name is not ours.
pub fn write(places: &Places, executable: &Path) -> Result<(), WriteError> {
    let wanted = wanted_text(places, executable).map_err(WriteError::Refused)?;
    match state_of(fs::read(&places.entry), fs::read(&places.icon), &wanted) {
        EntryState::Foreign => return Err(WriteError::Foreign),
        EntryState::Unreadable(error) => return Err(WriteError::Unreadable(error)),
        EntryState::Refused { refusal, .. } => return Err(WriteError::Refused(refusal)),
        EntryState::Current => return Ok(()),
        EntryState::Absent | EntryState::OutOfDate => {}
    }
    // The icon first: an entry is only ever there with its icon.
    let icon_was_there = places.icon.exists();
    let new_folders = missing_folders(&places.icon);
    if let Err(error) = replace(&places.icon, ICON_PNG) {
        remove_empty_folders(&new_folders);
        return Err(WriteError::Io(error));
    }
    if let Err(error) = replace(&places.entry, wanted.as_bytes()) {
        if !icon_was_there {
            // The entry's error is the one to report; an icon left behind only waits for the
            // next attempt, which overwrites it.
            let _ = fs::remove_file(&places.icon);
            remove_empty_folders(&new_folders);
        }
        return Err(WriteError::Io(error));
    }
    Ok(())
}

/// Removes the entry and its icon, if the entry is ours. An icon that cannot go is only logged:
/// without the entry the menu no longer shows it, and the next write overwrites it.
pub fn remove(places: &Places) -> Result<(), WriteError> {
    let entry = match fs::read(&places.entry) {
        Ok(entry) => entry,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(WriteError::Unreadable(Problem::from(&error))),
    };
    if !is_ours(&entry) {
        return Err(WriteError::Foreign);
    }
    fs::remove_file(&places.entry).map_err(WriteError::Io)?;
    match fs::remove_file(&places.icon) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            log::warn!("menu entry removed, its icon not: {error}");
        }
        _ => {}
    }
    Ok(())
}

/// Whether one of our entries is there to remove, whatever the executable.
pub fn is_removable(places: &Places) -> bool {
    fs::read(&places.entry).is_ok_and(|entry| is_ours(&entry))
}

fn wanted_text(places: &Places, executable: &Path) -> Result<String, Refusal> {
    let icon = places.icon.to_str().ok_or(Refusal::NotUnicode)?;
    entry_text(checked_executable(executable)?, icon)
}

/// `path` with `bytes`, its folders made: written beside it under a hidden name the menu does
/// not read, then renamed, so no half-written file is ever seen.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(folder)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = folder.join(format!(".{name}.tmp"));
    let written = fs::write(&temporary, bytes).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// The folders above `path` that do not exist yet, innermost first.
fn missing_folders(path: &Path) -> Vec<PathBuf> {
    path.ancestors()
        .skip(1)
        .take_while(|folder| !folder.as_os_str().is_empty() && !folder.exists())
        .map(Path::to_path_buf)
        .collect()
}

/// Removes `folders`, innermost first, as long as they are empty; one that holds anything stays.
fn remove_empty_folders(folders: &[PathBuf]) {
    for folder in folders {
        if fs::remove_dir(folder).is_err() {
            return;
        }
    }
}

fn is_ours(entry: &[u8]) -> bool {
    String::from_utf8_lossy(entry)
        .lines()
        .any(|line| line.trim() == MARKER_LINE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY_NAME: &str = "io.github.varitras.NeumannControl.desktop";
    const ICON_NAME: &str = "io.github.varitras.NeumannControl.png";
    const ICON_PATH: &str = "/data/icons/io.github.varitras.NeumannControl.png";

    fn not_found() -> io::Result<Vec<u8>> {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }

    fn denied() -> io::Result<Vec<u8>> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    fn wanted() -> String {
        entry_text("/opt/neumann-control/neumann-control", ICON_PATH).unwrap()
    }

    #[test]
    fn places_prefer_an_absolute_xdg_data_home() {
        let data = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let places = places(Some(data.path().as_os_str()), Some(home.path().as_os_str())).unwrap();
        assert_eq!(
            places.entry,
            data.path().join("applications").join(ENTRY_NAME)
        );
        assert_eq!(
            places.icon,
            data.path()
                .join("icons")
                .join("hicolor")
                .join("512x512")
                .join("apps")
                .join(ICON_NAME)
        );
    }

    #[test]
    fn a_relative_or_empty_data_home_falls_back_to_home() {
        let home = tempfile::tempdir().unwrap();
        let share = home.path().join(".local").join("share");
        for data_home in ["relative", ""] {
            let places =
                places(Some(OsStr::new(data_home)), Some(home.path().as_os_str())).unwrap();
            assert_eq!(places.entry, share.join("applications").join(ENTRY_NAME));
        }
    }

    #[test]
    fn no_absolute_home_gives_no_places() {
        assert_eq!(places(None, None), None);
        assert_eq!(places(None, Some(OsStr::new("relative"))), None);
    }

    #[test]
    fn the_entry_quotes_the_executable() {
        let text = entry_text("/opt/a b/neumann-control", ICON_PATH).unwrap();
        for line in [
            "Exec=\"/opt/a b/neumann-control\"",
            "Icon=/data/icons/io.github.varitras.NeumannControl.png",
            "StartupWMClass=io.github.varitras.NeumannControl",
            "X-Neumann-Control-Entry=true",
            "Comment[de]=Neumann-KH-DSP-Lautsprecher steuern",
        ] {
            assert!(text.lines().any(|found| found == line), "{line} in\n{text}");
        }
    }

    #[test]
    fn reserved_characters_are_escaped() {
        let text = entry_text("/t/a\"b$c`d\\e", ICON_PATH).unwrap();
        let exec = text.lines().find(|line| line.starts_with("Exec=")).unwrap();
        assert_eq!(exec, r#"Exec="/t/a\\"b\\$c\\`d\\\\e""#);
    }

    /// A running KWin found an icon added by its theme name only after its own restart, one
    /// named by its path at once.
    #[test]
    fn the_icon_is_named_by_its_path() {
        let text = entry_text("/t/app", "/data/a\\b.png").unwrap();
        assert!(
            text.lines().any(|line| line == "Icon=/data/a\\\\b.png"),
            "{text}"
        );
    }

    #[test]
    fn a_percent_or_control_character_is_refused() {
        assert_eq!(
            entry_text("/t/50%", ICON_PATH),
            Err(Refusal::ForbiddenCharacter)
        );
        assert_eq!(
            entry_text("/t/a\nb", ICON_PATH),
            Err(Refusal::ForbiddenCharacter)
        );
        assert_eq!(
            entry_text("/t/app", "/data/a\nb.png"),
            Err(Refusal::ForbiddenCharacter)
        );
    }

    #[test]
    fn a_replaced_executable_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let replaced = folder.path().join("neumann-control (deleted)");
        assert_eq!(checked_executable(&replaced), Err(Refusal::NotAFile));
        let present = folder.path().join("neumann-control");
        std::fs::write(&present, b"").unwrap();
        assert_eq!(checked_executable(&present), Ok(present.to_str().unwrap()));
    }

    /// A data home and an executable in a temporary folder.
    struct Setup {
        _folder: tempfile::TempDir,
        places: Places,
        executable: PathBuf,
    }

    fn setup() -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let places = places(Some(folder.path().join("data").as_os_str()), None).unwrap();
        let executable = folder.path().join("neumann-control");
        std::fs::write(&executable, b"").unwrap();
        Setup {
            _folder: folder,
            places,
            executable,
        }
    }

    fn put(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn writing_creates_entry_and_icon_with_their_folders() {
        let setup = setup();
        write(&setup.places, &setup.executable).unwrap();
        assert_eq!(std::fs::read(&setup.places.icon).unwrap(), ICON_PNG);
        let text = std::fs::read_to_string(&setup.places.entry).unwrap();
        assert_eq!(
            text,
            entry_text(
                setup.executable.to_str().unwrap(),
                setup.places.icon.to_str().unwrap()
            )
            .unwrap()
        );
        assert_eq!(
            read_state(&setup.places, &setup.executable),
            EntryState::Current
        );
        let applications = setup.places.entry.parent().unwrap();
        assert_eq!(names_in(applications), [ENTRY_NAME]);
    }

    #[test]
    fn a_foreign_entry_is_neither_written_nor_removed() {
        let setup = setup();
        let foreign = b"[Desktop Entry]\nName=Other\n";
        put(&setup.places.entry, foreign);
        put(&setup.places.icon, b"their icon");
        assert_eq!(
            read_state(&setup.places, &setup.executable),
            EntryState::Foreign
        );
        assert!(matches!(
            write(&setup.places, &setup.executable),
            Err(WriteError::Foreign)
        ));
        assert!(matches!(remove(&setup.places), Err(WriteError::Foreign)));
        assert_eq!(std::fs::read(&setup.places.entry).unwrap(), foreign);
        assert_eq!(std::fs::read(&setup.places.icon).unwrap(), b"their icon");
    }

    #[test]
    fn an_out_of_date_entry_is_updated() {
        let setup = setup();
        let moved = setup.executable.with_file_name("moved");
        std::fs::write(&moved, b"").unwrap();
        write(&setup.places, &setup.executable).unwrap();
        assert_eq!(read_state(&setup.places, &moved), EntryState::OutOfDate);
        write(&setup.places, &moved).unwrap();
        assert_eq!(read_state(&setup.places, &moved), EntryState::Current);
    }

    #[test]
    fn a_lone_icon_is_overwritten() {
        let setup = setup();
        put(&setup.places.icon, b"older icon");
        write(&setup.places, &setup.executable).unwrap();
        assert_eq!(std::fs::read(&setup.places.icon).unwrap(), ICON_PNG);
    }

    #[test]
    fn removing_deletes_entry_and_icon() {
        let setup = setup();
        write(&setup.places, &setup.executable).unwrap();
        remove(&setup.places).unwrap();
        assert!(!setup.places.entry.exists());
        assert!(!setup.places.icon.exists());
        assert_eq!(
            read_state(&setup.places, &setup.executable),
            EntryState::Absent
        );
    }

    #[test]
    fn removing_succeeds_without_the_icon() {
        let setup = setup();
        write(&setup.places, &setup.executable).unwrap();
        std::fs::remove_file(&setup.places.icon).unwrap();
        remove(&setup.places).unwrap();
        assert!(!setup.places.entry.exists());
    }

    #[test]
    fn an_unreadable_entry_is_not_written() {
        let setup = setup();
        std::fs::create_dir_all(&setup.places.entry).unwrap();
        assert!(matches!(
            read_state(&setup.places, &setup.executable),
            EntryState::Unreadable(_)
        ));
        assert!(matches!(
            write(&setup.places, &setup.executable),
            Err(WriteError::Unreadable(_))
        ));
        assert!(!setup.places.icon.exists());
    }

    #[test]
    fn a_refused_executable_writes_nothing() {
        let setup = setup();
        let replaced = setup.executable.with_file_name("neumann-control (deleted)");
        assert!(matches!(
            read_state(&setup.places, &replaced),
            EntryState::Refused {
                refusal: Refusal::NotAFile,
                ..
            }
        ));
        assert!(matches!(
            write(&setup.places, &replaced),
            Err(WriteError::Refused(Refusal::NotAFile))
        ));
        assert!(!setup.places.icon.exists());
        assert!(!setup.places.entry.exists());
    }

    #[test]
    fn a_failed_write_leaves_no_new_icon() {
        let setup = setup();
        put(
            setup.places.entry.parent().unwrap(),
            b"a file where the folder belongs",
        );
        assert!(write(&setup.places, &setup.executable).is_err());
        assert!(!setup.places.icon.exists());
        let data_home = setup.places.entry.parent().unwrap().parent().unwrap();
        assert!(
            !data_home.join("icons").exists(),
            "the folders made for the icon stay"
        );
    }

    /// The entry is what the menu shows; an icon that cannot go is overwritten by the next
    /// write, so the removal counts as done.
    #[test]
    fn removing_the_entry_succeeds_when_its_icon_cannot_go() {
        let setup = setup();
        write(&setup.places, &setup.executable).unwrap();
        std::fs::remove_file(&setup.places.icon).unwrap();
        put(&setup.places.icon.join("inside"), b"keeps the folder");
        remove(&setup.places).unwrap();
        assert!(!setup.places.entry.exists());
    }

    #[test]
    fn a_deleted_icon_is_written_again_by_the_update() {
        let setup = setup();
        write(&setup.places, &setup.executable).unwrap();
        std::fs::remove_file(&setup.places.icon).unwrap();
        assert_eq!(
            read_state(&setup.places, &setup.executable),
            EntryState::OutOfDate
        );
        write(&setup.places, &setup.executable).unwrap();
        assert_eq!(std::fs::read(&setup.places.icon).unwrap(), ICON_PNG);
        assert_eq!(
            read_state(&setup.places, &setup.executable),
            EntryState::Current
        );
    }

    /// Removing needs no executable, so a refused one still lets the user take our entry away.
    #[test]
    fn a_refused_executable_still_offers_removing_our_entry() {
        let setup = setup();
        let replaced = setup.executable.with_file_name("neumann-control (deleted)");
        assert_eq!(
            read_state(&setup.places, &replaced),
            EntryState::Refused {
                refusal: Refusal::NotAFile,
                removable: false
            }
        );
        write(&setup.places, &setup.executable).unwrap();
        assert_eq!(
            read_state(&setup.places, &replaced),
            EntryState::Refused {
                refusal: Refusal::NotAFile,
                removable: true
            }
        );
    }

    /// Only `Exec` reads `%` as a placeholder.
    #[test]
    fn a_percent_in_the_icon_path_is_taken() {
        let text = entry_text("/t/app", "/data/50%/icon.png").unwrap();
        assert!(
            text.lines().any(|line| line == "Icon=/data/50%/icon.png"),
            "{text}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_leaves_no_new_icon_and_no_temporary_file() {
        use std::os::unix::fs::PermissionsExt;
        let setup = setup();
        let applications = setup.places.entry.parent().unwrap();
        std::fs::create_dir_all(applications).unwrap();
        std::fs::set_permissions(applications, std::fs::Permissions::from_mode(0o555)).unwrap();
        let result = write(&setup.places, &setup.executable);
        std::fs::set_permissions(applications, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(result, Err(WriteError::Io(_))));
        assert!(!setup.places.icon.exists());
        assert!(names_in(applications).is_empty());
        assert!(names_in(setup.places.icon.parent().unwrap()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_unicode_is_refused() {
        use std::os::unix::ffi::OsStrExt;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(OsStr::from_bytes(b"neumann-\xff"));
        std::fs::write(&path, b"").unwrap();
        assert_eq!(checked_executable(&path), Err(Refusal::NotUnicode));
    }

    #[test]
    fn state_of_reads() {
        let ours = || Ok(wanted().into_bytes());
        let icon = || Ok(ICON_PNG.to_vec());
        assert_eq!(state_of(not_found(), icon(), &wanted()), EntryState::Absent);
        assert_eq!(state_of(ours(), icon(), &wanted()), EntryState::Current);
        let older = wanted().replace("Name=", "Name=Old ");
        assert_eq!(
            state_of(Ok(older.into_bytes()), icon(), &wanted()),
            EntryState::OutOfDate
        );
        assert_eq!(
            state_of(ours(), not_found(), &wanted()),
            EntryState::OutOfDate
        );
        assert_eq!(
            state_of(ours(), Ok(b"other".to_vec()), &wanted()),
            EntryState::OutOfDate
        );
        let foreign = b"[Desktop Entry]\nName=Other\n".to_vec();
        assert_eq!(
            state_of(Ok(foreign), icon(), &wanted()),
            EntryState::Foreign
        );
        assert!(matches!(
            state_of(denied(), icon(), &wanted()),
            EntryState::Unreadable(_)
        ));
        assert!(matches!(
            state_of(ours(), denied(), &wanted()),
            EntryState::Unreadable(_)
        ));
    }
}
