//! The symbols on buttons, as characters of the embedded Tabler Icons subset
//! (`assets/fonts/TablerIcons-subset.ttf`, see `SOURCES.md` there). The subset holds exactly
//! these codepoints; rebuild it when this list changes.

pub const MUTE: char = '\u{F1C3}';
pub const IDENTIFY: char = '\u{EA51}';
pub const STANDBY: char = '\u{F228}';
pub const EQ: char = '\u{EC38}';
/// A list of settings: the speaker's panel and the groups window both are one.
pub const DETAILS: char = '\u{EF40}';
pub const SEARCH: char = '\u{FDAA}';
pub const ADD: char = '\u{EB0B}';
pub const GROUPS: char = '\u{EEF7}';
pub const COMPACT: char = '\u{EAD8}';
pub const HISTORY: char = '\u{EBEA}';
pub const SETTINGS: char = '\u{EB20}';
pub const HELP: char = '\u{F91D}';
pub const EDIT: char = '\u{EB04}';
pub const RESPONSE_TIME: char = '\u{ED23}';
pub const DIM: char = '\u{EB4F}';
pub const LEVEL: char = '\u{EC37}';
pub const INPUT: char = '\u{F00A}';
/// Tabler `alert-triangle`: the toolbar's clip list.
pub const CLIPS: char = '\u{EA06}';

/// Every symbol above, for the subset font and its test.
pub const ALL: [char; 18] = [
    MUTE,
    IDENTIFY,
    STANDBY,
    EQ,
    DETAILS,
    SEARCH,
    ADD,
    GROUPS,
    COMPACT,
    HISTORY,
    SETTINGS,
    HELP,
    EDIT,
    RESPONSE_TIME,
    DIM,
    LEVEL,
    INPUT,
    CLIPS,
];
