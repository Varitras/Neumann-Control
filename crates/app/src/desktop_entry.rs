//! The app's entry in the Linux application menu. Wayland shows a window's icon only through the
//! desktop entry named after the window's app id (winit 0.30 cannot hand the icon over itself),
//! and the app is portable, so it writes the entry only when the user asks for it in the
//! settings. Compiled everywhere so that its tests run on every platform; only Linux offers it.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// Every window's app id: the Wayland app id and the X11 window class. The desktop entry and
/// the icon carry the same name, which is how the desktop finds the icon for the window.
pub const APP_ID: &str = "io.github.varitras.NeumannControl";

/// Title bar and taskbar, and the icon of the menu entry; the executable's own icon comes from
/// `build.rs`.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/brand/icon.png");

/// Tells an entry this app wrote from one of the same name it must not touch.
const MARKER_LINE: &str = "X-Neumann-Control-Entry=true";
const APPLICATIONS_FOLDER: &str = "applications";
/// `ICON_PNG` is 512 by 512 pixels; the icon theme looks for it in the folder of its size.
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

/// The entry as found, compared with what the app would write now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryState {
    Absent,
    Current,
    /// This app's entry, but older or for an executable elsewhere, or its icon is missing.
    OutOfDate,
    /// An entry of the same name the app did not write.
    Foreign,
    Unreadable(String),
    Refused(Refusal),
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

/// The entry's text for `executable`.
pub fn entry_text(executable: &str) -> Result<String, Refusal> {
    let forbidden = |character: char| character.is_control() || character == '%';
    if executable.chars().any(forbidden) {
        return Err(Refusal::ForbiddenCharacter);
    }
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         Comment=Control Neumann KH DSP speakers\n\
         Comment[de]=Neumann-KH-DSP-Lautsprecher steuern\n\
         Exec={exec}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=AudioVideo;Audio;\n\
         StartupWMClass={APP_ID}\n\
         {MARKER_LINE}\n",
        name = crate::texts::WINDOW_TITLE,
        exec = quoted_argument(executable),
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
    quoted.replace('\\', "\\\\")
}

/// The state from what reading the entry and the icon gave, against `wanted`, the entry text the
/// app would write now.
pub fn state_of(entry: io::Result<Vec<u8>>, icon: io::Result<Vec<u8>>, wanted: &str) -> EntryState {
    let entry = match entry {
        Ok(entry) => entry,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return EntryState::Absent,
        Err(error) => return EntryState::Unreadable(error.to_string()),
    };
    if !is_ours(&entry) {
        return EntryState::Foreign;
    }
    let icon = match icon {
        Ok(icon) => icon,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return EntryState::OutOfDate,
        Err(error) => return EntryState::Unreadable(error.to_string()),
    };
    if entry == wanted.as_bytes() && icon == ICON_PNG {
        EntryState::Current
    } else {
        EntryState::OutOfDate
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

    fn not_found() -> io::Result<Vec<u8>> {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }

    fn denied() -> io::Result<Vec<u8>> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    fn wanted() -> String {
        entry_text("/opt/neumann-control/neumann-control").unwrap()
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
        let text = entry_text("/opt/a b/neumann-control").unwrap();
        for line in [
            "Exec=\"/opt/a b/neumann-control\"",
            "Icon=io.github.varitras.NeumannControl",
            "StartupWMClass=io.github.varitras.NeumannControl",
            "X-Neumann-Control-Entry=true",
            "Comment[de]=Neumann-KH-DSP-Lautsprecher steuern",
        ] {
            assert!(text.lines().any(|found| found == line), "{line} in\n{text}");
        }
    }

    #[test]
    fn reserved_characters_are_escaped() {
        let text = entry_text("/t/a\"b$c`d\\e").unwrap();
        let exec = text.lines().find(|line| line.starts_with("Exec=")).unwrap();
        assert_eq!(exec, r#"Exec="/t/a\\"b\\$c\\`d\\\\e""#);
    }

    #[test]
    fn a_percent_or_control_character_is_refused() {
        assert_eq!(entry_text("/t/50%"), Err(Refusal::ForbiddenCharacter));
        assert_eq!(entry_text("/t/a\nb"), Err(Refusal::ForbiddenCharacter));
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
