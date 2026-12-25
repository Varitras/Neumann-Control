//! The app's UI strings in German and English, side by side so that no text lacks a translation.
//! Not here: group titles (`catalog::Group::title`), entry labels and units (`paths.toml`), and
//! the separators that format device values in the panel and "Alle Werte" (`all_values`,
//! `display`); the history's own value line is here (`history_value`). Log texts stay English
//! and never come from here.

use std::cell::Cell;
use std::fmt;

use eframe::egui::{RichText, WidgetText};
use neumann_control_core::address::AddressError;
use neumann_control_core::catalog::{Group, ValueError};
use neumann_control_core::settings::{Language, LoadOutcome};
use neumann_control_core::ssc::wire::DeviceError;
use serde_json::Value;

use crate::eq_file::{ExportNote, ImportError, LineProblem, Parameter};
use crate::signal_path::StageKind;
use crate::state::{Message, ScanFailure};
use crate::trend::whole_minutes;
use crate::writes::Refusal;

thread_local! {
    /// UI texts are only read on the UI thread; per thread rather than per process so that UI
    /// tests running in parallel each keep their own language.
    static LANGUAGE: Cell<Language> = const { Cell::new(Language::German) };
}

/// The language every text of this thread is read in from now on.
pub fn set_language(language: Language) {
    LANGUAGE.with(|current| current.set(language));
}

pub fn language() -> Language {
    LANGUAGE.with(Cell::get)
}

fn pick<T>(german: T, english: T) -> T {
    match language() {
        Language::German => german,
        Language::English => english,
    }
}

/// A number as written in the language: a decimal comma in German, a point in English. Typed
/// values accept both (`gesture::typed_value`).
pub fn number_text(text: String) -> String {
    // A value that shows as zero has no sign: the speakers report -0.0, and -0.04 rounds to "-0.0".
    let shows_zero = text.strip_prefix('-').is_some_and(|rest| {
        rest.chars()
            .all(|character| character == '0' || character == '.')
    });
    let text = if shows_zero {
        text[1..].to_owned()
    } else {
        text
    };
    match language() {
        Language::German => text.replace('.', ","),
        Language::English => text,
    }
}

pub fn one_decimal(value: f64) -> String {
    number_text(format!("{value:.1}"))
}

pub fn two_decimals(value: f64) -> String {
    number_text(format!("{value:.2}"))
}

pub fn three_decimals(value: f64) -> String {
    number_text(format!("{value:.3}"))
}

/// The shortest text that reads back as exactly `value`.
pub fn number(value: f64) -> String {
    number_text(value.to_string())
}

/// One UI text in both languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Text {
    german: &'static str,
    english: &'static str,
}

impl Text {
    pub const fn new(german: &'static str, english: &'static str) -> Text {
        Text { german, english }
    }

    pub fn german(self) -> &'static str {
        self.german
    }

    pub fn english(self) -> &'static str {
        self.english
    }

    /// The text in the current language.
    pub fn get(self) -> &'static str {
        pick(self.german, self.english)
    }
}

impl fmt::Display for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.get())
    }
}

impl From<Text> for WidgetText {
    fn from(text: Text) -> WidgetText {
        text.get().into()
    }
}

impl From<Text> for RichText {
    fn from(text: Text) -> RichText {
        RichText::new(text.get())
    }
}

impl From<Text> for String {
    fn from(text: Text) -> String {
        text.get().to_owned()
    }
}

pub const WINDOW_TITLE: &str = "Neumann Control";
pub const SCAN: Text = Text::new("Suchen", "Scan");
pub const ADD_ADDRESS: Text = Text::new("+ Adresse", "+ Address");
pub const SCAN_FAILED: Text = Text::new("Suche fehlgeschlagen", "Scan failed");
pub const SETTINGS_NOT_SAVED: Text = Text::new(
    "Einstellungen konnten nicht gespeichert werden",
    "Settings could not be saved",
);
pub const SETTINGS_PARTLY_UNDERSTOOD: Text = Text::new(
    "Einstellungen teils nicht verstanden, Vorgaben genommen; Kopie liegt als .bad daneben",
    "Some settings not understood, defaults taken; a copy is kept as .bad",
);
pub const SETTINGS_SET_ASIDE: Text = Text::new(
    "Einstellungsdatei unlesbar, als .bad beiseitegelegt; Vorgaben genommen",
    "Settings file unreadable, moved aside as .bad; defaults taken",
);
pub const FOLDER_NOT_WRITABLE: Text = Text::new(
    "Programmordner nicht beschreibbar; Einstellungen und Protokoll werden nicht gespeichert",
    "The program folder cannot be written; settings and log are not saved",
);
pub const SETTINGS_NOT_COPIED: Text = Text::new(
    "Einstellungen teils nicht verstanden und nicht gesichert; Änderungen werden nicht gespeichert",
    "Some settings not understood and no copy kept; changes are not saved",
);
pub const SETTINGS_UNTOUCHABLE: Text = Text::new(
    "Einstellungsdatei nicht lesbar; Änderungen werden nicht gespeichert",
    "Settings file cannot be read; changes are not saved",
);
pub const BUTTON_LABELS: Text = Text::new("Beschriftung der Knöpfe", "Button labels");
pub const LABELS_TEXT: Text = Text::new("Text", "Text");
pub const LABELS_BOTH: Text = Text::new("Text und Symbole", "Text and symbols");
pub const LABELS_SYMBOLS: Text = Text::new("Nur Symbole", "Symbols only");
/// The help menu's word beside its symbol; alone the button keeps its "?".
pub const HELP_WORD: Text = Text::new("Hilfe", "Help");
/// The edit button's word beside its symbol; screen readers keep "Züge anpassen".
pub const CUSTOMIZE_WORD: Text = Text::new("Anpassen", "Customize");
pub const RESPONSE_TIME: Text = Text::new("Antwortzeit", "Response time");
pub const RESPONSE_TIME_HINT: Text = Text::new(
    "Mittlere Antwortzeit der Lautsprecher",
    "Average response time of the speakers",
);
pub const NO_SPEAKERS: Text = Text::new("Noch keine Lautsprecher", "No speakers yet");
pub const START_HINT: Text = Text::new(
    "Lautsprecher im selben Netz findet die Suche von selbst.",
    "The search finds speakers on the same network by itself.",
);
pub const START_SCAN: Text = Text::new("Lautsprecher suchen", "Find speakers");
pub const START_ADDRESS: Text = Text::new("Adresse von Hand eingeben", "Enter an address by hand");
pub const NO_SPEAKERS_COMPACT: Text = Text::new(
    "Keine Lautsprecher. „Kompakt“ (Strg+K) führt zurück zum Pult, dort „Suchen“ oder „+ Adresse“.",
    "No speakers. “Compact” (Ctrl+K) goes back to the desk, where “Scan” or “+ Address” add them.",
);

pub const MUTE: Text = Text::new("Stumm", "Mute");
pub const IDENTIFY: Text = Text::new("Ident.", "Ident.");
/// The KH 750's outputs A and B on a strip, beside its own mute.
pub const MUTE_OUTPUT_A: Text = Text::new("Stumm A", "Mute A");
/// "Mute A" and "Mute B" beside the wide "Mute" in a strip's mute bar.
pub const OUTPUT_A_LETTER: Text = Text::new("A", "A");
pub const OUTPUT_B_LETTER: Text = Text::new("B", "B");
pub const MUTE_OUTPUT_B: Text = Text::new("Stumm B", "Mute B");
pub const LEVEL: Text = Text::new("Pegel", "Level");
pub const CLIP: Text = Text::new("Übersteuert", "Clipping");
pub const LED_CONNECTION: Text = Text::new("Verbindung", "Connection");
pub const LED_CLIP: Text = Text::new("Übersteuerung", "Clipping");
pub const LED_WARNING: Text = Text::new("Warnung des Geräts", "Device warning");
pub const LED_LOCAL: Text = Text::new(
    "LOCAL: Schalter hinten, Schreiben gesperrt",
    "LOCAL: rear switch, writing locked",
);
pub const CLOSE: Text = Text::new("Schließen", "Close");
pub const HELP: Text = Text::new("?", "?");
pub const HELP_HINT: Text = Text::new("Hilfe", "Help");
pub const MANUAL: Text = Text::new("Handbuch", "Manual");
pub const WIKI: Text = Text::new("Wiki", "Wiki");
pub const ABOUT: Text = Text::new("Über Neumann Control", "About Neumann Control");
pub const LINK_NOT_OPENED: Text = Text::new(
    "Link konnte nicht geöffnet werden",
    "The link could not be opened",
);
pub const MANUAL_NOT_OPENED: Text = Text::new(
    "Handbuch konnte nicht geöffnet werden",
    "The manual could not be opened",
);
pub const MANUAL_MISSING: Text = Text::new(
    "Handbuch nicht gefunden (neben dem Programm)",
    "Manual not found (next to the program)",
);
pub const LICENCE: Text = Text::new("MIT-Lizenz", "MIT licence");
pub const PROJECT_PAGE: Text = Text::new("Projektseite auf GitHub", "Project page on GitHub");
pub const CHECK_FOR_UPDATES: Text = Text::new("Nach Updates suchen", "Check for updates");
pub const UP_TO_DATE: Text = Text::new("Diese Version ist aktuell.", "This version is up to date.");
pub const NO_RELEASE: Text = Text::new(
    "Noch kein Release veröffentlicht.",
    "No release published yet.",
);
pub const UPDATE_CHECK_FAILED: Text = Text::new(
    "GitHub war nicht erreichbar.",
    "GitHub could not be reached.",
);
pub const UPDATE_CHECK_UNUSABLE: Text = Text::new(
    "GitHub hat geantwortet, die Antwort ließ sich aber nicht auswerten.",
    "GitHub answered, but the answer could not be read.",
);
pub const OPEN_RELEASE_PAGE: Text = Text::new("Release-Seite öffnen", "Open the release page");
pub const ADD_GROUP: Text = Text::new("+ Gruppe", "+ Group");
/// The toolbar button and the title of the window where groups are organised.
pub const GROUPS: Text = Text::new("Gruppen", "Groups");
pub const NO_GROUPS: Text = Text::new("Noch keine Gruppen.", "No groups yet.");
pub const MANAGE_GROUPS: Text = Text::new("Gruppen verwalten…", "Manage groups…");
pub const MOVE_STRIP: Text = Text::new("Verschieben", "Move");
pub const HIDE: Text = Text::new("Ausblenden", "Hide");
pub const SWAP_FOR: Text = Text::new("Tauschen gegen…", "Swap for…");
pub const MOVE_UP: Text = Text::new("Nach oben", "Move up");
pub const MOVE_DOWN: Text = Text::new("Nach unten", "Move down");
pub const MOVE_LEFT: Text = Text::new("Nach links", "Move left");
pub const MOVE_RIGHT: Text = Text::new("Nach rechts", "Move right");
pub const ADD_BUTTON: Text = Text::new("Hinzufügen…", "Add…");
pub const ADD_TO_STRIP: Text = Text::new("Auf den Zug", "Add to strip");
pub const REMOVE_FROM_STRIP: Text = Text::new("Vom Zug nehmen", "Remove from strip");
pub const CUSTOMIZE_STRIPS: Text = Text::new("Züge anpassen", "Customize strips");
pub const DONE: Text = Text::new("Fertig", "Done");
pub const ADD_ELEMENT: Text = Text::new("+ hinzufügen", "+ Add");
pub const DEFAULT_LAYOUT: Text = Text::new("Standard", "Default");
pub const GROUP_NAME: Text = Text::new("Name", "Name");
pub const GROUP_MEMBERS: Text = Text::new("Lautsprecher", "Speakers");
pub const STRIP_COLOR: Text = Text::new("Farbe des Zugs", "Strip colour");
pub const COLOR_DEFAULT: Text = Text::new("Standard", "Default");
pub const COLOR_LIKE_GROUP: Text = Text::new("Wie die Gruppe", "As the group");
pub const COLOR_OFF: Text = Text::new("Keine", "None");
pub const COLOR_OWN: Text = Text::new("Eigene", "Own");
pub const DELETE_GROUP: Text = Text::new("Gruppe löschen", "Delete group");
/// In the group strip's context menu; the dialog asks before it deletes.
pub const DELETE_GROUP_MENU: Text = Text::new("Gruppe löschen…", "Delete group…");
pub const SHOW_GROUP_STRIP: Text = Text::new("Gruppenzug zeigen", "Show group strip");
pub const NEW_GROUP_NAME: Text = Text::new("Gruppe", "Group");
pub const GROUP: Text = Text::new("Gruppe", "Group");
pub const NO_GROUP: Text = Text::new("keine", "none");
pub const LINKED: Text = Text::new("Gekoppelt", "Linked");
pub const COPY_TO_GROUP: Text = Text::new("Für Gruppe übernehmen", "Apply to group");
pub const MASTER: Text = Text::new("Master", "Master");
pub const MASTER_LEVEL: Text = Text::new("Master-Pegel", "Master level");
pub const MUTE_ALL: Text = Text::new("Alle stumm", "Mute all");
pub const HISTORY: Text = Text::new("Verlauf", "History");
pub const HISTORY_TITLE: Text = Text::new("Verlauf dieser Sitzung", "History of this session");
pub const NO_HISTORY: Text = Text::new(
    "Noch keine Änderungen in dieser Sitzung.",
    "No changes in this session yet.",
);
/// Takes a write back, in the history and the EQ window alike.
pub const UNDO: Text = Text::new("Rückgängig", "Undo");
/// A history entry the speaker refused or never got.
pub const NOT_WRITTEN: Text = Text::new("Nicht geschrieben", "Not written");
pub const TAKEN_BACK: Text = Text::new("Zurückgenommen", "Undone");
pub const PARTLY_NOT_WRITTEN: Text = Text::new(
    "Teils nicht geschrieben, sonst zurückgenommen",
    "Partly not written, otherwise undone",
);
pub const BEFORE_UNKNOWN: Text = Text::new(
    "Der Wert vorher ist unbekannt",
    "The value before is unknown",
);
pub const CHANGED_SINCE: Text = Text::new("Seitdem geändert", "Changed since then");
pub const REVERT_ANYWAY: Text = Text::new("Trotzdem rückgängig machen?", "Undo anyway?");
pub const REVERT: Text = Text::new("Trotzdem rückgängig", "Undo anyway");
pub const SWITCH_ON: Text = Text::new("an", "on");
pub const SWITCH_OFF: Text = Text::new("aus", "off");
pub const EQ: Text = Text::new("EQ", "EQ");
pub const EQ_SUM: Text = Text::new("Summe", "Sum");
pub const EQ_COMPUTED: Text = Text::new(
    "Berechnet aus den Einstellungen, nicht gemessen",
    "Computed from the settings, not measured",
);
pub const EQ_NOT_REPORTED: Text = Text::new(
    "Der Lautsprecher hat diesen EQ noch nicht gemeldet.",
    "The speaker has not reported this EQ yet.",
);
/// The KH 750's outputs, measured 2026-10-19: `out` drives its own woofer, `out1`/`out2` are the
/// sockets A and B.
pub const EQ_OUTPUT_SUBWOOFER: Text = Text::new("Subwoofer", "Subwoofer");
/// Shown for a value the speaker has not reported.
pub const UNKNOWN_VALUE: &str = "?";
pub const BAND: Text = Text::new("Band", "Band");
pub const EQ_RESET: Text = Text::new("Flach stellen", "Make flat");
pub const EQ_FULL_RESET: Text = Text::new("Zurücksetzen", "Reset");
pub const EQ_PRESET_SAVE: Text = Text::new("Als EQ-Preset speichern…", "Save as EQ preset…");
pub const EQ_PRESET_LOAD: Text = Text::new("EQ-Preset laden…", "Load EQ preset…");
pub const EQ_PRESET_SAVE_TITLE: Text = Text::new("EQ als Preset", "EQ as a preset");
pub const EQ_PRESET_LOAD_TITLE: Text = Text::new("EQ-Preset laden", "Load an EQ preset");
pub const EQ_IMPORT: Text = Text::new("Importieren…", "Import…");
pub const EQ_EXPORT: Text = Text::new("Exportieren…", "Export…");
pub const EQ_IMPORT_TITLE: Text = Text::new("EQ importieren", "Import an EQ");
pub const EQ_FILE_TOO_LARGE: Text = Text::new(
    "Die Datei ist zu groß für eine Filterdatei.",
    "The file is too large for a filter file.",
);
pub const SYSTEM_AUDIO_SHOW: Text = Text::new(
    "Windows-Lautstärke im Pult zeigen",
    "Show the Windows volume on the desk",
);
pub const SYSTEM_AUDIO_DEVICE: Text = Text::new("Gerät", "Device");
pub const SYSTEM_AUDIO_DEFAULT: Text = Text::new("Windows-Standardgerät", "Windows default device");
pub const SYSTEM_AUDIO_UNAVAILABLE: Text = Text::new("nicht verfügbar", "not available");
pub const SYSTEM_AUDIO_NAME: Text = Text::new("Windows", "Windows");
pub const SYSTEM_VOLUME: Text = Text::new("Windows-Lautstärke", "Windows volume");
pub const SYSTEM_METERS: Text = Text::new("Windows-Pegel", "Windows level");
pub const SYSTEM_MUTE: Text = Text::new("Windows stumm", "Windows mute");
pub const EQ_DISPLAY: Text = Text::new("EQ-Darstellung", "EQ display");
pub const BAND_CURVES_ALL: Text = Text::new("Einzelkurven aller Bänder", "Curves of all bands");
pub const BAND_CURVES_CHOSEN: Text = Text::new(
    "Einzelkurve nur für das gewählte Band und das unter der Maus",
    "Curve only for the chosen band and the one under the pointer",
);
pub const BAND_COLORS: Text = Text::new("Bandfarben", "Band colours");
pub const CURVE_COLORS: Text = Text::new("Kurvenfarben", "Curve colours");
pub const DEFAULT_COLORS: Text = Text::new("Standardfarben", "Default colours");
pub const COMPARE_WITH: Text = Text::new("Vergleichen mit:", "Compare with:");
pub const CROSSOVER_WARNING: Text = Text::new(
    "Das ist eine Weiche: ihr Tief- bzw. Hochpass entfällt, der Ausgang spielt ungefiltert.",
    "This is a crossover: its low or high pass goes, the output plays unfiltered.",
);
pub const CROSSOVER_PROTECTED: Text = Text::new(
    "Die Weiche ist geschützt (Einstellungen)",
    "The crossover is protected (Settings)",
);
pub const PROTECT_CROSSOVERS: Text = Text::new(
    "Weichen schützen (kein Flachstellen, Zurücksetzen oder Importieren, keine EQ-Presets)",
    "Protect crossovers (no flattening, reset, import or EQ presets)",
);
pub const NO_TREND_VALUES: Text = Text::new("Noch keine Werte", "No values yet");
pub const TREND_NOW: Text = Text::new("jetzt", "now");
/// Names the state band for screen readers.
pub const STATE_TREND: Text = Text::new("Zustandsverlauf", "State history");
pub const STATE_TITLE: Text = Text::new("Zustand", "State");
pub const STATE_WARNING: Text = Text::new("Warnung", "Warning");
pub const STATE_REACHABLE: Text = Text::new("Erreichbar", "Reachable");
pub const STATE_STANDBY: Text = Text::new("Standby (vermutlich)", "Standby (probably)");
pub const STATE_UNREACHABLE: Text = Text::new("Nicht erreichbar", "Unreachable");
pub const STATE_EVENTS: Text = Text::new("Ereignisse", "Events");
pub const NOT_READ: Text = Text::new("nicht erreichbar", "not reachable");
/// A trend's time before its first reading.
pub const NOT_RECORDED_YET: Text = Text::new("noch nicht aufgezeichnet", "not recorded yet");
/// A speaker of a history entry that has been removed since.
pub const REMOVED_SPEAKER: Text = Text::new("entfernter Lautsprecher", "removed speaker");
pub const CONTROL_HINT: Text = Text::new(
    "Shift: fein · Doppelklick: Wert eingeben",
    "Shift: fine · Double-click: type a value",
);
/// Faders take no typed value themselves (the strip's readout below does).
pub const FADER_HINT: Text = Text::new("Shift: fein", "Shift: fine");
pub const PANEL_TITLE: Text = Text::new("Lautsprecher", "Speaker");
/// The button under a strip that opens the speaker's panel.
pub const DETAILS: Text = Text::new("Details", "Details");
pub const SETTINGS: Text = Text::new("Einstellungen", "Settings");
pub const COMPACT: Text = Text::new("Kompakt", "Compact");
pub const COMPACT_HINT: Text = Text::new("Strg+K", "Ctrl+K");
pub const SETTINGS_TITLE: Text = Text::new("Einstellungen", "Settings");
pub const THEME: Text = Text::new("Darstellung", "Appearance");
/// Theme and language that follow the system.
#[cfg(windows)]
pub const LIKE_SYSTEM: Text = Text::new("wie Windows", "like Windows");
#[cfg(target_os = "linux")]
pub const LIKE_SYSTEM: Text = Text::new("wie das System", "like the system");
pub const THEME_LIGHT: Text = Text::new("Hell", "Light");
pub const THEME_DARK: Text = Text::new("Dunkel", "Dark");
pub const ACCENT_COLOR: Text = Text::new("Akzentfarbe", "Accent colour");
pub const DESIGN: Text = Text::new("Design", "Design");
pub const DESIGN_CLASSIC: Text = Text::new("Klassisch", "Classic");
pub const DESIGN_PLAIN: Text = Text::new("Schlicht", "Plain");
pub const THEME_MODE: Text = Text::new("Hell oder dunkel", "Light or dark");
pub const SETTINGS_COLORS: Text = Text::new("Farben", "Colours");
pub const SETTINGS_DESK: Text = Text::new("Pult", "Desk");
pub const SETTINGS_SYSTEM: Text = Text::new("System", "System");
pub const STATUS_COLORS: Text = Text::new("Statusfarben", "Status colours");
pub const BASE_COLORS: Text = Text::new("Grundfarben", "Base colours");
pub const GROUP_COLORS: Text = Text::new("Gruppenfarben", "Group colours");
pub const COLOR_CONNECTED: Text = Text::new("Verbunden", "Connected");
pub const COLOR_CONNECTING: Text = Text::new("Verbindet", "Connecting");
pub const COLOR_UNREACHABLE: Text = Text::new("Nicht erreichbar", "Unreachable");
pub const COLOR_DANGER: Text = Text::new("Fehler", "Error");
pub const COLOR_CHROME: Text = Text::new("Hintergrund", "Background");
pub const COLOR_CARD: Text = Text::new("Karten", "Cards");
pub const COLOR_BORDER: Text = Text::new("Rahmen", "Borders");
pub const COLOR_FIELD: Text = Text::new("Knöpfe und Felder", "Buttons and fields");
pub const COLOR_INSET: Text = Text::new("Eingaben und Schienen", "Inputs and tracks");
pub const COLOR_HOVER: Text = Text::new("Unter dem Zeiger", "Under the pointer");
pub const COLOR_TEXT: Text = Text::new("Text", "Text");
pub const COLOR_TEXT_DIM: Text = Text::new("Gedämpfter Text", "Dimmed text");
pub const COLOR_WHEEL: Text = Text::new("Farbrad", "Colour wheel");
pub const COLOR_BRIGHTNESS: Text = Text::new("Helligkeit", "Brightness");
pub const HEX_CODE: Text = Text::new("Hex-Code", "Hex code");
pub const DEFAULT_COLOR: Text = Text::new("Standardfarbe", "Default colour");

/// A base colour's swatch: its name and the theme it is for, as both themes have one.
pub fn base_color_in(name: &str, theme: &str) -> String {
    format!("{name} ({theme})")
}

/// A band's swatch in the EQ display settings.
pub fn band_color_name(band: &str) -> String {
    format!("Band {band}")
}

/// The group palette's colour at `place`, counted from 1.
pub fn group_color_name(place: u8) -> String {
    match language() {
        Language::German => format!("Farbe {place}"),
        Language::English => format!("Colour {place}"),
    }
}

pub const LANGUAGE_LABEL: Text = Text::new("Sprache", "Language");
/// Each language is named in itself, so it can be found from either.
pub const LANGUAGE_GERMAN: &str = "Deutsch";
pub const LANGUAGE_ENGLISH: &str = "English";
pub const METER_RANGE: Text = Text::new("Pegelanzeige ab", "Meters from");
pub const SHOW_RESPONSE_TIMES: Text = Text::new("Antwortzeiten anzeigen", "Show response times");
pub const CLIP_COUNTING: Text = Text::new(
    "Clips zählen (Zahl am Pegel und Liste)",
    "Count clips (number on the meter and list)",
);
pub const RESET_CLIPS: Text = Text::new("Zurücksetzen", "Reset");
pub const RESET_ALL_CLIPS: Text = Text::new("Alle zurücksetzen", "Reset all");
pub const CLIP_TIME: Text = Text::new("Uhrzeit", "Time");
pub const CLIP_SPEAKER: Text = Text::new("Lautsprecher", "Speaker");
pub const CLIP_CHANNEL: Text = Text::new("Kanal", "Channel");
pub const CLIPS_DROPPED: Text = Text::new(
    "Ältere Clips stehen nicht mehr in der Liste; die Zahlen zählen sie mit.",
    "Older clips are no longer listed; the counts include them.",
);
pub const LAYOUTS_PER_MODEL: Text = Text::new(
    "Anordnung gleich für alle Lautsprecher eines Modells",
    "Same layout for every speaker of a model",
);
pub const DIM: Text = Text::new("Dim", "Dim");
pub const GLOBAL_SHORTCUTS: Text = Text::new(
    "Kürzel auch aus anderen Programmen (Strg+Umschalt+Alt+↑/↓/M/D)",
    "Shortcuts from other programs too (Ctrl+Shift+Alt+↑/↓/M/D)",
);
pub const DIM_ON_HINT: Text = Text::new(
    "Alle Lautsprecher 20 dB leiser (Strg+D)",
    "Every speaker 20 dB lower (Ctrl+D)",
);
pub const DIM_HINT: Text = Text::new(
    "Alle Lautsprecher sind 20 dB leiser; klicken oder Strg+D: zurück",
    "Every speaker is 20 dB lower; click or Ctrl+D: back",
);
pub const DETAILED_LOG: Text = Text::new(
    "Ausführliches Protokoll (zur Fehlersuche)",
    "Detailed log (for troubleshooting)",
);
pub const DETAILED_LOG_HINT: Text = Text::new(
    "Schreibt jeden Schreibvorgang und jeden Fehler in neumann-control.log, ohne Namen und Kennungen",
    "Writes every write and every failure to neumann-control.log, without names or identifiers",
);
pub const MENU_ENTRY_TITLE: Text = Text::new("Anwendungsmenü", "Application menu");
pub const MENU_ENTRY_HINT: Text = Text::new(
    "Mit einem Eintrag im Anwendungsmenü zeigt das Fenster unter Wayland sein Icon. Er liegt in deinem Benutzerordner, nicht neben der Programmdatei.",
    "With an entry in the application menu the window shows its icon under Wayland. It lies in your home folder, not next to the program file.",
);
pub const MENU_ENTRY_ADD: Text = Text::new(
    "Ins Anwendungsmenü aufnehmen",
    "Add to the application menu",
);
pub const MENU_ENTRY_UPDATE: Text = Text::new("Eintrag aktualisieren", "Update the entry");
pub const MENU_ENTRY_REMOVE: Text = Text::new(
    "Aus dem Anwendungsmenü entfernen",
    "Remove from the application menu",
);
pub const MENU_ENTRY_CURRENT: Text = Text::new("Im Anwendungsmenü.", "In the application menu.");
pub const MENU_ENTRY_OUT_OF_DATE: Text = Text::new(
    "Der Eintrag ist veraltet, zeigt auf einen anderen Ort oder sein Icon fehlt.",
    "The entry is out of date, points elsewhere or lacks its icon.",
);
pub const MENU_ENTRY_FOREIGN: Text = Text::new(
    "Ein anderer Eintrag mit diesem Namen ist schon da; er bleibt, wie er ist.",
    "Another entry of this name is already there; it stays as it is.",
);
pub const MENU_ENTRY_REPLACED: Text = Text::new(
    "Die Programmdatei wurde ersetzt. Nach einem Neustart geht es wieder.",
    "The program file was replaced. It works again after a restart.",
);
pub const MENU_ENTRY_PATH: Text = Text::new(
    "Der Pfad der Programmdatei oder des Icons enthält Zeichen, die ein Menüeintrag nicht fassen kann.",
    "The path of the program file or of the icon holds characters a menu entry cannot take.",
);
pub const MENU_ENTRY_WRITTEN: Text = Text::new(
    "Eingetragen. Das Icon erscheint ab dem nächsten Start.",
    "Added. The icon shows from the next start.",
);
pub const MENU_ENTRY_REMOVED: Text = Text::new("Entfernt.", "Removed.");
/// The `Comment` the application menu shows for the entry, in both languages at once.
pub const MENU_ENTRY_COMMENT: Text = Text::new(
    "Neumann-KH-DSP-Lautsprecher steuern",
    "Control Neumann KH DSP speakers",
);
const MENU_ENTRY_PERMISSION: Text = Text::new(
    "Keine Berechtigung für den Ordner.",
    "No permission for the folder.",
);
const MENU_ENTRY_READ_ONLY: Text = Text::new(
    "Das Laufwerk ist schreibgeschützt.",
    "The drive is read-only.",
);
pub const TAB_OVERVIEW: Text = Text::new("Übersicht", "Overview");
pub const TAB_OUTPUTS: Text = Text::new("Ausgänge", "Outputs");
pub const TAB_INPUTS: Text = Text::new("Eingänge", "Inputs");
pub const TAB_STANDBY: Text = Text::new("Standby", "Standby");
pub const TAB_DEVICE: Text = Text::new("Gerät", "Device");
pub const PRESET_SETTING: Text = Text::new("Einstellung", "Setting");
pub const PRESET_NOW: Text = Text::new("Jetzt", "Now");
pub const PRESET_WRITTEN: Text = Text::new("Wird geschrieben", "To be written");
pub const SHOW_MASTER: Text = Text::new("Master-Zug anzeigen", "Show master strip");
pub const DELAY_SHOWN_IN: Text = Text::new("Verzögerung anzeigen in", "Show delays in");
pub const DELAY_IN_MILLISECONDS: Text = Text::new("Millisekunden", "milliseconds");
/// 343 m/s, the speed of sound at 20 °C, as `catalog` converts with.
pub const DELAY_IN_METERS: Text = Text::new(
    "Metern (Schallweg bei 20 °C)",
    "meters (sound path at 20 °C)",
);
pub const INPUT_METERS: Text = Text::new("Eingangspegel", "Input level");
pub const OUTPUT_METERS: Text = Text::new("Ausgangspegel", "Output level");
pub const METER_INPUT_SHORT: Text = Text::new("Eing.", "In");
pub const METER_OUTPUT_SHORT: Text = Text::new("Ausg.", "Out");
pub const SOURCE_ANALOG: Text = Text::new("Analog", "Analog");
pub const SOURCE_AES3_LEFT: Text = Text::new("AES3 L", "AES3 L");
pub const SOURCE_AES3_RIGHT: Text = Text::new("AES3 R", "AES3 R");
pub const SOURCE_MONO: Text = Text::new("Mono (A+B)", "Mono (A+B)");
pub const PLAYED_CHANNEL: Text = Text::new(
    "Wird wiedergegeben (Annahme: A = links, B = rechts)",
    "Played (assumed: A = left, B = right)",
);

pub const ALL_VALUES: Text = Text::new("Alle Werte…", "All values…");
pub const SAVE_PRESET: Text = Text::new("Als Preset speichern…", "Save as preset…");
pub const LOAD_PRESET: Text = Text::new("Preset laden…", "Load preset…");
pub const SAVE_PRESET_TITLE: Text = Text::new("Einstellungen als Preset", "Settings as a preset");
pub const LOAD_PRESET_TITLE: Text = Text::new("Preset laden", "Load a preset");
pub const PRESET_NAME: Text = Text::new("Name des Presets", "Preset name");
pub const SAVE: Text = Text::new("Speichern", "Save");
pub const WRITE_PRESET: Text = Text::new("Schreiben", "Write");
pub const DELETE_PRESET: Text = Text::new("Löschen", "Delete");
pub const REPLACE_PRESET: Text = Text::new("Ersetzen", "Replace");
pub const PRESET_REPLACES: Text = Text::new(
    "Ein Preset dieses Namens wird ersetzt.",
    "A preset of this name is replaced.",
);
pub const NO_PRESETS: Text = Text::new("Noch keine Presets.", "No presets yet.");
pub const EQ_VALUES_MISSING: Text = Text::new(
    "Dem Lautsprecher fehlen Werte dieses EQ; Presets lassen sich nicht vergleichen.",
    "The speaker lacks values of this EQ; presets cannot be compared.",
);
pub const PRESET_UNCHANGED: Text = Text::new(
    "Der Lautsprecher hat schon die Werte des Presets.",
    "The speaker already has the preset's values.",
);
pub const IMPORT_UNCHANGED: Text = Text::new(
    "Der Lautsprecher hat schon die Werte der Datei.",
    "The speaker already has the file's values.",
);
pub const FULL_SCAN: Text = Text::new("Komplett scannen", "Full scan");
pub const FULL_SCAN_RUNNING: Text = Text::new("Scan läuft …", "Scanning …");
pub const APPLY: Text = Text::new("Übernehmen", "Apply");
pub const ON: Text = Text::new("an", "on");
pub const OFF: Text = Text::new("aus", "off");
pub const CELSIUS: &str = "°C";
pub const MILLISECONDS: &str = "ms";
pub const METERS: &str = "m";

pub const ALL_VALUES_FILTER_LABEL: Text = Text::new("Pfad enthält", "Path contains");
pub const ALL_VALUES_RELOAD: Text = Text::new("Neu einlesen", "Read again");
pub const ALL_VALUES_LOADING: Text = Text::new("Lese alle Werte …", "Reading all values …");
pub const ALL_VALUES_FAILED: Text = Text::new(
    "Die Werte konnten nicht gelesen werden. Das Gerät ist nicht erreichbar oder hat die Abfrage abgelehnt.",
    "The values could not be read. The device is unreachable or refused the request.",
);
/// A value the speaker refused to give; its own words stay in the copied line.
pub const LEAF_REFUSED: Text = Text::new("vom Gerät abgelehnt", "refused by the device");
pub const ALL_VALUES_PATH_COLUMN: Text = Text::new("Pfad", "Path");
pub const ALL_VALUES_VALUE_COLUMN: Text = Text::new("Wert", "Value");
pub const ALL_VALUES_RANGE_COLUMN: Text = Text::new("Einheit / Bereich", "Unit / range");
pub const ALL_VALUES_KNOWN_COLUMN: Text = Text::new("Katalog", "Catalog");
pub const ALL_VALUES_KNOWN: Text = Text::new("bekannt", "known");
pub const ALL_VALUES_COPY: Text = Text::new("Kopieren", "Copy");

pub const ADD_ADDRESS_TITLE: Text = Text::new(
    "Lautsprecher per Adresse hinzufügen",
    "Add a speaker by address",
);
pub const ADDRESS_FIELD: Text = Text::new("IPv6-Adresse", "IPv6 address");
pub const ADDRESS_HINT: Text = Text::new("z. B. fe80::1%7", "e.g. fe80::1%7");
pub const ADD: Text = Text::new("Hinzufügen", "Add");
pub const CANCEL: Text = Text::new("Abbrechen", "Cancel");
pub const ADDRESS_ALREADY_LISTED: Text = Text::new(
    "Diese Adresse ist schon eingetragen.",
    "This address is already listed.",
);

pub const SCAN_CHOICE_TITLE: Text = Text::new("Gefundene Lautsprecher", "Speakers found");
pub const NOTHING_FOUND: Text = Text::new("Keine Lautsprecher gefunden", "No speakers found");
/// A firewall that blocks mDNS gives the same empty answer as a network without speakers.
pub const SCAN_EMPTY_HINT: Text = Text::new(
    "Die Firewall muss mDNS (UDP-Port 5353) für dieses Programm erlauben, und Computer und Lautsprecher müssen im selben Netz sein. Ohne Suche geht es mit „+ Adresse“.",
    "The firewall must allow mDNS (UDP port 5353) for this app, and the computer and the speakers must be on the same network. Without a scan, use “+ Address”.",
);
pub const SCAN_AGAIN: Text = Text::new("Erneut suchen", "Scan again");
pub const ALREADY_ADDED: Text = Text::new("bereits hinzugefügt", "already added");

pub const REMOVE: Text = Text::new("Entfernen", "Remove");
pub const REMOVE_TITLE: Text = Text::new("Lautsprecher entfernen?", "Remove speaker?");
pub const REMOVE_HINT: Text = Text::new(
    "Vergisst den Lautsprecher in diesem Programm; am Gerät ändert sich nichts.",
    "Forgets the speaker in this program; nothing changes on the device.",
);

pub const UNREACHABLE: Text = Text::new(
    "nicht erreichbar (aus oder Standby)",
    "unreachable (off or standby)",
);
pub const WRITE_FAILED: Text = Text::new("Schreiben fehlgeschlagen", "Write failed");

/// The edit mode's note with own layouts: the change is this speaker's only.
pub const APPLIES_TO_THIS_SPEAKER: Text = Text::new(
    "gilt nur für diesen Lautsprecher",
    "applies to this speaker only",
);

/// The edit mode's note that a strip layout belongs to the model, not to the one speaker.
pub fn applies_to_every(model: &str) -> String {
    pick(
        format!("gilt für alle {model}"),
        format!("applies to every {model}"),
    )
}

/// Why the menu entry cannot point at the program file.
pub fn menu_entry_refusal(refusal: crate::desktop_entry::Refusal) -> Text {
    match refusal {
        crate::desktop_entry::Refusal::NotAFile => MENU_ENTRY_REPLACED,
        crate::desktop_entry::Refusal::NotUnicode
        | crate::desktop_entry::Refusal::ForbiddenCharacter => MENU_ENTRY_PATH,
    }
}

/// The expected failures in the interface language; the system's own text for the rest.
fn file_problem(kind: std::io::ErrorKind, message: &str) -> String {
    match kind {
        std::io::ErrorKind::PermissionDenied => MENU_ENTRY_PERMISSION.get().to_owned(),
        std::io::ErrorKind::ReadOnlyFilesystem => MENU_ENTRY_READ_ONLY.get().to_owned(),
        _ => message.to_owned(),
    }
}

pub fn menu_entry_unreadable(problem: &crate::desktop_entry::Problem) -> String {
    let error = file_problem(problem.kind, &problem.message);
    pick(
        format!("Eintrag nicht lesbar: {error}"),
        format!("Entry not readable: {error}"),
    )
}

fn menu_entry_problem(error: &crate::desktop_entry::WriteError) -> String {
    use crate::desktop_entry::WriteError;
    match error {
        WriteError::Foreign => MENU_ENTRY_FOREIGN.get().to_owned(),
        WriteError::Unreadable(error) => menu_entry_unreadable(error),
        WriteError::Refused(refusal) => menu_entry_refusal(*refusal).get().to_owned(),
        WriteError::Io(error) => file_problem(error.kind(), &error.to_string()),
    }
}

pub fn menu_entry_not_written(error: &crate::desktop_entry::WriteError) -> String {
    let problem = menu_entry_problem(error);
    pick(
        format!("Nicht eingetragen: {problem}"),
        format!("Not added: {problem}"),
    )
}

pub fn menu_entry_not_removed(error: &crate::desktop_entry::WriteError) -> String {
    let problem = menu_entry_problem(error);
    pick(
        format!("Nicht entfernt: {problem}"),
        format!("Not removed: {problem}"),
    )
}

pub fn version(version: &str) -> String {
    format!("Version {version}")
}

pub fn update_available(tag: &str) -> String {
    pick(
        format!("Neue Version {tag} verfügbar"),
        format!("Version {tag} is available"),
    )
}

/// What the start says about loading the settings; nothing when they were read in full.
pub fn settings_notice(outcome: LoadOutcome) -> Option<Text> {
    match outcome {
        LoadOutcome::Read => None,
        LoadOutcome::PartlyUnderstood => Some(SETTINGS_PARTLY_UNDERSTOOD),
        LoadOutcome::SetAside => Some(SETTINGS_SET_ASIDE),
        LoadOutcome::Untouchable => Some(SETTINGS_UNTOUCHABLE),
        LoadOutcome::NotCopied => Some(SETTINGS_NOT_COPIED),
    }
}

/// A strip as a screen reader names it: "Zug: KH750 Links".
pub fn strip_region(name: &str) -> String {
    pick(format!("Zug: {name}"), format!("Strip: {name}"))
}

/// A compact row as a screen reader names it: "Zeile: KH750 Links".
pub fn row_region(name: &str) -> String {
    pick(format!("Zeile: {name}"), format!("Row: {name}"))
}

/// Hover text of a speaker that checking would move out of `group`.
pub fn in_other_group(group: &str) -> String {
    pick(format!("Jetzt in „{group}“"), format!("Now in \"{group}\""))
}

/// A member strip's context menu: its group in the groups window, also while it has no strip.
pub fn edit_group(group: &str) -> String {
    pick(
        format!("Gruppe „{group}“ bearbeiten…"),
        format!("Edit group \"{group}\"…"),
    )
}

/// Asked before a preset or a group is deleted.
pub fn delete_question(name: &str) -> String {
    pick(format!("„{name}“ löschen?"), format!("Delete \"{name}\"?"))
}

/// The EQ sum of one input, where an output has a crossover per input.
pub fn eq_input_sum(input: &str) -> String {
    pick(format!("Summe {input}"), format!("Sum {input}"))
}

pub fn all_values_title(name: &str) -> String {
    pick(
        format!("Alle Werte – {name}"),
        format!("All values – {name}"),
    )
}

pub fn all_values_count(shown: usize, total: usize) -> String {
    pick(
        format!("{shown} von {total} Werten"),
        format!("{shown} of {total} values"),
    )
}

pub fn port(port: u16) -> String {
    format!("Port {port}")
}

/// The channels as the speakers describe their meters: inputs "[A,B]", the KH 750's outputs
/// "[A, B, subwoofer]".
pub const INPUT_CHANNELS: &[&str] = &["A", "B"];
pub const OUTPUT_CHANNELS: &[&str] = &["A", "B", "Sub"];

/// The name under a meter; a channel the speakers never described is counted from 1.
pub fn channel_name(names: &[&str], index: usize) -> String {
    names
        .get(index)
        .map_or_else(|| (index + 1).to_string(), |name| (*name).to_owned())
}

/// Names one meter for screen readers.
pub fn meter_label(group: &str, channel: &str) -> String {
    format!("{group} {channel}")
}

/// "1 Clip", "6 Clips": the toolbar's button.
pub fn clips(count: usize) -> String {
    match count {
        1 => "1 Clip".to_owned(),
        _ => format!("{count} Clips"),
    }
}

/// The count on a meter, for screen readers: "Eingangspegel A: 3 Clips".
pub fn meter_clips(meter: &str, count: usize) -> String {
    format!("{meter}: {}", clips(count))
}

/// The count on a meter when hovered: "3 Clips, zuletzt 14:32".
pub fn clip_hover(count: usize, latest: &str) -> String {
    pick(
        format!("{}, zuletzt {latest}", clips(count)),
        format!("{}, last at {latest}", clips(count)),
    )
}

/// A channel in the clip list: "Eingang A", "Ausgang Sub".
pub fn clip_channel(input: bool, channel: &str) -> String {
    match input {
        true => pick(format!("Eingang {channel}"), format!("Input {channel}")),
        false => pick(format!("Ausgang {channel}"), format!("Output {channel}")),
    }
}

/// The clip list's title: "Clips seit 13:05".
pub fn clip_list_title(since: &str) -> String {
    pick(
        format!("Clips seit {since}"),
        format!("Clips since {since}"),
    )
}

/// The device panel's clip line: "2 Clips seit 13:05", "Keine Clips seit 13:05".
pub fn clip_line(count: usize, since: &str) -> String {
    match count {
        0 => pick(
            format!("Keine Clips seit {since}"),
            format!("No clips since {since}"),
        ),
        _ => pick(
            format!("{} seit {since}", clips(count)),
            format!("{} since {since}", clips(count)),
        ),
    }
}

/// The number under a meter: whole dB with a real minus sign, a dash when below the floor.
pub fn meter_readout(db: Option<i32>) -> String {
    match db {
        Some(db) if db < 0 => format!("−{}", db.unsigned_abs()),
        Some(db) => db.to_string(),
        None => "–".to_owned(),
    }
}

/// The panel's knob beside a number field, named apart from the field.
pub fn knob_label(label: &str) -> String {
    pick(format!("{label} (Regler)"), format!("{label} (knob)"))
}

/// A mark on the meter scale, without unit to fit beside the meters.
/// With the real minus sign, as the number under each meter has.
pub fn scale_mark(db: f64) -> String {
    match db < 0.0 {
        true => format!("−{}", -db),
        false => format!("{db}"),
    }
}

pub fn meter_floor(db: f64) -> String {
    format!("{} dB", scale_mark(db))
}

/// The toolbar's average over all connected speakers.
pub fn average_response_time(milliseconds: u128) -> String {
    format!("{RESPONSE_TIME} {milliseconds} ms")
}

/// Names a group's link button for screen readers, apart from the strips' own buttons.
pub fn link_label(name: &str) -> String {
    pick(format!("{name} koppeln"), format!("Link {name}"))
}

pub fn copy_to_group(setting: &str) -> String {
    format!("{COPY_TO_GROUP}: {setting}")
}

pub fn group_level(group: &str) -> String {
    pick(format!("Pegel {group}"), format!("Level {group}"))
}

pub fn group_mute(group: &str) -> String {
    pick(format!("{group} stumm"), format!("Mute {group}"))
}

/// Names the group strip's "Details" apart from the speakers' ones.
pub fn group_details(group: &str) -> String {
    pick(
        format!("Details der Gruppe {group}"),
        format!("Details of group {group}"),
    )
}

pub fn response_time(milliseconds: u128) -> String {
    format!("{milliseconds} ms")
}

/// How far a group or master fader has moved while it is dragged.
pub fn level_move(moved: f64) -> String {
    number_text(format!("{moved:+.1} dB"))
}

pub fn readout(value: f64, unit: &str) -> String {
    format!("{} {unit}", one_decimal(value))
}

pub fn status_line(firmware: &str, masked_serial: &str) -> String {
    format!("Firmware {firmware} · SN {masked_serial}")
}

pub fn describe_address_error(error: &AddressError) -> String {
    let text = match error {
        AddressError::Ipv4NotSupported => Text::new(
            "IPv4 geht nicht: die Lautsprecher sind nur über IPv6 erreichbar, z. B. fe80::1%7.",
            "IPv4 does not work: the speakers are only reachable over IPv6, e.g. fe80::1%7.",
        ),
        AddressError::MissingScope => Text::new(
            "Bei fe80-Adressen fehlt der Schnittstellenindex nach dem %, z. B. fe80::1%7.",
            "An fe80 address needs the interface index after the %, e.g. fe80::1%7.",
        ),
        AddressError::ScopeNotNumeric => Text::new(
            "Nach dem % muss der Schnittstellenindex als Zahl stehen.",
            "The interface index after the % must be a number.",
        ),
        AddressError::Invalid => {
            Text::new("Keine gültige IPv6-Adresse.", "Not a valid IPv6 address.")
        }
    };
    text.get().to_owned()
}

pub fn describe_message(message: &Message) -> String {
    match message {
        Message::Unreachable => UNREACHABLE.into(),
        Message::WriteFailed => WRITE_FAILED.into(),
        Message::Rejected(code) => describe_rejection(*code),
        Message::SerialMismatch(masked_serial) => serial_mismatch(masked_serial),
        Message::Refused(refusal) => describe_refusal(refusal),
    }
}

/// A group row's note about one of its members.
pub fn member_message(name: &str, message: &str) -> String {
    format!("{name}: {message}")
}

pub fn serial_mismatch(masked_serial: &str) -> String {
    pick(
        format!("Anderes Gerät unter dieser Adresse (Seriennummer {masked_serial})"),
        format!("Another device at this address (serial number {masked_serial})"),
    )
}

pub fn describe_value_error(error: &ValueError) -> String {
    match error {
        ValueError::OutOfRange { min, max } => pick(
            format!("Wert außerhalb von {} bis {}.", number(*min), number(*max)),
            format!("Value outside {} to {}.", number(*min), number(*max)),
        ),
        ValueError::NotAnOption => Text::new(
            "Wert ist keine der Auswahlmöglichkeiten.",
            "Value is not one of the choices.",
        )
        .into(),
        ValueError::NotAStep => Text::new(
            "Wert passt nicht zur Schrittweite.",
            "Value does not fit the step size.",
        )
        .into(),
        ValueError::TooLong(limit) => pick(
            format!("Höchstens {limit} Zeichen."),
            format!("At most {limit} characters."),
        ),
        ValueError::NotPrintableAscii => Text::new(
            "Nur Buchstaben A–Z, Ziffern und Satzzeichen ohne Umlaute.",
            "Only letters A–Z, digits and punctuation, no accented letters.",
        )
        .into(),
        ValueError::WrongType => {
            Text::new("Wert hat den falschen Typ.", "Value has the wrong type.").into()
        }
    }
}

pub fn describe_refusal(refusal: &Refusal) -> String {
    match refusal {
        Refusal::NotConnected => Text::new("Nicht verbunden", "Not connected").into(),
        Refusal::NotWritable => Text::new(
            "Für dieses Modell nicht freigegeben",
            "Not enabled for this model",
        )
        .into(),
        Refusal::ValueUnknown => Text::new("Wert noch unbekannt", "Value not known yet").into(),
        Refusal::OutOfRange { min, max, unit } => {
            let (min, max) = (number(*min), number(*max));
            let range = format!("{min} {unit}").trim_end().to_owned();
            let range_end = format!("{max} {unit}").trim_end().to_owned();
            pick(
                format!("Wert außerhalb von {range} bis {range_end}."),
                format!("Value outside {range} to {range_end}."),
            )
        }
        Refusal::Invalid(error) => describe_value_error(error),
    }
}

pub fn describe_rejection(code: i64) -> String {
    match code {
        DeviceError::LOCAL_MODE => Text::new(
            "Gerät steht auf LOCAL (Schalter hinten), Schreiben gesperrt",
            "Device is set to LOCAL (rear switch), writing locked",
        )
        .into(),
        DeviceError::READ_ONLY => {
            Text::new("Gerät lehnt ab: nur lesbar", "Device refuses: read only").into()
        }
        DeviceError::NOT_ACCEPTABLE => Text::new(
            "Gerät lehnt ab: falscher Wert",
            "Device refuses: wrong value",
        )
        .into(),
        other => pick(
            format!("Gerät lehnt ab (Code {other})"),
            format!("Device refuses (code {other})"),
        ),
    }
}

/// The name of an EQ container's output: the subwoofer, or output A or B as the panel names them.
pub fn eq_output(group: Group) -> &'static str {
    match group {
        Group::Output1 | Group::Output2 => group.title(language()),
        _ => EQ_OUTPUT_SUBWOOFER.get(),
    }
}

/// An EQ named with its output, where the model has several (`EQ 2` is on each of them).
pub fn eq_on_output(output: &str, container: &str) -> String {
    format!("{output}, {container}")
}

/// A value in the history, with its unit.
pub fn history_value(value: &Value, unit: Option<&str>) -> String {
    let text = match value {
        Value::Bool(true) => SWITCH_ON.get().to_owned(),
        Value::Bool(false) => SWITCH_OFF.get().to_owned(),
        Value::Number(number) => number
            .as_f64()
            .map_or_else(|| number.to_string(), self::number),
        Value::String(text) => text.clone(),
        // A place a write left alone is no value.
        Value::Null => UNKNOWN_VALUE.to_owned(),
        Value::Array(entries) => entries
            .iter()
            .map(|entry| history_value(entry, None))
            .collect::<Vec<_>>()
            .join(" / "),
        other => other.to_string(),
    };
    // Cut like any device text the app shows; a list of long entries too.
    let text = crate::display::capped(&text);
    match unit {
        Some(unit) => format!("{text} {unit}"),
        None => text,
    }
}

/// One change of a history entry.
pub fn history_change(speaker: &str, setting: &str, before: &str, after: &str) -> String {
    format!("{speaker} · {setting}: {before} → {after}")
}

/// An entry with several changes: the setting when all share it.
pub fn history_changes(setting: Option<&str>, count: usize) -> String {
    match setting {
        Some(setting) => pick(
            format!("{setting}: {count} Lautsprecher"),
            format!("{setting}: {count} speakers"),
        ),
        None => pick(format!("{count} Änderungen"), format!("{count} changes")),
    }
}

/// An entry that took back an earlier one.
pub fn history_take_back(time: &str, text: &str) -> String {
    pick(
        format!("Rücknahme von {time}: {text}"),
        format!("Undo of {time}: {text}"),
    )
}

pub fn clock_time(hour: u8, minute: u8, second: u8) -> String {
    format!("{hour:02}:{minute:02}:{second:02}")
}

/// A value that changed since it was written, in the question before taking it back.
pub fn changed_now(speaker: &str, setting: &str, now: &str, written: &str) -> String {
    pick(
        format!("{speaker} · {setting}: jetzt {now} statt {written}"),
        format!("{speaker} · {setting}: now {now} instead of {written}"),
    )
}

/// What the last take-back left out.
pub fn take_back_skipped(names: &[String]) -> String {
    let names = names.join(", ");
    pick(
        format!("Nicht zurückgenommen: {names}"),
        format!("Not undone: {names}"),
    )
}

/// Names a band's point in the EQ graph.
pub fn eq_band(number: usize) -> String {
    format!("{} {number}", BAND.get())
}

/// The panel window's title: "Lautsprecher · <name>".
pub fn panel_window_title(speaker: &str) -> String {
    format!("{} · {speaker}", PANEL_TITLE.get())
}

pub fn eq_window_title(speaker: &str) -> String {
    format!("EQ · {speaker}")
}

/// A frequency mark of the EQ graph: "50", "1k", "20k".
pub fn frequency_mark(hertz: f64) -> String {
    if hertz >= 1000.0 {
        return format!("{}k", hertz / 1000.0);
    }
    format!("{hertz}")
}

/// What a band change in the history touched: "EQ 2 Band 3 · Anhebung".
pub fn eq_change_setting(container: &str, band: usize, leaf: &str) -> String {
    format!("{container} {} {band} · {leaf}", BAND.get())
}

/// A setting in the save dialog: "Pegel: 85 dB SPL".
pub fn preset_row(setting: &str, value: &str) -> String {
    format!("{setting}: {value}")
}

/// `settings`: the checked rows the speaker has not answered, joined.
pub fn preset_unread(settings: &str) -> String {
    match language() {
        Language::German => format!("Noch nicht gelesen: {settings}. Warten oder abwählen."),
        Language::English => format!("Not read yet: {settings}. Wait or uncheck."),
    }
}

/// A preset in the load dialog.
pub fn preset_entry(name: &str, product: &str) -> String {
    format!("{name} ({product})")
}

pub fn preset_skipped(paths: &[String]) -> String {
    pick(
        format!("Übersprungen, hier nicht schreibbar: {}", paths.join(", ")),
        format!("Skipped, not writable here: {}", paths.join(", ")),
    )
}

/// Where the full scan's report went.
pub fn scan_written(path: &str) -> String {
    pick(
        format!("Bericht geschrieben: {path}"),
        format!("Report written: {path}"),
    )
}

pub fn scan_failed(failure: ScanFailure) -> &'static str {
    let text = match failure {
        ScanFailure::Reading => Text::new(
            "Scan fehlgeschlagen: Der Lautsprecher hat nicht vollständig geantwortet.",
            "Scan failed: the speaker did not answer completely.",
        ),
        ScanFailure::Writing => Text::new(
            "Scan fehlgeschlagen: Der Bericht ließ sich neben dem Programm nicht speichern.",
            "Scan failed: the report could not be saved next to the executable.",
        ),
    };
    text.get()
}

/// The device panel's trend heading: "Verlauf (2 h)".
pub fn trends_title(window_seconds: f64) -> String {
    let hours = hours(window_seconds);
    pick(format!("Verlauf ({hours} h)"), format!("Trend ({hours} h)"))
}

/// The left end of a trend's time axis: "−2 h" for whole hours, else "−25 min".
pub fn trend_start(span_seconds: f64) -> String {
    let minutes = whole_minutes(span_seconds);
    if minutes > 0 && minutes.is_multiple_of(MINUTES_PER_HOUR) {
        return format!("−{} h", minutes / MINUTES_PER_HOUR);
    }
    format!("−{minutes} min")
}

const MINUTES_PER_HOUR: u64 = 60;

const SECONDS_PER_HOUR: f64 = 3600.0;

fn hours(seconds: f64) -> f64 {
    seconds / SECONDS_PER_HOUR
}

/// Names the temperature line for screen readers, with the current value.
pub fn temperature_trend(current: &str) -> String {
    pick(
        format!("Temperaturverlauf, jetzt {current}"),
        format!("Temperature trend, now {current}"),
    )
}

pub fn trend_range(low: &str, high: &str) -> String {
    format!("{low} … {high}")
}

/// What a trend held at the hovered time.
pub fn trend_hover(minutes: u64, value: &str) -> String {
    format!("{}: {value}", minutes_ago(minutes))
}

pub fn minutes_ago(minutes: u64) -> String {
    pick(format!("vor {minutes} min"), format!("{minutes} min ago"))
}

/// A warning of the state history with the speaker's own texts.
pub fn state_warning(warnings: &[String]) -> String {
    format!("{}: {}", STATE_WARNING.get(), warnings.join(", "))
}

/// The state band's hover: "14:31 (vor 9 min) · Warnung: …".
pub fn state_hover(clock: &str, minutes: u64, state: &str) -> String {
    format!("{clock} ({}) · {state}", minutes_ago(minutes))
}

/// When an event of the state history happened: its start, its start and end, or since when
/// it holds.
pub fn event_time(from: &str, to: Option<&str>, with_end: bool) -> String {
    match to {
        None => pick(format!("seit {from}"), format!("since {from}")),
        Some(to) if with_end => format!("{from}–{to}"),
        Some(_) => from.to_owned(),
    }
}

/// How long an event lasted: seconds under a minute, else minutes rounded like the trend's.
pub fn event_duration(seconds: f64) -> String {
    let whole_seconds = seconds.round() as u64;
    if whole_seconds < SECONDS_PER_MINUTE {
        return format!("{whole_seconds} s");
    }
    format!("{} min", whole_minutes(seconds))
}

const SECONDS_PER_MINUTE: u64 = 60;

/// "14:31", the hour and minute of a clock time.
pub fn clock_minutes(hour: u8, minute: u8) -> String {
    format!("{hour:02}:{minute:02}")
}

/// How far the Windows volume fader moved: "+10 %".
pub fn percent_move(moved: f64) -> String {
    // Adding 0 turns a -0 into 0: a move just below zero read "-0 %".
    let moved = moved.round() + 0.0;
    number_text(format!("{moved:+.0} %"))
}

/// The Windows volume under its fader: "52 %".
pub fn percent(value: f64) -> String {
    format!("{} %", number_text(value.round().to_string()))
}

/// An EQ preset in the load dialog: its name and band count.
pub fn eq_preset_entry(name: &str, bands: usize) -> String {
    pick(
        format!("{name} ({bands} Bänder)"),
        format!("{name} ({bands} bands)"),
    )
}

/// A band's value in the EQ preset comparison: "Band 2 · Boost".
pub fn eq_band_leaf(band: usize, leaf: &str) -> String {
    format!("{} · {leaf}", eq_band(band))
}

/// A band an EQ preset would change, in the load dialog's preview.
pub fn eq_preset_band(number: usize) -> String {
    pick(
        format!("Band {number} ändert sich"),
        format!("Band {number} changes"),
    )
}

/// The legend entry of another speaker's curve in the EQ graph.
pub fn compared_curve(speaker: &str) -> String {
    pick(format!("{speaker} (Summe)"), format!("{speaker} (sum)"))
}

/// Asked before a full reset, in the EQ window.
pub fn eq_full_reset_question(container: &str, kind: &str, frequency: f64, q: f64) -> String {
    let (frequency, q) = (number(frequency), number(q));
    pick(
        format!(
            "Alle Bänder von {container} zurücksetzen? Aus, {kind}, {frequency} Hz, Q {q}, Pegel und Anhebung 0 dB."
        ),
        format!(
            "Reset every band of {container}? Off, {kind}, {frequency} Hz, Q {q}, level and boost 0 dB."
        ),
    )
}

/// Asked before a reset to flat, in the EQ window.
pub fn eq_reset_question(container: &str) -> String {
    pick(
        format!("Alle Bänder von {container} flach stellen? Pegel und Anhebung auf 0 dB."),
        format!("Make every band of {container} flat? Level and boost to 0 dB."),
    )
}

/// A refused write of one setting or EQ leaf, with the setting named.
pub fn setting_refusal(leaf: &str, reason: &str) -> String {
    format!("{leaf}: {reason}")
}

/// What a write of every band touched: "EQ 2 · Pegel, alle Bänder".
/// Some bands of a container (numbers from 1): "EQ 2 Bänder 2, 4 · Ein".
pub fn eq_bands_setting(container: &str, bands: &[usize], leaf: &str) -> String {
    let numbers: Vec<String> = bands.iter().map(usize::to_string).collect();
    let numbers = numbers.join(", ");
    pick(
        format!("{container} Bänder {numbers} · {leaf}"),
        format!("{container} bands {numbers} · {leaf}"),
    )
}

pub fn eq_all_bands_setting(container: &str, leaf: &str) -> String {
    pick(
        format!("{container} · {leaf}, alle Bänder"),
        format!("{container} · {leaf}, all bands"),
    )
}

/// A refused band write, under the EQ graph.
pub fn eq_refusal(band: usize, leaf: &str, reason: &str) -> String {
    format!("{} {band} · {leaf}: {reason}", BAND.get())
}

/// The import preview's line naming the file.
pub fn eq_import_from(file: &str) -> String {
    pick(format!("Aus {file}"), format!("From {file}"))
}

/// The sound commands of the file that the import does not take over.
pub fn eq_import_ignored(commands: &[String]) -> String {
    let list = commands.join(", ");
    pick(
        format!("Nicht übernommen: {list}"),
        format!("Not taken over: {list}"),
    )
}

pub fn eq_file_unreadable(file: &str, reason: &str) -> String {
    pick(
        format!("{file} lässt sich nicht lesen: {reason}"),
        format!("{file} cannot be read: {reason}"),
    )
}

pub fn eq_file_unwritable(file: &str, reason: &str) -> Vec<String> {
    vec![pick(
        format!("{file} lässt sich nicht schreiben: {reason}"),
        format!("{file} cannot be written: {reason}"),
    )]
}

/// Why a filter file cannot be imported.
pub fn eq_import_error(error: &ImportError) -> String {
    match error {
        ImportError::Line { line, problem } => pick(
            format!("Zeile {line}: {}", line_problem(problem)),
            format!("Line {line}: {}", line_problem(problem)),
        ),
        ImportError::NoFilters => Text::new(
            "Die Datei enthält keine Filterzeilen.",
            "The file holds no filter lines.",
        )
        .get()
        .to_owned(),
        ImportError::TooManyBands { band, bands } => pick(
            format!("Die Datei nennt Band {band}, dieser EQ hat {bands} Bänder."),
            format!("The file names band {band}, this EQ has {bands} bands."),
        ),
        ImportError::SeveralChannels => Text::new(
            "Die Datei hat Filter für mehrere Kanäle, Geräte oder Stufen oder unter Bedingungen; ein EQ nimmt die eines Abschnitts.",
            "The file has filters for several channels, devices or stages or under conditions; an EQ takes one section's.",
        )
        .get()
        .to_owned(),
    }
}

fn line_problem(problem: &LineProblem) -> String {
    match problem {
        LineProblem::UnknownType(kind) => pick(
            format!("Filtertyp „{kind}“ gibt es am Lautsprecher nicht."),
            format!("The speaker has no filter type \"{kind}\"."),
        ),
        LineProblem::UnsupportedForm(form) => pick(
            format!(
                "Kuhschwanzfilter mit Steilheit in dB oder Eckfrequenz („{form}“) werden nicht übernommen."
            ),
            format!("Shelving filters by slope in dB or corner frequency (\"{form}\") are not taken over."),
        ),
        LineProblem::Missing(parameter) => pick(
            format!("{} fehlt.", parameter_name(*parameter)),
            format!("{} is missing.", parameter_name(*parameter)),
        ),
        LineProblem::BadNumber(token) => pick(
            format!("„{token}“ ist keine Zahl."),
            format!("\"{token}\" is not a number."),
        ),
        LineProblem::UnknownState(state) => pick(
            format!("„{state}“ statt ON oder OFF."),
            format!("\"{state}\" instead of ON or OFF."),
        ),
        LineProblem::SameBand(band) => pick(
            format!("Band {band} steht schon in einer früheren Zeile."),
            format!("Band {band} is already in an earlier line."),
        ),
        LineProblem::OtherForm(kind) => pick(
            format!("Filtertyp „{kind}“ wird nicht übernommen: Die Lautsprecher formen ihn anders."),
            format!("Filter type \"{kind}\" is not taken over: the speakers shape it differently."),
        ),
        LineProblem::NoNextBand => pick(
            "Nach der höchsten Bandnummer gibt es kein weiteres Band.".to_owned(),
            "There is no band after the highest band number.".to_owned(),
        ),
        LineProblem::BadQ => Text::new(
            "Q bzw. Bandbreite ergibt kein Q über 0.",
            "Q or bandwidth gives no Q above 0.",
        )
        .get()
        .to_owned(),
    }
}

fn parameter_name(parameter: Parameter) -> &'static str {
    match parameter {
        Parameter::Frequency => "Fc",
        Parameter::Gain => "Gain",
        Parameter::Q => "Q",
    }
}

/// After an export, one line each: where it went, then what it could not carry.
pub fn eq_export_report(file: &str, notes: &[ExportNote]) -> Vec<String> {
    let mut lines = vec![pick(
        format!("Gespeichert: {file}"),
        format!("Saved: {file}"),
    )];
    lines.extend(notes.iter().map(export_note));
    lines
}

fn export_note(note: &ExportNote) -> String {
    match note {
        ExportNote::Off(band) => pick(
            format!("Band {band} ist aus und steht nur als Kommentar in der Datei."),
            format!("Band {band} is off and only a comment in the file."),
        ),
        ExportNote::FlatLevel { band, gain } => pick(
            format!(
                "Band {band}: Pegel {} dB nicht exportiert (APO kennt ihn nicht).",
                one_decimal(*gain)
            ),
            format!(
                "Band {band}: level {} dB not exported (APO has none).",
                one_decimal(*gain)
            ),
        ),
        ExportNote::NotExportable { band, kind } => pick(
            format!("Band {band}: {kind} nicht exportiert."),
            format!("Band {band}: {kind} not exported."),
        ),
    }
}

// A speaker's outputs as a picture (`views/signal_path`).

pub const OUTPUTS_VIEW: Text = Text::new("Ansicht", "View");
pub const OUTPUTS_COLUMNS: Text = Text::new("Spalten", "Columns");
pub const OUTPUTS_SIGNAL_PATH: Text = Text::new("Signalweg", "Signal path");
pub const SIGNAL_PATH_HINT: Text = Text::new(
    "Klick auf einen Kasten, eine Marke oder eine Linie zum Einstellen. Die Stufen stehen in der Reihenfolge des Blockschaltbilds von Neumann; Weiche und Bassmanagement wirken je Eingang vor Σ. Grau: Lage nicht belegt.",
    "Click a box, a mark or a line to set it. The stages are in the order of Neumann's block diagram; crossover and bass management act per input before Σ. Grey: position not documented.",
);
pub const SIGNAL_PATH_HINT_WITHOUT_DIAGRAM: Text = Text::new(
    "Klick auf einen Kasten, eine Marke oder eine Linie zum Einstellen. Für dieses Modell ist kein Blockschaltbild bekannt: Die Stufen zeigen, was es hat, ihre Reihenfolge ist nicht belegt.",
    "Click a box, a mark or a line to set it. No block diagram is known for this model: the stages show what it has, their order is not documented.",
);
pub const SIGNAL_SUM: &str = "Σ";
pub const SIGNAL_EDITOR_CLOSE: Text = Text::new("Schließen", "Close");

/// A stage's short name on its mark.
pub fn signal_stage_name(kind: StageKind) -> &'static str {
    let (german, english) = match kind {
        StageKind::Eq => ("EQ", "EQ"),
        StageKind::Phase => ("Phase", "Phase"),
        StageKind::Fir => ("FIR", "FIR"),
        StageKind::Delay => ("Verzögerung", "Delay"),
        StageKind::Level => ("Pegel", "Level"),
        StageKind::LowCut => ("Low-Cut", "Low cut"),
        StageKind::Polarity => ("Phasenumkehr", "Phase inversion"),
        StageKind::Limiter => ("Begrenzer", "Limiter"),
    };
    pick(german, english)
}

/// A mark's name for screen readers and tests: "EQ · Subwoofer".
pub fn signal_stage(kind: StageKind, output: &str) -> String {
    format!("{} · {output}", signal_stage_name(kind))
}

/// What a stage is, for its tooltip; `several` for the KH 750, whose block diagram is known.
pub fn signal_stage_tip(kind: StageKind, several: bool) -> &'static str {
    if !several {
        return signal_stage_tip_without_diagram(kind);
    }
    let (german, english) = match kind {
        StageKind::Eq => (
            "Acoustical Controls des Blockschaltbilds: EQ 2 dieses Ausgangs; EQ 3 steht im selben Fenster, seine Lage ist nicht belegt. Klick öffnet das EQ-Fenster auf EQ 2.",
            "The block diagram's acoustical controls: EQ 2 of this output; EQ 3 is in the same window, its position is not documented. Click opens the EQ window on EQ 2.",
        ),
        StageKind::Phase => (
            "Schalter SUBWOOFER PHASE hinten; über das Netzwerk nicht einstellbar.",
            "SUBWOOFER PHASE switch on the back; not settable over the network.",
        ),
        StageKind::Fir => (
            "FIR-Phasenkorrektur der Ausgänge A und B; keine Einstellung über das Netzwerk bekannt.",
            "FIR phase correction of outputs A and B; no network setting known.",
        ),
        StageKind::Delay => (
            "Verzögerung dieses Ausgangs; vermutlich die „ToF Delay“ des Blockschaltbilds (nicht gemessen). Klick öffnet die Einstellungen des Ausgangs.",
            "Delay of this output; probably the block diagram's “ToF Delay” (not measured). Click opens the output's settings.",
        ),
        StageKind::Level => (
            "Pegel über das Netzwerk. Klick öffnet die Einstellungen des Ausgangs.",
            "Level over the network. Click opens the output's settings.",
        ),
        StageKind::LowCut => (
            "Low-Cut-Regler hinten; über das Netzwerk nicht einstellbar.",
            "Low cut control on the back; not settable over the network.",
        ),
        StageKind::Polarity => (
            "Polaritätsschalter hinten (0° oder 180°); über das Netzwerk nicht einstellbar.",
            "Polarity switch on the back (0° or 180°); not settable over the network.",
        ),
        StageKind::Limiter => (
            "Schutzbegrenzer mit Temperaturfühler, nur im Weg zum eingebauten Woofer. Klick zeigt die Temperatur im Reiter Gerät.",
            "Protection limiters with a temperature sensor, only on the way to the built-in woofer. Click shows the temperature on the Device tab.",
        ),
    };
    pick(german, english)
}

/// A stage of a model without a block diagram; each opens the output's settings or the EQ.
fn signal_stage_tip_without_diagram(kind: StageKind) -> &'static str {
    let (german, english) = match kind {
        StageKind::Eq => (
            "EQ 2 und EQ 3 dieses Ausgangs. Klick öffnet das EQ-Fenster auf EQ 2.",
            "EQ 2 and EQ 3 of this output. Click opens the EQ window on EQ 2.",
        ),
        StageKind::Delay => (
            "Verzögerung dieses Ausgangs. Klick öffnet seine Einstellungen.",
            "Delay of this output. Click opens its settings.",
        ),
        StageKind::Polarity => (
            "Phasenumkehr dieses Ausgangs (in den Einstellungen „Phase invertiert“). Klick öffnet sie.",
            "Phase inversion of this output (“Phase inverted” in its settings). Click opens them.",
        ),
        StageKind::Level => (
            "Pegel dieses Ausgangs, wie am Zug. Klick öffnet seine Einstellungen.",
            "Level of this output, as on the strip. Click opens its settings.",
        ),
        // A model without a block diagram has none of these stages.
        StageKind::Phase | StageKind::Fir | StageKind::LowCut | StageKind::Limiter => {
            return signal_stage_tip(kind, true);
        }
    };
    pick(german, english)
}

/// The level of sockets A and B: the block diagram does not draw it.
pub const SIGNAL_LEVEL_UNDOCUMENTED: Text = Text::new(
    "Im Blockschaltbild nicht eingezeichnet; die Lage ist nicht belegt.",
    "Not drawn in the block diagram; its position is not documented.",
);

fn input_letter(input: usize) -> &'static str {
    INPUT_CHANNELS.get(input).copied().unwrap_or(UNKNOWN_VALUE)
}

/// A route's name, which is also the crossover a click opens: "Weiche A · Subwoofer".
pub fn signal_route(input: usize, output: &str) -> String {
    let letter = input_letter(input);
    pick(
        format!("Weiche {letter} · {output}"),
        format!("Crossover {letter} · {output}"),
    )
}

/// A route's tooltip: where it goes, at what share, and what a click does.
pub fn signal_route_tip(input: usize, output: &str, share: &str) -> String {
    let letter = input_letter(input);
    pick(
        format!(
            "Eingang {letter} → {output}: {share}\nKlick öffnet die Weiche {letter} dieses Ausgangs im EQ-Fenster."
        ),
        format!(
            "Input {letter} → {output}: {share}\nClick opens crossover {letter} of this output in the EQ window."
        ),
    )
}

/// A route of a model without crossovers: "Eingang A · Ausgang".
pub fn signal_route_into(input: usize, output: &str) -> String {
    let letter = input_letter(input);
    pick(
        format!("Eingang {letter} · {output}"),
        format!("Input {letter} · {output}"),
    )
}

pub fn signal_route_into_tip(input: usize, output: &str, share: &str) -> String {
    let letter = input_letter(input);
    pick(
        format!(
            "Eingang {letter} → {output}: {share}\nKlick öffnet die Einstellungen des Ausgangs."
        ),
        format!("Input {letter} → {output}: {share}\nClick opens the output's settings."),
    )
}

/// The switches that let an input into an output or keep it out, named with both for screen
/// readers: "Eingang B an · Subwoofer".
pub fn signal_input_on(input: usize, output: &str) -> String {
    let letter = input_letter(input);
    pick(
        format!("Eingang {letter} an · {output}"),
        format!("Input {letter} on · {output}"),
    )
}

pub fn signal_input_off(input: usize, output: &str) -> String {
    let letter = input_letter(input);
    pick(
        format!("Eingang {letter} aus · {output}"),
        format!("Input {letter} off · {output}"),
    )
}

/// The editor of an input: where it goes.
pub fn signal_input_reaches(input: usize) -> String {
    let letter = input_letter(input);
    pick(
        format!("Wohin Eingang {letter} geht"),
        format!("Where input {letter} goes"),
    )
}

/// The sum of an output whose mix the speaker has not reported as two numbers.
pub fn signal_mix_unknown(output: &str) -> String {
    pick(
        format!("Mischung unbekannt · {output}"),
        format!("Mix unknown · {output}"),
    )
}

/// A box's mute line.
pub const SIGNAL_MUTED: Text = Text::new("stumm", "muted");
/// A box's line under the level while the output's phase is inverted.
pub const SIGNAL_INVERTED: Text = Text::new("Phase invertiert", "Phase inverted");
/// An input switched off for an output: the switch's word and a route's share at the floor.
pub const SIGNAL_INPUT_OFF: Text = Text::new("aus", "off");
pub const SIGNAL_INPUT_ON: Text = Text::new("an", "on");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_shows_its_start_its_range_or_since_when() {
        set_language(Language::German);
        assert_eq!(event_time("13:28", Some("13:51"), true), "13:28–13:51");
        assert_eq!(event_time("14:09", Some("14:11"), false), "14:09");
        assert_eq!(event_time("14:31", None, false), "seit 14:31");
    }

    #[test]
    fn a_duration_is_in_seconds_under_a_minute_else_in_minutes() {
        assert_eq!(event_duration(30.4), "30 s");
        assert_eq!(event_duration(59.6), "1 min");
        assert_eq!(event_duration(140.0), "2 min");
    }

    /// The trend's "N min ago" rounds; a duration cut down to whole minutes disagreed with it.
    #[test]
    fn a_duration_of_almost_two_minutes_reads_two_minutes() {
        assert_eq!(event_duration(119.0), "2 min");
    }

    #[test]
    fn one_clip_is_singular() {
        set_language(Language::German);
        assert_eq!(clips(1), "1 Clip");
        assert_eq!(clips(6), "6 Clips");
        assert_eq!(clip_line(0, "13:05"), "Keine Clips seit 13:05");
        assert_eq!(clip_line(2, "13:05"), "2 Clips seit 13:05");
    }

    /// A read-only folder is the expected failure; the system's own text for it is English.
    #[test]
    fn a_permission_error_of_the_menu_entry_is_told_in_the_interface_language() {
        use crate::desktop_entry::WriteError;
        let denied = || WriteError::Io(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        set_language(Language::German);
        let german = menu_entry_not_written(&denied());
        set_language(Language::English);
        let english = menu_entry_not_removed(&denied());
        set_language(Language::German);
        assert_eq!(
            german,
            "Nicht eingetragen: Keine Berechtigung für den Ordner."
        );
        assert_eq!(english, "Not removed: No permission for the folder.");
        let unreadable = crate::desktop_entry::Problem::from(&std::io::Error::from(
            std::io::ErrorKind::PermissionDenied,
        ));
        assert_eq!(
            menu_entry_unreadable(&unreadable),
            "Eintrag nicht lesbar: Keine Berechtigung für den Ordner."
        );
    }

    /// Scale, floor setting and the number under the meter show one and the same minus.
    #[test]
    fn meter_numbers_share_the_minus_sign() {
        assert_eq!(scale_mark(-6.0), "−6");
        assert_eq!(scale_mark(0.0), "0");
        assert_eq!(meter_floor(-60.0), "−60 dB");
        assert_eq!(meter_readout(Some(-18)), "−18");
    }

    /// The span is a difference of clock readings, never exactly 3600: whole hours are told
    /// by the minutes it shows.
    #[test]
    fn a_trend_of_an_hour_starts_at_one_hour() {
        assert_eq!(trend_start(3600.4), "−1 h");
        assert_eq!(trend_start(7199.9), "−2 h");
        assert_eq!(trend_start(1500.0), "−25 min");
        assert_eq!(trend_start(60.0), "−1 min");
    }

    /// A device text in the history is cut like everywhere else the app shows one.
    #[test]
    fn a_long_device_text_in_the_history_is_cut() {
        use crate::display::VALUE_CHARACTER_LIMIT;
        let long = serde_json::json!("x".repeat(3 * VALUE_CHARACTER_LIMIT));
        let list = serde_json::json!(vec!["y".repeat(VALUE_CHARACTER_LIMIT); 3]);
        for value in [long, list] {
            let shown = history_value(&value, None).chars().count();
            assert!(shown <= VALUE_CHARACTER_LIMIT + 1, "{shown}");
        }
    }

    #[test]
    fn a_list_value_reads_entry_by_entry() {
        let value = serde_json::json!([0.0, -20.5]);
        assert_eq!(
            history_value(&value, Some("dB")).replace(',', "."),
            "0 / -20.5 dB"
        );
    }

    #[test]
    fn a_value_that_shows_as_zero_has_no_minus() {
        let plain = |text: String| text.replace(',', ".");
        assert_eq!(number(-0.0), "0");
        assert_eq!(plain(one_decimal(-0.04)), "0.0");
        assert_eq!(plain(two_decimals(-0.001)), "0.00");
        assert_eq!(percent(-0.2), "0 %");
        assert_eq!(plain(one_decimal(-0.06)), "-0.1");
        assert_eq!(number(-2.5).replace(',', "."), "-2.5");
    }

    #[test]
    fn a_text_follows_the_language_of_its_thread() {
        assert_eq!(MUTE.get(), "Stumm");
        set_language(Language::English);
        assert_eq!(MUTE.get(), "Mute");
        set_language(Language::German);
        assert_eq!(MUTE.to_string(), "Stumm");
        assert_eq!(readout(87.5, "dB SPL"), "87,5 dB SPL");
        set_language(Language::English);
        assert_eq!(readout(87.5, "dB SPL"), "87.5 dB SPL");
        set_language(Language::German);
    }

    #[test]
    fn a_tiny_move_down_reads_no_minus_zero() {
        assert_eq!(percent_move(-0.3), "+0 %");
        assert_eq!(percent_move(10.4), "+10 %");
    }
}
