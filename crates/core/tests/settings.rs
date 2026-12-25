use neumann_control_core::settings::{
    load, load_checked, load_untouched, save, BandCurves, ButtonLabels, ColorChoice, ColorSettings,
    CompactButton, CrossoverGuard, DelayUnit, Design, DeskSettings, EqPreset, GroupSettings,
    GroupStrip, Language, LanguageChoice, Linkable, LoadOutcome, ManualSpeaker, MeterFloor,
    OutputsView, Settings, SettingsPreset, StoredStripLayout, StripElement, SystemAudioSettings,
    ThemeChoice, WindowGeometry, WindowPosition, SETTINGS_FILE,
};
use neumann_control_core::ssc::wire::SscPath;
use std::fs;

fn sample() -> Settings {
    Settings {
        manual: vec![
            ManualSpeaker {
                address: "fe80::2a36:38ff:fe12:3456".to_string(),
                port: 45,
                serial: Some("SIM0001234".to_string()),
            },
            ManualSpeaker {
                address: "192.0.2.10".to_string(),
                port: 45,
                serial: None,
            },
        ],
        window: Some(WindowGeometry {
            x: 10.0,
            y: 20.0,
            width: 800.0,
            height: 600.0,
            maximized: false,
        }),
        desk: DeskSettings::default(),
        ..Settings::default()
    }
}

/// The windows of their own keep their places across a restart, one per kind.
#[test]
fn window_places_survive_a_save() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings::default();
    let place = WindowGeometry {
        x: 10.0,
        y: 20.0,
        width: 640.0,
        height: 480.0,
        maximized: false,
    };
    settings.windows.insert("eq".to_owned(), place);
    save(&settings, &path).unwrap();
    assert_eq!(load(&path).windows["eq"], place);
}

#[test]
fn missing_file_gives_default() {
    let directory = tempfile::tempdir().unwrap();
    let loaded = load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(loaded, Settings::default());
}

#[test]
fn round_trip_keeps_values() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    save(&sample(), &path).unwrap();
    assert_eq!(load(&path), sample());
    assert!(!directory
        .path()
        .join(format!("{SETTINGS_FILE}.tmp"))
        .exists());
}

#[test]
fn save_replaces_existing_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    save(&Settings::default(), &path).unwrap();
    save(&sample(), &path).unwrap();
    assert_eq!(load(&path), sample());
}

/// What desk settings that cannot be read load as: the defaults, with the crossovers protected.
fn unread_desk() -> DeskSettings {
    DeskSettings {
        crossovers: CrossoverGuard::Protected,
        ..DeskSettings::default()
    }
}

/// What a file that cannot be read loads as.
fn unread_settings() -> Settings {
    Settings {
        desk: unread_desk(),
        ..Settings::default()
    }
}

#[test]
fn malformed_file_is_moved_aside() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, "{ not json").unwrap();
    assert_eq!(load(&path), unread_settings());
    assert!(!path.exists());
    assert_eq!(
        fs::read_to_string(directory.path().join(format!("{SETTINGS_FILE}.bad"))).unwrap(),
        "{ not json"
    );
}

#[test]
fn existing_bad_file_is_never_overwritten() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(
        directory.path().join(format!("{SETTINGS_FILE}.bad")),
        "first",
    )
    .unwrap();
    fs::write(&path, "second").unwrap();
    assert_eq!(load(&path), unread_settings());
    assert_eq!(
        fs::read_to_string(directory.path().join(format!("{SETTINGS_FILE}.bad"))).unwrap(),
        "first"
    );
    assert_eq!(
        fs::read_to_string(directory.path().join(format!("{SETTINGS_FILE}.bad.1"))).unwrap(),
        "second"
    );
}

#[test]
fn a_wrong_type_falls_back_and_keeps_a_copy() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"manual": "oops"}"#).unwrap();
    assert_eq!(load(&path), Settings::default());
    assert!(directory
        .path()
        .join(format!("{SETTINGS_FILE}.bad"))
        .exists());
}

#[test]
fn unknown_and_missing_fields_are_tolerated() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(
        &path,
        r#"{"future": 1, "manual": [{"address": "192.0.2.10", "port": 45, "extra": true}]}"#,
    )
    .unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.manual.len(), 1);
    assert_eq!(loaded.manual[0].serial, None);
    assert_eq!(loaded.window, None);
    assert!(path.exists());
}

/// Values of a newer version would be dropped by the next save: a copy keeps them, as for
/// values that are not understood.
#[test]
fn values_of_a_newer_version_keep_a_copy() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let text = r#"{"future": {"feature": 1}, "desk": {"compact": true, "newer": "x"}}"#;
    fs::write(&path, text).unwrap();
    let loaded = load_checked(&path);
    assert_eq!(loaded.outcome, LoadOutcome::PartlyUnderstood);
    assert!(loaded.settings.desk.compact);
    let copy = directory.path().join(format!("{SETTINGS_FILE}.bad"));
    assert_eq!(fs::read_to_string(copy).unwrap(), text);
}

#[test]
fn a_file_of_this_version_is_read_without_a_copy() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    save(&sample(), &path).unwrap();
    assert_eq!(load_checked(&path).outcome, LoadOutcome::Read);
    assert!(!directory
        .path()
        .join(format!("{SETTINGS_FILE}.bad"))
        .exists());
}

/// A run without the folder's lock writes nothing there, not even to set a file aside: an
/// unreadable one is left as it is (and not saved over), a partly understood one gets no copy.
#[test]
fn loading_without_the_lock_leaves_the_folder_as_it_was() {
    let cases = [
        ("{not json", LoadOutcome::Untouchable),
        (r#"{"desk": 3}"#, LoadOutcome::NotCopied),
    ];
    for (text, outcome) in cases {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(SETTINGS_FILE);
        fs::write(&path, text).unwrap();
        assert_eq!(load_untouched(&path).outcome, outcome, "{text}");
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        let files = fs::read_dir(directory.path()).unwrap().count();
        assert_eq!(files, 1, "{text}");
    }
}

/// The desk's look is not worth the remembered speakers.
#[test]
fn a_desk_of_the_wrong_type_keeps_the_speakers() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let text = r#"{"desk": 3, "manual": [{"address": "192.0.2.10", "port": 45}]}"#;
    fs::write(&path, text).unwrap();
    let loaded = load_checked(&path);
    assert_eq!(loaded.outcome, LoadOutcome::PartlyUnderstood);
    assert_eq!(loaded.settings.manual.len(), 1);
    assert_eq!(loaded.settings.desk, unread_desk());
}

/// A file that can be neither read nor moved aside (held open by another program) must not
/// be written over with the defaults.
#[cfg(windows)]
#[test]
fn a_file_that_cannot_be_read_or_moved_is_untouchable() {
    use std::os::windows::fs::OpenOptionsExt;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    save(&sample(), &path).unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    assert_eq!(load_checked(&path).outcome, LoadOutcome::Untouchable);
    drop(held);
    assert_eq!(load(&path), sample());
}

#[test]
fn old_settings_file_loads_with_desk_defaults() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"manual":[],"window":null}"#).unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.desk, DeskSettings::default());
    assert_eq!(loaded.desk.theme, ThemeChoice::System);
    assert_eq!(loaded.desk.meter_floor.db(), -120.0);
    assert!(loaded.desk.show_response_times);
    assert_eq!(loaded.desk.language, LanguageChoice::System);
    assert!(!loaded.desk.compact);
    assert_eq!(loaded.compact_window, None);
}

#[test]
fn desk_settings_round_trip() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let settings = Settings {
        desk: DeskSettings {
            theme: ThemeChoice::Dark,
            meter_floor: MeterFloor::Minus60,
            show_response_times: false,
            language: LanguageChoice::English,
            compact: true,
            crossovers: CrossoverGuard::Open,
            ..DeskSettings::default()
        },
        compact_window: Some(WindowGeometry {
            x: 10.0,
            y: 20.0,
            width: 400.0,
            height: 300.0,
            maximized: false,
        }),
        ..Settings::default()
    };
    save(&settings, &path).unwrap();
    assert_eq!(load(&path), settings);
}

#[test]
fn old_settings_file_loads_without_groups() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"manual":[],"window":null}"#).unwrap();
    let loaded = load(&path);
    assert!(loaded.groups.is_empty());
    assert!(loaded.order.is_empty());
}

#[test]
fn groups_and_order_round_trip() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let settings = Settings {
        groups: vec![GroupSettings {
            name: "Front".to_owned(),
            color: 1,
            color_choice: ColorChoice::Default,
            members: vec!["serial:SIM0001234".to_owned()],
            linked: vec![Linkable::Level, Linkable::Mute],
            strip: GroupStrip::Hidden,
        }],
        order: vec![
            "serial:SIM0001234".to_owned(),
            "serial:SIM0007500".to_owned(),
        ],
        ..Settings::default()
    };
    save(&settings, &path).unwrap();
    assert_eq!(load(&path), settings);
}

/// A group's strip is shown unless it was switched off: older files, without the key, keep it,
/// and a shown one is not written at all.
#[test]
fn a_group_strip_is_shown_unless_switched_off() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"groups": [{"name": "Front", "members": []}]}"#).unwrap();
    let mut settings = load(&path);
    assert_eq!(settings.groups[0].strip, GroupStrip::Shown);
    save(&settings, &path).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("strip"));
    settings.groups[0].strip = GroupStrip::Hidden;
    save(&settings, &path).unwrap();
    assert_eq!(load(&path).groups[0].strip, GroupStrip::Hidden);
}

/// A fitted window's place is kept per mode, apart from a chosen window, and an unreadable one
/// costs only itself.
#[test]
fn each_mode_keeps_the_place_of_its_fitted_window() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings::default();
    let desk = WindowPosition { x: 40.0, y: 60.0 };
    let compact = WindowPosition { x: 900.0, y: 20.0 };
    settings.remember_place(desk);
    settings.desk.compact = true;
    settings.remember_place(compact);
    save(&settings, &path).unwrap();
    let mut loaded = load(&path);
    assert_eq!(loaded.place_of_mode(), Some(compact));
    loaded.desk.compact = false;
    assert_eq!(loaded.place_of_mode(), Some(desk));
    assert_eq!(loaded.window_of_mode(), None);
    fs::write(&path, r#"{"window_place": "left", "manual": []}"#).unwrap();
    assert_eq!(load(&path).place_of_mode(), None);
}

#[test]
fn each_mode_keeps_its_own_window() {
    let desk = WindowGeometry {
        x: 0.0,
        y: 0.0,
        width: 900.0,
        height: 600.0,
        maximized: false,
    };
    let compact = WindowGeometry {
        width: 480.0,
        height: 360.0,
        maximized: false,
        ..desk
    };
    let mut settings = Settings::default();
    assert_eq!(
        settings.switch_mode(Some(desk)),
        None,
        "compact never had a window"
    );
    assert!(settings.desk.compact);
    assert_eq!(settings.switch_mode(Some(compact)), Some(desk));
    assert!(!settings.desk.compact);
    assert_eq!(settings.switch_mode(None), Some(compact));
    assert_eq!(settings.window_of_mode(), Some(compact));
}

/// Buttons show words and symbols unless chosen otherwise; a choice is kept, and one this
/// version does not know reads as the default.
#[test]
fn the_button_labels_default_to_words_and_symbols_and_are_kept() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings::default();
    assert_eq!(settings.desk.button_labels, ButtonLabels::TextAndSymbols);
    settings.desk.button_labels = ButtonLabels::Text;
    save(&settings, &path).unwrap();
    assert_eq!(load(&path).desk.button_labels, ButtonLabels::Text);
    fs::write(&path, r#"{"desk": {"button_labels": "Emoji"}}"#).unwrap();
    assert_eq!(load(&path).desk.button_labels, ButtonLabels::TextAndSymbols);
}

#[test]
fn a_value_this_version_does_not_know_costs_only_that_value() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    // As a later version or a hand edit might leave it: an unknown language and meter floor,
    // a group without a colour, a speaker entry without a port.
    let text = r#"{
        "manual": [{"address": "fe80::1%7", "port": 45, "serial": "SIM1"}, {"address": "fe80::2%7"}],
        "desk": {"language": "French", "meter_floor": "Minus200", "show_response_times": false,
                 "delay_unit": "Furlongs"},
        "groups": [
            {"name": "Front", "members": ["serial:SIM1"], "linked": ["Level", "Delay"]},
            {"name": "Sub", "color": 1, "members": []}
        ],
        "order": ["serial:SIM1"]
    }"#;
    fs::write(&path, text).unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.manual.len(), 1, "the readable speaker stays");
    assert_eq!(loaded.desk.language, LanguageChoice::System);
    assert_eq!(loaded.desk.meter_floor, MeterFloor::Minus120);
    assert_eq!(loaded.desk.delay_unit, DelayUnit::Milliseconds);
    assert!(
        !loaded.desk.show_response_times,
        "a readable neighbour stays"
    );
    // A group keeps its members when its colour is missing or a link is unknown.
    assert_eq!(loaded.groups.len(), 2);
    assert_eq!(loaded.groups[0].members, vec!["serial:SIM1".to_owned()]);
    assert_eq!(loaded.groups[0].linked, vec![Linkable::Level]);
    assert_eq!(loaded.groups[1].color, 1);
    assert_eq!(loaded.order, vec!["serial:SIM1".to_owned()]);
    // The original stays readable for whoever wants the dropped values back.
    let copy = directory.path().join(format!("{SETTINGS_FILE}.bad"));
    assert_eq!(fs::read_to_string(copy).unwrap(), text);
    assert!(path.exists());
}

#[test]
fn an_unreadable_file_is_moved_aside_not_taken_for_missing() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    // A folder in its place cannot be read, and is not "not found" either.
    fs::create_dir(&path).unwrap();
    assert_eq!(load(&path), unread_settings());
    assert!(!path.exists());
    let set_aside = directory.path().join(format!("{SETTINGS_FILE}.bad"));
    assert!(set_aside.is_dir());
}

#[test]
fn an_unknown_list_entry_alone_keeps_a_copy_of_the_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let text = r#"{"manual": [{"address": "fe80::2%7"}]}"#;
    fs::write(&path, text).unwrap();
    assert!(load(&path).manual.is_empty());
    let copy = directory.path().join(format!("{SETTINGS_FILE}.bad"));
    assert_eq!(fs::read_to_string(copy).unwrap(), text);
}

#[test]
fn a_single_unknown_value_keeps_a_copy_of_the_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let text = r#"{"desk": {"language": "French"}}"#;
    fs::write(&path, text).unwrap();
    assert_eq!(load(&path).desk.language, LanguageChoice::System);
    let copy = directory.path().join(format!("{SETTINGS_FILE}.bad"));
    assert_eq!(fs::read_to_string(copy).unwrap(), text);
}

#[test]
fn a_file_of_the_previous_version_keeps_its_speakers_and_window() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    // Before groups, order, language and the compact mode existed.
    let text = r#"{
        "manual": [{"address": "fe80::1%7", "port": 45, "serial": "SIM1"}],
        "window": {"x": 10.0, "y": 20.0, "width": 900.0, "height": 600.0},
        "desk": {"theme": "Dark", "meter_floor": "Minus90", "show_response_times": false}
    }"#;
    fs::write(&path, text).unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.manual[0].serial.as_deref(), Some("SIM1"));
    assert_eq!(
        loaded.window_of_mode().map(|window| window.width),
        Some(900.0)
    );
    assert_eq!(loaded.desk.theme, ThemeChoice::Dark);
    assert_eq!(loaded.desk.meter_floor, MeterFloor::Minus90);
    assert!(!directory
        .path()
        .join(format!("{SETTINGS_FILE}.bad"))
        .exists());
}

#[test]
fn a_stored_language_keeps_its_choice() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"manual":[],"desk":{"language":"German"}}"#).unwrap();
    assert_eq!(load(&path).desk.language, LanguageChoice::German);
}

#[test]
fn like_windows_follows_the_system_language() {
    assert_eq!(
        LanguageChoice::System.resolve(Language::English),
        Language::English
    );
    assert_eq!(
        LanguageChoice::System.resolve(Language::German),
        Language::German
    );
    assert_eq!(
        LanguageChoice::German.resolve(Language::English),
        Language::German
    );
    assert_eq!(
        LanguageChoice::English.resolve(Language::German),
        Language::English
    );
}

#[test]
fn a_stored_crossover_choice_is_kept_and_nonsense_falls_back_to_protected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"manual":[],"desk":{"crossovers":"Protected"}}"#).unwrap();
    assert_eq!(load(&path).desk.crossovers, CrossoverGuard::Protected);
    fs::write(&path, r#"{"manual":[],"desk":{"crossovers":"maybe"}}"#).unwrap();
    assert_eq!(load(&path).desk.crossovers, CrossoverGuard::Protected);
    fs::write(&path, r#"{"manual":[],"desk":{"crossovers":"Open"}}"#).unwrap();
    assert_eq!(load(&path).desk.crossovers, CrossoverGuard::Open);
}

#[test]
fn presets_round_trip_and_a_broken_one_is_left_out() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let settings = Settings {
        presets: vec![SettingsPreset {
            name: "Night".to_owned(),
            product: "KH 120 II".to_owned(),
            values: [("audio/out/level".to_owned(), serde_json::json!(80.0))].into(),
        }],
        eq_presets: vec![EqPreset {
            name: "Flat-ish".to_owned(),
            bands: 2,
            leaves: [("gain".to_owned(), serde_json::json!([0.0, 1.0]))].into(),
        }],
        ..Settings::default()
    };
    save(&settings, &path).unwrap();
    assert_eq!(load(&path), settings);
    fs::write(
        &path,
        r#"{"manual":[],"presets":[{"name":"ok","product":"KH 750","values":{}},{"name":3}],"eq_presets":"no"}"#,
    )
    .unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.presets.len(), 1);
    assert!(loaded.eq_presets.is_empty());
}

#[test]
fn the_windows_volume_strip_is_off_unless_chosen() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"manual":[]}"#).unwrap();
    assert_eq!(load(&path).system_audio, SystemAudioSettings::default());
    assert!(!load(&path).system_audio.shown);
    fs::write(
        &path,
        r#"{"manual":[],"system_audio":{"shown":true,"device":"{0.0.0.00000000}.{id}"}}"#,
    )
    .unwrap();
    let loaded = load(&path).system_audio;
    assert!(loaded.shown);
    assert_eq!(loaded.device.as_deref(), Some("{0.0.0.00000000}.{id}"));
    fs::write(&path, r#"{"manual":[],"system_audio":7}"#).unwrap();
    assert_eq!(load(&path).system_audio, SystemAudioSettings::default());
}

#[test]
fn the_eq_display_keeps_its_choices_and_falls_back_on_nonsense() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"manual":[]}"#).unwrap();
    let display = load(&path).eq_display;
    assert_eq!(display.band_curves, BandCurves::All);
    assert!(display.band_colors.is_empty() && display.curve_colors.is_empty());
    fs::write(
        &path,
        r##"{"manual":[],"eq_display":{"band_curves":"ChosenAndHovered","band_colors":{"3":"#ff0000"},"curve_colors":{"eq2":"#00ff00"}}}"##,
    )
    .unwrap();
    let display = load(&path).eq_display;
    assert_eq!(display.band_curves, BandCurves::ChosenAndHovered);
    assert_eq!(
        display.band_colors.get("3").map(String::as_str),
        Some("#ff0000")
    );
    assert_eq!(
        display.curve_colors.get("eq2").map(String::as_str),
        Some("#00ff00")
    );
    fs::write(
        &path,
        r#"{"manual":[],"eq_display":{"band_curves":"sometimes"}}"#,
    )
    .unwrap();
    assert_eq!(load(&path).eq_display.band_curves, BandCurves::All);
}

/// A file from before the setting hides the master, as a new install does.
#[test]
fn a_file_without_the_master_choice_hides_it() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"desk": {"show_response_times": false}}"#).unwrap();
    assert!(!load(&path).desk.show_master);
}

/// The lowest level a meter shows, in 10 dB steps from -120 to -30 dB.
#[test]
fn the_meter_floors_go_in_10_db_steps() {
    let floors: Vec<f64> = MeterFloor::ALL.iter().map(|floor| floor.db()).collect();
    let steps: Vec<f64> = (3..=12).rev().map(|tens| -10.0 * f64::from(tens)).collect();
    assert_eq!(floors, steps);
}

/// Files written with the three floors before keep them.
#[test]
fn earlier_meter_floors_still_load() {
    for (name, db) in [("Minus120", -120.0), ("Minus90", -90.0), ("Minus60", -60.0)] {
        let floor: MeterFloor = serde_json::from_str(&format!("\"{name}\"")).unwrap();
        assert_eq!(floor.db(), db);
    }
}

fn element(text: &str) -> StripElement {
    StripElement::Path(SscPath::parse(text).unwrap())
}

#[test]
fn strip_layouts_round_trip() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings::default();
    let layout = StoredStripLayout {
        above: vec![element("audio/out/phaseinversion")],
        below: vec![element("audio/out/mute"), StripElement::Eq],
    };
    settings
        .desk
        .strip_layouts
        .insert("KH 120 II".to_owned(), layout);
    save(&settings, &path).unwrap();
    assert_eq!(load(&path), settings);
}

#[test]
fn a_file_without_strip_layouts_loads_none() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"desk": {"compact": false}}"#).unwrap();
    assert!(load(&path).desk.strip_layouts.is_empty());
    assert!(!directory
        .path()
        .join(format!("{SETTINGS_FILE}.bad"))
        .exists());
}

#[test]
fn an_unreadable_strip_element_is_left_out_and_keeps_a_copy() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let text = r#"{"desk": {"strip_layouts": {"KH 120 II": {"above": ["audio//out", "audio/out/delay"], "below": []}}}}"#;
    fs::write(&path, text).unwrap();
    let layouts = load(&path).desk.strip_layouts;
    assert_eq!(layouts["KH 120 II"].above, vec![element("audio/out/delay")]);
    let copy = directory.path().join(format!("{SETTINGS_FILE}.bad"));
    assert_eq!(fs::read_to_string(copy).unwrap(), text);
}

/// A switch that cannot be read takes the same default as one not there: the response times
/// were shown when the key was missing and hidden when its value was not understood.
#[test]
fn an_unreadable_response_time_switch_keeps_its_default() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"desk": {"show_response_times": "yes"}}"#).unwrap();
    let desk = load(&path).desk;
    assert_eq!(
        desk.show_response_times,
        DeskSettings::default().show_response_times
    );
}

/// Clip counting is on for a settings file of an older version and where the switch cannot be
/// read.
#[test]
fn clip_counting_is_on_unless_switched_off() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"desk": {}}"#).unwrap();
    assert!(load(&path).desk.clip_history);
    fs::write(&path, r#"{"desk": {"clip_history": "yes"}}"#).unwrap();
    assert!(load(&path).desk.clip_history);
    fs::write(&path, r#"{"desk": {"clip_history": false}}"#).unwrap();
    assert!(!load(&path).desk.clip_history);
}

/// A map field that is no map (a later version's list, a hand edit) is left out alone: the
/// remembered speakers beside it stay.
#[test]
fn a_map_field_that_is_no_map_keeps_the_speakers() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let text = r#"{"manual":[{"address":"fe80::1%7","port":45}],"windows":[1,2],"known":"x"}"#;
    fs::write(&path, text).unwrap();
    let loaded = load_checked(&path);
    assert_eq!(loaded.outcome, LoadOutcome::PartlyUnderstood);
    assert_eq!(loaded.settings.manual.len(), 1);
    assert!(loaded.settings.windows.is_empty() && loaded.settings.known.is_empty());
}

#[test]
fn compact_layouts_round_trip() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings::default();
    let switch = CompactButton::Switch(SscPath::parse("device/identification/visual").unwrap());
    let buttons = vec![CompactButton::Details, switch, CompactButton::Eq];
    settings
        .desk
        .compact_layouts
        .insert("KH 750".to_owned(), buttons);
    save(&settings, &path).unwrap();
    assert_eq!(load(&path), settings);
}

#[test]
fn an_unreadable_compact_button_is_left_out_alone() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let text =
        r#"{"desk": {"compact_layouts": {"KH 750": ["audio//out", "details"], "KH 80": 3}}}"#;
    fs::write(&path, text).unwrap();
    let layouts = load(&path).desk.compact_layouts;
    assert_eq!(layouts["KH 750"], vec![CompactButton::Details]);
    assert!(!layouts.contains_key("KH 80"));
}

/// Every map the settings keep by name keeps its readable entries when one is not understood;
/// before, one bad colour or window place took all of them.
#[test]
fn every_settings_map_keeps_its_readable_entries() {
    type Count = fn(&Settings) -> usize;
    let cases: [(&str, Count); 5] = [
        (
            r#"{"windows": {"eq a": {"x": 1, "y": 2, "width": 300, "height": 200}, "eq b": 5}}"#,
            |settings| settings.windows.len(),
        ),
        (
            r#"{"strip_colors": {"serial:A": "off", "serial:B": {"palette": 3}}}"#,
            |settings| settings.strip_colors.len(),
        ),
        (
            r#"{"known": {"SIM0001234": {"name": "L", "product": "KH 120 II"}, "SIM0001235": 7}}"#,
            |settings| settings.known.len(),
        ),
        (
            r##"{"eq_display": {"band_colors": {"1": "#112233", "2": 9}}}"##,
            |settings| settings.eq_display.band_colors.len(),
        ),
        (
            r##"{"eq_display": {"curve_colors": {"eq2": "#112233", "eq1": false}}}"##,
            |settings| settings.eq_display.curve_colors.len(),
        ),
    ];
    for (text, count) in cases {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(SETTINGS_FILE);
        fs::write(&path, text).unwrap();
        assert_eq!(count(&load(&path)), 1, "{text}");
    }
}

/// Open is the choice of a fresh install, not of a file that cannot be read: an unreadable desk
/// block or a file set aside left the crossovers open, against "not understood is protected".
#[test]
fn crossovers_are_protected_when_their_settings_cannot_be_read() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    assert_eq!(load(&path).desk.crossovers, CrossoverGuard::Open, "no file");
    fs::write(&path, r#"{"manual":[],"desk":7}"#).unwrap();
    assert_eq!(
        load(&path).desk.crossovers,
        CrossoverGuard::Protected,
        "desk"
    );
    fs::write(&path, "not json").unwrap();
    assert_eq!(
        load(&path).desk.crossovers,
        CrossoverGuard::Protected,
        "file"
    );
}

/// Out of the box the master strip is hidden and the crossovers may be changed; a crossover value
/// that cannot be read still falls back to protected.
#[test]
fn the_master_is_hidden_and_the_crossovers_open_by_default() {
    let desk = DeskSettings::default();
    assert!(!desk.show_master);
    assert_eq!(desk.crossovers, CrossoverGuard::Open);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"desk": {"crossovers": 7}}"#).unwrap();
    assert_eq!(load(&path).desk.crossovers, CrossoverGuard::Protected);
}

#[test]
fn a_chosen_accent_colour_is_kept_and_a_file_without_one_has_none() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings::default();
    settings.desk.accent = Some("#a3a0d8".to_owned());
    save(&settings, &path).unwrap();
    assert_eq!(load(&path).desk.accent.as_deref(), Some("#a3a0d8"));

    // Files from before the choice existed, and the default written back, carry no entry.
    save(&Settings::default(), &path).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("accent"));
    assert_eq!(load(&path).desk.accent, None);
}

#[test]
fn an_accent_colour_that_is_not_text_costs_only_the_colour() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, r#"{"desk": {"theme": "Dark", "accent": 42}}"#).unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.desk.accent, None);
    assert_eq!(
        loaded.desk.theme,
        ThemeChoice::Dark,
        "a readable neighbour stays"
    );
}

#[test]
fn chosen_theme_colours_are_kept_and_none_are_written_without_a_choice() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings::default();
    let colors = &mut settings.desk.colors;
    colors
        .status
        .insert("connected".to_owned(), "#00ff00".to_owned());
    colors.light.insert("text".to_owned(), "#101010".to_owned());
    colors
        .dark
        .insert("chrome".to_owned(), "#202020".to_owned());
    colors.groups.insert("2".to_owned(), "#ff8800".to_owned());
    save(&settings, &path).unwrap();
    assert_eq!(load(&path).desk.colors, settings.desk.colors);

    save(&Settings::default(), &path).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("\"colors\""));
    assert_eq!(load(&path).desk.colors, ColorSettings::default());
}

#[test]
fn an_unreadable_theme_colour_costs_only_that_entry() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let text = r##"{"desk": {"theme": "Dark", "colors": {
        "status": {"connected": "#00ff00", "danger": 7},
        "dark": "not a map",
        "groups": {"1": "#123456"}
    }}}"##;
    fs::write(&path, text).unwrap();
    let colors = load(&path).desk.colors;
    assert_eq!(
        colors.status.get("connected").map(String::as_str),
        Some("#00ff00")
    );
    assert!(!colors.status.contains_key("danger"));
    assert!(colors.dark.is_empty());
    assert_eq!(colors.groups.get("1").map(String::as_str), Some("#123456"));
}

fn outcome_of(text: &str) -> LoadOutcome {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    fs::write(&path, text).unwrap();
    load_checked(&path).outcome
}

/// A map entry this version cannot read, or a map that is none, keeps a copy as a list entry
/// does; a map read in full keeps none.
#[test]
fn an_unreadable_map_entry_keeps_a_copy_and_a_readable_map_none() {
    for text in [
        r#"{"strip_colors": "red"}"#,
        r#"{"strip_colors": {"front": 5}}"#,
    ] {
        assert_eq!(outcome_of(text), LoadOutcome::PartlyUnderstood, "{text}");
    }
    assert_eq!(
        outcome_of(r#"{"strip_colors": {"front": "off"}}"#),
        LoadOutcome::Read
    );
}

/// A key of a newer version inside a list entry would be dropped by saving, as one at the top.
#[test]
fn a_newer_key_inside_a_list_entry_keeps_a_copy() {
    let text = r#"{"manual": [{"address": "fe80::2", "port": 45, "future": 1}]}"#;
    assert_eq!(outcome_of(text), LoadOutcome::PartlyUnderstood);
}

/// Empty lists, empty maps and `null` under an unknown key are what saving leaves out anyway.
#[test]
fn an_unknown_key_holding_nothing_keeps_no_copy() {
    for text in [
        r#"{"future": null}"#,
        r#"{"future": []}"#,
        r#"{"future": {}}"#,
    ] {
        assert_eq!(outcome_of(text), LoadOutcome::Read, "{text}");
    }
    for text in [r#"{"future": [1]}"#, r#"{"future": {"a": 1}}"#] {
        assert_eq!(outcome_of(text), LoadOutcome::PartlyUnderstood, "{text}");
    }
}

/// Each colour section alone survives saving: the colours are left out only when all are empty.
#[test]
fn each_colour_section_alone_is_saved() {
    let colour = || [("x".to_owned(), "#123456".to_owned())].into();
    let sections = [
        ColorSettings {
            status: colour(),
            ..ColorSettings::default()
        },
        ColorSettings {
            light: colour(),
            ..ColorSettings::default()
        },
        ColorSettings {
            dark: colour(),
            ..ColorSettings::default()
        },
        ColorSettings {
            groups: colour(),
            ..ColorSettings::default()
        },
    ];
    for colors in sections {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(SETTINGS_FILE);
        let settings = Settings {
            desk: DeskSettings {
                colors: colors.clone(),
                ..DeskSettings::default()
            },
            ..Settings::default()
        };
        save(&settings, &path).unwrap();
        assert_eq!(load(&path).desk.colors, colors);
    }
}

/// A group's own colour is saved; the default choice is left out of the file.
#[test]
fn a_group_colour_choice_is_saved_only_when_not_the_default() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let group = |name: &str, color_choice| GroupSettings {
        name: name.to_owned(),
        color: 0,
        color_choice,
        members: Vec::new(),
        linked: Vec::new(),
        strip: GroupStrip::default(),
    };
    let settings = Settings {
        groups: vec![
            group("Front", ColorChoice::Own("#a3a0d8".to_owned())),
            group("Rear", ColorChoice::Default),
        ],
        ..Settings::default()
    };
    save(&settings, &path).unwrap();
    assert_eq!(load(&path).groups, settings.groups);
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("color_choice").count(), 1, "{text}");
}

/// The KH 750's outputs tab remembers the picture; a file without the choice, or with one a later
/// version wrote, shows the columns.
#[test]
fn the_outputs_view_is_kept_and_falls_back_to_the_columns() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let settings = Settings {
        desk: DeskSettings {
            outputs_view: OutputsView::SignalPath,
            ..DeskSettings::default()
        },
        ..Settings::default()
    };
    save(&settings, &path).unwrap();
    assert_eq!(load(&path).desk.outputs_view, OutputsView::SignalPath);
    fs::write(
        &path,
        r#"{"desk": {"outputs_view": "Matrix", "compact": true}}"#,
    )
    .unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.desk.outputs_view, OutputsView::Columns);
    assert!(loaded.desk.compact, "the rest of the desk stays");
    assert_eq!(DeskSettings::default().outputs_view, OutputsView::Columns);
}

/// A file from before the second design, or with one a later version wrote, shows the classic one.
#[test]
fn the_design_is_kept_and_falls_back_to_the_classic_one() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings::default();
    assert_eq!(settings.desk.design, Design::Classic);
    settings.desk.design = Design::Plain;
    save(&settings, &path).unwrap();
    assert_eq!(load(&path).desk.design, Design::Plain);
    for text in [
        r#"{"desk": {"compact": true}}"#,
        r#"{"desk": {"design": "Brutalist", "compact": true}}"#,
    ] {
        fs::write(&path, text).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.desk.design, Design::Classic, "{text}");
        assert!(loaded.desk.compact, "the rest of the desk stays");
    }
}

fn sized(x: f32, y: f32) -> WindowGeometry {
    WindowGeometry {
        x,
        y,
        width: 900.0,
        height: 600.0,
        maximized: false,
    }
}

/// The other design needs other sizes, so the windows are fitted anew, but where they stood.
#[test]
fn another_design_forgets_the_window_sizes_and_keeps_their_places() {
    let mut settings = Settings {
        window: Some(sized(10.0, 20.0)),
        compact_window: Some(sized(30.0, 40.0)),
        ..Settings::default()
    };
    settings.forget_window_sizes();
    assert_eq!((settings.window, settings.compact_window), (None, None));
    let place = |x, y| Some(WindowPosition { x, y });
    assert_eq!(settings.window_place, place(10.0, 20.0));
    assert_eq!(settings.compact_window_place, place(30.0, 40.0));
}

/// A maximized window fits any design; made smaller it would jump away under the user.
#[test]
fn another_design_leaves_a_maximized_window_alone() {
    let maximized = WindowGeometry {
        maximized: true,
        ..sized(10.0, 20.0)
    };
    let mut settings = Settings {
        window: Some(maximized),
        compact_window: Some(sized(30.0, 40.0)),
        ..Settings::default()
    };
    settings.forget_window_sizes();
    assert_eq!(settings.window, Some(maximized));
    assert_eq!(settings.compact_window, None);
}
