//! The settings behind the toolbar's "Einstellungen", in a window of their own and in tabs: how
//! the desk looks, its colours, how it behaves, the EQ graph's display and what depends on the
//! system. Every change applies at once; the app saves it. Escape or the window's close button
//! close it.

use eframe::egui::{
    self, ComboBox, Context, Grid, Id, ScrollArea, TextStyle, TextWrapMode, Theme, Ui, Vec2,
    ViewportClass, ViewportId, WidgetText,
};
use neumann_control_core::settings::{
    BandCurves, ButtonLabels, CrossoverGuard, DelayUnit, Design, DeskSettings, EqDisplaySettings,
    LanguageChoice, MeterFloor, Settings, SystemAudioSettings, ThemeChoice,
};

use super::{escape_closes, placed, Opening};
use crate::desktop_entry::EntryState;
use crate::system_audio::AudioDevice;
use crate::texts;
use crate::texts::Text;
use crate::ui_kit::color_wheel::{color_row, picker_for, swatch};
use crate::ui_kit::eq_palette::{band_color, band_key, curve_color, hex, BAND_COLOR_COUNT};
use crate::ui_kit::theme::{
    group_color, group_color_count, group_key, ColorChoices, Tokens, BASE_COLORS, BORDER, CARD,
    CHROME, CONNECTED, CONNECTING, DANGER, FIELD, HOVER, INSET, STATUS_COLORS, TEXT, UNREACHABLE,
};

const WINDOW_ID: &str = "settings_window";
pub const SETTINGS_WINDOW_SIZE: [f32; 2] = [520.0, 640.0];
pub const SETTINGS_WINDOW_MIN_SIZE: [f32; 2] = [360.0, 300.0];
const SYSTEM_DEVICE_ID: &str = "system_audio_device";
const METER_FLOOR_ID: &str = "meter_floor";
const BAND_GRID_ID: &str = "band_colors";
const BASE_GRID_ID: &str = "base_colors";
/// The tab shown, kept for the run.
const TAB_ID: &str = "settings_tab";
/// What tells the pickers of the colours apart.
const ACCENT_KEY: &str = "accent";
const STATUS_KEY: &str = "status";
const LIGHT_KEY: &str = "light";
const DARK_KEY: &str = "dark";
const GROUP_KEY: &str = "group";
const BAND_KEY: &str = "band";
const CURVE_KEY: &str = "curve";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SettingsTab {
    #[default]
    Appearance,
    Colors,
    Desk,
    Eq,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsAction {
    None,
    Changed,
    Close,
    /// Outside the settings: changes no setting, so nothing is saved for it.
    MenuEntry(MenuEntryRequest),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEntryRequest {
    Write,
    Remove,
}

/// The application menu entry as the system tab shows it (Linux only).
pub struct MenuEntryView<'a> {
    pub state: &'a EntryState,
    /// What the last button did, until the settings open again.
    pub message: Option<&'a str>,
}

/// The settings window's viewport, to read where the user left it.
pub fn viewport() -> ViewportId {
    ViewportId::from_hash_of(Id::unique(WINDOW_ID))
}

/// Which of the settings that depend on the system or the run it offers (Linux has neither of
/// the first two).
#[derive(Clone, Copy)]
pub struct Offered {
    pub global_shortcuts: bool,
    pub system_audio: bool,
    /// The run writes a log (not without the folder's lock).
    pub detailed_log: bool,
}

/// `curve_labels`: each curve's settings key with its name, as the EQ window's tabs say it.
pub fn show(
    context: &Context,
    opening: Opening,
    settings: &mut Settings,
    offered: Offered,
    devices: &[AudioDevice],
    curve_labels: &[(String, String)],
    menu_entry: Option<MenuEntryView<'_>>,
) -> SettingsAction {
    let builder = super::window()
        .with_title(texts::SETTINGS_TITLE.get())
        .with_min_inner_size(SETTINGS_WINDOW_MIN_SIZE);
    let builder = placed(builder, opening, Vec2::from(SETTINGS_WINDOW_SIZE));
    context.show_viewport_immediate(viewport(), builder, |ui, class| {
        super::note_repaint_causes(ui);
        let mut scrolled = |ui: &mut Ui| {
            let tab = tab_bar(ui, offered, menu_entry.is_some());
            ui.separator();
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    contents(
                        ui,
                        tab,
                        settings,
                        offered,
                        devices,
                        curve_labels,
                        menu_entry.as_ref(),
                    )
                })
                .inner
        };
        let action = match class {
            ViewportClass::EmbeddedWindow => scrolled(ui),
            _ => egui::CentralPanel::default().show(ui, scrolled).inner,
        };
        let escape = escape_closes(ui, Id::unique(WINDOW_ID));
        let close_requested = ui.input(|input| input.viewport().close_requested());
        if escape || close_requested {
            return SettingsAction::Close;
        }
        action
    })
}

/// Whether the system tab has anything to set: on Linux without a log or a menu entry it has not.
fn offers_system(offered: Offered, menu_entry: bool) -> bool {
    offered.system_audio || offered.global_shortcuts || offered.detailed_log || menu_entry
}

fn tab_bar(ui: &mut Ui, offered: Offered, menu_entry: bool) -> SettingsTab {
    let id = Id::unique(TAB_ID);
    let mut tab = ui
        .data(|data| data.get_temp::<SettingsTab>(id))
        .unwrap_or_default();
    let mut tabs = vec![
        (SettingsTab::Appearance, texts::THEME),
        (SettingsTab::Colors, texts::SETTINGS_COLORS),
        (SettingsTab::Desk, texts::SETTINGS_DESK),
        (SettingsTab::Eq, texts::EQ_DISPLAY),
    ];
    if offers_system(offered, menu_entry) {
        tabs.push((SettingsTab::System, texts::SETTINGS_SYSTEM));
    }
    if !tabs.iter().any(|(shown, _)| *shown == tab) {
        tab = SettingsTab::default();
    }
    ui.horizontal_wrapped(|ui| {
        for (choice, label) in tabs {
            ui.selectable_value(&mut tab, choice, label);
        }
    });
    ui.data_mut(|data| data.insert_temp(id, tab));
    tab
}

fn contents(
    ui: &mut Ui,
    tab: SettingsTab,
    settings: &mut Settings,
    offered: Offered,
    devices: &[AudioDevice],
    curve_labels: &[(String, String)],
    menu_entry: Option<&MenuEntryView<'_>>,
) -> SettingsAction {
    let before = (
        settings.desk.clone(),
        settings.system_audio.clone(),
        settings.eq_display.clone(),
    );
    let mut request = None;
    match tab {
        SettingsTab::Appearance => appearance(ui, &mut settings.desk),
        SettingsTab::Colors => colors(ui, &mut settings.desk),
        SettingsTab::Desk => desk_behaviour(ui, &mut settings.desk),
        SettingsTab::Eq => eq_display(ui, &mut settings.eq_display, curve_labels),
        SettingsTab::System => request = system(ui, settings, offered, devices, menu_entry),
    }
    if let Some(request) = request {
        return SettingsAction::MenuEntry(request);
    }
    let after = (
        settings.desk.clone(),
        settings.system_audio.clone(),
        settings.eq_display.clone(),
    );
    if after != before {
        return SettingsAction::Changed;
    }
    SettingsAction::None
}

fn appearance(ui: &mut Ui, desk: &mut DeskSettings) {
    ui.label(texts::DESIGN);
    ui.horizontal(|ui| {
        ui.radio_value(&mut desk.design, Design::Classic, texts::DESIGN_CLASSIC);
        ui.radio_value(&mut desk.design, Design::Plain, texts::DESIGN_PLAIN);
    });
    ui.label(texts::THEME_MODE);
    ui.horizontal(|ui| {
        ui.radio_value(&mut desk.theme, ThemeChoice::System, texts::LIKE_SYSTEM);
        ui.radio_value(&mut desk.theme, ThemeChoice::Light, texts::THEME_LIGHT);
        ui.radio_value(&mut desk.theme, ThemeChoice::Dark, texts::THEME_DARK);
    });
    ui.label(texts::LANGUAGE_LABEL);
    ui.horizontal(|ui| {
        let language = &mut desk.language;
        ui.radio_value(language, LanguageChoice::System, texts::LIKE_SYSTEM);
        ui.radio_value(language, LanguageChoice::German, texts::LANGUAGE_GERMAN);
        ui.radio_value(language, LanguageChoice::English, texts::LANGUAGE_ENGLISH);
    });
    ui.label(texts::BUTTON_LABELS);
    ui.horizontal(|ui| {
        let labels = &mut desk.button_labels;
        ui.radio_value(labels, ButtonLabels::Text, texts::LABELS_TEXT);
        ui.radio_value(labels, ButtonLabels::TextAndSymbols, texts::LABELS_BOTH);
        ui.radio_value(labels, ButtonLabels::Symbols, texts::LABELS_SYMBOLS);
    });
}

/// The accent, the status, base and group colours, each on a swatch that opens its picker.
fn colors(ui: &mut Ui, desk: &mut DeskSettings) {
    let choices = ColorChoices::of(desk);
    let current = Tokens::current(ui.ctx());
    if let Some(colour) = color_row(ui, ACCENT_KEY, texts::ACCENT_COLOR.get(), current.accent) {
        desk.accent = Some(hex(colour));
    }
    if ui.button(texts::DEFAULT_COLOR).clicked() {
        desk.accent = None;
    }
    ui.separator();
    ui.strong(texts::STATUS_COLORS);
    for name in STATUS_COLORS {
        let shown = current.named(name).unwrap_or_default();
        let key = format!("{STATUS_KEY}:{name}");
        if let Some(colour) = color_row(ui, &key, color_name(name).get(), shown) {
            desk.colors.status.insert(name.to_owned(), hex(colour));
        }
    }
    if ui.button(texts::DEFAULT_COLORS).clicked() {
        desk.colors.status.clear();
    }
    ui.separator();
    base_colors(ui, desk, &choices);
    ui.separator();
    ui.strong(texts::GROUP_COLORS);
    for place in 0..group_color_count() {
        let key = format!("{GROUP_KEY}:{place}");
        let name = texts::group_color_name(place + 1);
        let shown = group_color(ui.ctx(), place);
        if let Some(colour) = color_row(ui, &key, &name, shown) {
            desk.colors.groups.insert(group_key(place), hex(colour));
        }
    }
    if ui.button(texts::DEFAULT_COLORS).clicked() {
        desk.colors.groups.clear();
    }
}

/// One row per base colour with a swatch for each theme, as each theme has its own.
fn base_colors(ui: &mut Ui, desk: &mut DeskSettings, choices: &ColorChoices) {
    let themes = [
        (Theme::Light, LIGHT_KEY, texts::THEME_LIGHT),
        (Theme::Dark, DARK_KEY, texts::THEME_DARK),
    ];
    ui.strong(texts::BASE_COLORS);
    Grid::new(BASE_GRID_ID).show(ui, |ui| {
        ui.label("");
        for (_, _, theme_name) in themes {
            ui.label(theme_name);
        }
        ui.end_row();
        for name in BASE_COLORS {
            ui.label(color_name(name));
            for (theme, theme_key, theme_name) in themes {
                let shown = Tokens::chosen(theme, choices)
                    .named(name)
                    .unwrap_or_default();
                let label = texts::base_color_in(color_name(name).get(), theme_name.get());
                swatch(ui, &format!("{theme_key}:{name}"), &label, shown);
            }
            ui.end_row();
        }
    });
    for (theme, theme_key, _) in themes {
        for name in BASE_COLORS {
            let shown = Tokens::chosen(theme, choices)
                .named(name)
                .unwrap_or_default();
            let Some(colour) = picker_for(ui, &format!("{theme_key}:{name}"), shown) else {
                continue;
            };
            let chosen = match theme {
                Theme::Light => &mut desk.colors.light,
                Theme::Dark => &mut desk.colors.dark,
            };
            chosen.insert(name.to_owned(), hex(colour));
        }
    }
    if ui.button(texts::DEFAULT_COLORS).clicked() {
        desk.colors.light.clear();
        desk.colors.dark.clear();
    }
}

fn color_name(name: &str) -> Text {
    match name {
        CONNECTED => texts::COLOR_CONNECTED,
        CONNECTING => texts::COLOR_CONNECTING,
        UNREACHABLE => texts::COLOR_UNREACHABLE,
        DANGER => texts::COLOR_DANGER,
        CHROME => texts::COLOR_CHROME,
        CARD => texts::COLOR_CARD,
        BORDER => texts::COLOR_BORDER,
        FIELD => texts::COLOR_FIELD,
        INSET => texts::COLOR_INSET,
        HOVER => texts::COLOR_HOVER,
        TEXT => texts::COLOR_TEXT,
        // TEXT_DIM, the last of the base colours.
        _ => texts::COLOR_TEXT_DIM,
    }
}

fn desk_behaviour(ui: &mut Ui, desk: &mut DeskSettings) {
    ui.horizontal(|ui| {
        let label = ui.label(texts::METER_RANGE);
        ComboBox::from_id_salt(METER_FLOOR_ID)
            .selected_text(texts::meter_floor(desk.meter_floor.db()))
            .show_ui(ui, |ui| {
                for floor in MeterFloor::ALL {
                    let text = texts::meter_floor(floor.db());
                    ui.selectable_value(&mut desk.meter_floor, floor, text);
                }
            })
            .response
            .labelled_by(label.id);
    });
    ui.label(texts::DELAY_SHOWN_IN);
    ui.horizontal(|ui| {
        let unit = &mut desk.delay_unit;
        ui.radio_value(unit, DelayUnit::Milliseconds, texts::DELAY_IN_MILLISECONDS);
        ui.radio_value(unit, DelayUnit::Meters, texts::DELAY_IN_METERS);
    });
    ui.checkbox(&mut desk.show_response_times, texts::SHOW_RESPONSE_TIMES);
    ui.checkbox(&mut desk.clip_history, texts::CLIP_COUNTING);
    ui.checkbox(&mut desk.show_master, texts::SHOW_MASTER);
    let mut per_model = !desk.layouts_per_speaker;
    if ui
        .checkbox(&mut per_model, texts::LAYOUTS_PER_MODEL)
        .changed()
    {
        desk.layouts_per_speaker = !per_model;
    }
    let mut protected = desk.crossovers == CrossoverGuard::Protected;
    if ui
        .checkbox(&mut protected, texts::PROTECT_CROSSOVERS)
        .changed()
    {
        desk.crossovers = if protected {
            CrossoverGuard::Protected
        } else {
            CrossoverGuard::Open
        };
    }
}

fn system(
    ui: &mut Ui,
    settings: &mut Settings,
    offered: Offered,
    devices: &[AudioDevice],
    menu_entry: Option<&MenuEntryView<'_>>,
) -> Option<MenuEntryRequest> {
    if offered.system_audio {
        system_audio(ui, &mut settings.system_audio, devices);
    }
    let desk = &mut settings.desk;
    if offered.global_shortcuts {
        ui.checkbox(&mut desk.global_shortcuts, texts::GLOBAL_SHORTCUTS);
    }
    if offered.detailed_log {
        ui.checkbox(&mut desk.detailed_log, texts::DETAILED_LOG)
            .on_hover_text(texts::DETAILED_LOG_HINT);
    }
    menu_entry.and_then(|view| menu_entry_section(ui, view))
}

/// The entry's state and the buttons it allows: none for an entry the app did not write or
/// cannot read.
fn menu_entry_section(ui: &mut Ui, view: &MenuEntryView<'_>) -> Option<MenuEntryRequest> {
    ui.separator();
    ui.strong(texts::MENU_ENTRY_TITLE);
    ui.label(texts::MENU_ENTRY_HINT);
    let buttons: &[(Text, MenuEntryRequest)] = match view.state {
        EntryState::Absent => &[(texts::MENU_ENTRY_ADD, MenuEntryRequest::Write)],
        EntryState::Current => {
            ui.label(texts::MENU_ENTRY_CURRENT);
            &[(texts::MENU_ENTRY_REMOVE, MenuEntryRequest::Remove)]
        }
        EntryState::OutOfDate => {
            ui.label(texts::MENU_ENTRY_OUT_OF_DATE);
            &[
                (texts::MENU_ENTRY_UPDATE, MenuEntryRequest::Write),
                (texts::MENU_ENTRY_REMOVE, MenuEntryRequest::Remove),
            ]
        }
        EntryState::Foreign => {
            ui.label(texts::MENU_ENTRY_FOREIGN);
            &[]
        }
        EntryState::Unreadable(error) => {
            ui.label(texts::menu_entry_unreadable(error));
            &[]
        }
        EntryState::Refused { refusal, removable } => {
            ui.label(texts::menu_entry_refusal(*refusal));
            if *removable {
                &[(texts::MENU_ENTRY_REMOVE, MenuEntryRequest::Remove)]
            } else {
                &[]
            }
        }
    };
    let mut request = None;
    ui.horizontal_wrapped(|ui| {
        for (text, choice) in buttons {
            if ui.button(*text).clicked() {
                request = Some(*choice);
            }
        }
    });
    if let Some(message) = view.message {
        ui.label(message);
    }
    request
}

/// Which bands show their own curve, and the colours of bands and curves.
fn eq_display(ui: &mut Ui, display: &mut EqDisplaySettings, curve_labels: &[(String, String)]) {
    let dark = ui.ctx().theme() == Theme::Dark;
    ui.radio_value(
        &mut display.band_curves,
        BandCurves::All,
        texts::BAND_CURVES_ALL,
    );
    ui.radio_value(
        &mut display.band_curves,
        BandCurves::ChosenAndHovered,
        texts::BAND_CURVES_CHOSEN,
    );
    ui.label(texts::BAND_COLORS);
    let columns = band_columns(ui);
    // Number and swatch in columns of their own, so the swatches line up under each other
    // whatever the number's width.
    Grid::new(BAND_GRID_ID).show(ui, |ui| {
        for band in 0..BAND_COLOR_COUNT {
            let color = band_color(display, band, dark);
            ui.label(band_key(band));
            let name = texts::band_color_name(&band_key(band));
            swatch(ui, &format!("{BAND_KEY}:{band}"), &name, color);
            if (band + 1) % columns == 0 {
                ui.end_row();
            }
        }
    });
    for band in 0..BAND_COLOR_COUNT {
        let color = band_color(display, band, dark);
        if let Some(chosen) = picker_for(ui, &format!("{BAND_KEY}:{band}"), color) {
            display.band_colors.insert(band_key(band), hex(chosen));
        }
    }
    ui.label(texts::CURVE_COLORS);
    ui.horizontal_wrapped(|ui| {
        for (key, label) in curve_labels {
            ui.label(label);
            swatch(
                ui,
                &format!("{CURVE_KEY}:{key}"),
                label,
                curve_color(display, key),
            );
        }
    });
    for (key, _) in curve_labels {
        let color = curve_color(display, key);
        if let Some(chosen) = picker_for(ui, &format!("{CURVE_KEY}:{key}"), color) {
            display.curve_colors.insert(key.clone(), hex(chosen));
        }
    }
    if ui.button(texts::DEFAULT_COLORS).clicked() {
        display.band_colors.clear();
        display.curve_colors.clear();
    }
}

/// As many bands to a row as the window's width holds, at least one.
fn band_columns(ui: &Ui) -> usize {
    let spacing = ui.spacing();
    let widest_number = (0..BAND_COLOR_COUNT)
        .map(|band| {
            WidgetText::from(band_key(band))
                .into_galley(
                    ui,
                    Some(TextWrapMode::Extend),
                    f32::INFINITY,
                    TextStyle::Body,
                )
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let swatch = spacing.interact_size.x;
    let gap = spacing.item_spacing.x;
    // A grid column is never narrower than its minimum, which is a swatch's width.
    let band_width = widest_number.max(swatch) + swatch + 2.0 * gap;
    let fitting = ((ui.available_width() + gap) / band_width).floor() as usize;
    fitting.clamp(1, BAND_COLOR_COUNT)
}

/// Whether the desk shows the Windows volume, and of which playback device.
fn system_audio(ui: &mut Ui, audio: &mut SystemAudioSettings, devices: &[AudioDevice]) {
    ui.checkbox(&mut audio.shown, texts::SYSTEM_AUDIO_SHOW);
    if !audio.shown {
        return;
    }
    let chosen = match &audio.device {
        None => texts::SYSTEM_AUDIO_DEFAULT.get().to_owned(),
        Some(id) => devices.iter().find(|device| device.id == *id).map_or_else(
            || texts::SYSTEM_AUDIO_UNAVAILABLE.get().to_owned(),
            |device| device.name.clone(),
        ),
    };
    ui.horizontal(|ui| {
        let label = ui.label(texts::SYSTEM_AUDIO_DEVICE);
        ComboBox::from_id_salt(SYSTEM_DEVICE_ID)
            .selected_text(chosen)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut audio.device, None, texts::SYSTEM_AUDIO_DEFAULT);
                for device in devices {
                    let id = Some(device.id.clone());
                    ui.selectable_value(&mut audio.device, id, &device.name);
                }
            })
            .response
            .labelled_by(label.id);
    });
}
