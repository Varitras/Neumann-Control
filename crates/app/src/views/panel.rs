//! The device panel: every setting of one speaker, in a window of its own that can be moved
//! anywhere, opened from its strip. It closes on Escape or the window's close button.

use eframe::egui::{
    self, Color32, ComboBox, Context, Id, Label, RichText, ScrollArea, Ui, Vec2, ViewportClass,
    ViewportId,
};
use neumann_control_core::catalog::Catalog;
use neumann_control_core::mask::mask_serial;
use neumann_control_core::settings::{ColorChoice, Linkable, OutputsView};
use neumann_control_core::speaker::Command;
use neumann_control_core::ssc::wire::SscPath;
use time::OffsetDateTime;

use super::color_choice;
use super::details;
use super::details_fields::Fields;
use super::escape_closes;
use super::group_settings::{self, GroupEdit};
use super::signal_path as signal_path_view;
use super::trends::{self, TemperatureTrend, Trends};
use super::wheel;
use super::{placed, Opening};
use crate::display::{capped, conversion_of, firmware_version};
use crate::eq::has_eq;
use crate::groups::linkable_label;
use crate::panel_tabs::{shown_tab, PanelTab};
use crate::paths;
use crate::signal_path;
use crate::state::SpeakerState;
use crate::strip_layout::{LayoutChange, StripLayout};
use crate::texts;
use crate::ui_kit::theme::Tokens;

const PANEL_ID: &str = "device_panel";
const GROUP_CHOICE_ID: &str = "group_choice";
/// Space between the speaker's actions and the removal below them.
const REMOVE_GAP: f32 = 24.0;
/// Below the switch between the columns and the picture.
const SWITCH_GAP: f32 = 4.0;
pub(crate) const PANEL_WINDOW_SIZE: [f32; 2] = [780.0, 760.0];
pub(crate) const PANEL_WINDOW_MIN_SIZE: [f32; 2] = [420.0, 300.0];
#[derive(Default)]
pub struct PanelResponse {
    /// The writes the user asked for that the write policy allowed.
    pub commands: Vec<Command>,
    pub close: bool,
    pub remove: bool,
    /// A new group for the speaker (`Some(None)`: no group).
    pub group: Option<Option<usize>>,
    /// A linked setting whose value goes to the other members.
    pub copy_to_group: Option<Linkable>,
    pub open_eq: bool,
    pub save_preset: bool,
    pub load_preset: bool,
    /// A row put on the strip layout (the model's, or the speaker's own) or taken off it.
    pub layout: Option<LayoutChange>,
    /// The strip's colour as the user changed it.
    pub color: Option<ColorChoice>,
    /// The tab the user switched to, kept while this panel is open.
    pub tab: Option<PanelTab>,
    /// The group's settings changed on the group tab.
    pub group_changed: bool,
    /// The groups window is asked for.
    pub manage_groups: bool,
    /// This speaker's clips are to be counted from now.
    pub reset_clips: bool,
    /// The outputs tab is to be shown so from now on (a setting of the whole app).
    pub outputs_view: Option<OutputsView>,
    /// The speaker's EQ window, on this container.
    pub open_eq_on: Option<SscPath>,
}

/// What the panel offers besides the speaker's own state: its group, the model's strip layout
/// (once the model is known) and the tab it shows.
pub struct PanelView<'a> {
    pub groups: &'a GroupChoice<'a>,
    pub layout: Option<&'a StripLayout>,
    pub tab: PanelTab,
    /// The wall clock now, for the clock times of the state history.
    pub wall_now: time::OffsetDateTime,
    /// "2 Clips seit 13:05"; `None` while clips are not counted.
    pub clip_line: Option<&'a str>,
    /// How the outputs tab is shown, for every speaker whose product is known.
    pub outputs_view: OutputsView,
    /// The lowest level the meters show, in dB.
    pub meter_floor: f64,
}

/// The groups the speaker could be in, which one it is in, and what that group links; the
/// strip's own colour and the one an own colour starts from (its group's, or the accent).
pub struct GroupChoice<'a> {
    pub names: &'a [String],
    pub current: Option<usize>,
    pub linked: &'a [Linkable],
    pub color: ColorChoice,
    pub start_color: Color32,
}

/// The panel in its own window (`viewport`), one per speaker, opened as `opening` says;
/// `group` is the speaker's group as its tab edits it, if it is in one.
pub fn show(
    context: &Context,
    viewport: ViewportId,
    opening: Opening,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    view: &PanelView,
    group: Option<GroupEdit>,
) -> PanelResponse {
    let builder = super::window()
        .with_title(texts::panel_window_title(&speaker.display_name()))
        .with_min_inner_size(PANEL_WINDOW_MIN_SIZE);
    let builder = placed(builder, opening, Vec2::from(PANEL_WINDOW_SIZE));
    let mut group = group;
    context.show_viewport_immediate(viewport, builder, |ui, class| {
        super::note_repaint_causes(ui);
        wheel::track_burst(ui.ctx());
        // Several panels can be open; their widgets must not share state.
        let mut response = ui
            .push_id(viewport, |ui| match class {
                ViewportClass::EmbeddedWindow => {
                    contents(ui, speaker, catalog, view, group.as_mut())
                }
                _ => {
                    egui::CentralPanel::default()
                        .show(ui, |ui| {
                            contents(ui, speaker, catalog, view, group.as_mut())
                        })
                        .inner
                }
            })
            .inner;
        let escape = escape_closes(ui, Id::unique(PANEL_ID).with(viewport));
        let close_requested = ui.input(|input| input.viewport().close_requested());
        response.close |= escape || close_requested;
        response
    })
}

/// The header and the tab bar stay; the tab's contents scroll when the window is shorter.
fn contents(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    view: &PanelView,
    group: Option<&mut GroupEdit>,
) -> PanelResponse {
    header(ui, speaker);
    let available = details::tabs(speaker, catalog);
    let mut tab = shown_tab(view.tab, &available);
    let before = tab;
    ui.horizontal(|ui| {
        for offered in available {
            ui.selectable_value(&mut tab, offered, offered.title());
        }
    });
    ui.separator();
    let mut response = ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| match tab {
            PanelTab::Overview => overview(ui, speaker, catalog, view),
            PanelTab::Group => group_tab(ui, view.groups, group, &panel_place(speaker)),
            PanelTab::Outputs if signal_path::offered(catalog, speaker.product()) => {
                outputs_tab(ui, speaker, catalog, view)
            }
            other => {
                let details = details::show(ui, speaker, catalog, view.layout, other);
                let mut reset_clips = false;
                if other == PanelTab::Device {
                    device_trend(ui, speaker, catalog, view.wall_now);
                    reset_clips = view
                        .clip_line
                        .is_some_and(|line| clip_line(ui, line, speaker));
                }
                PanelResponse {
                    commands: details.commands,
                    layout: details.layout,
                    reset_clips,
                    ..PanelResponse::default()
                }
            }
        })
        .inner;
    // A tab the shown contents asked for wins over the comparison with the tab bar.
    response.tab = response.tab.or((tab != before).then_some(tab));
    response
}

/// The outputs of a speaker whose product is known: the columns, or the picture of its signal
/// path.
fn outputs_tab(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    view: &PanelView,
) -> PanelResponse {
    let mut chosen = view.outputs_view;
    ui.horizontal(|ui| {
        ui.weak(texts::OUTPUTS_VIEW);
        ui.selectable_value(&mut chosen, OutputsView::Columns, texts::OUTPUTS_COLUMNS);
        ui.selectable_value(
            &mut chosen,
            OutputsView::SignalPath,
            texts::OUTPUTS_SIGNAL_PATH,
        );
    });
    ui.add_space(SWITCH_GAP);
    let mut response = match chosen {
        OutputsView::Columns => {
            let details = details::show(ui, speaker, catalog, view.layout, PanelTab::Outputs);
            PanelResponse {
                commands: details.commands,
                layout: details.layout,
                ..PanelResponse::default()
            }
        }
        OutputsView::SignalPath => {
            let place = panel_place(speaker);
            let mut commands = Vec::new();
            let mut fields = Fields {
                speaker,
                catalog,
                commands: &mut commands,
            };
            let shown = signal_path_view::show(ui, &mut fields, &place, view.meter_floor);
            PanelResponse {
                commands,
                open_eq_on: shown.open_eq_on,
                tab: shown.tab,
                ..PanelResponse::default()
            }
        }
    };
    response.outputs_view = (chosen != view.outputs_view).then_some(chosen);
    response
}

/// The temperature, if the model reports one, and the state history of the trend window,
/// under the device's own facts.
fn device_trend(ui: &mut Ui, speaker: &SpeakerState, catalog: &Catalog, wall_now: OffsetDateTime) {
    let trends = trends_of(ui, speaker, catalog, wall_now);
    ui.separator();
    trends::show(ui, &trends);
}

/// "2 Clips seit 13:05" and, when there are any, the reset of this speaker's clips. True when
/// the reset was clicked.
fn clip_line(ui: &mut Ui, line: &str, speaker: &SpeakerState) -> bool {
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(line);
        speaker.clips.total() > 0 && ui.button(texts::RESET_CLIPS).clicked()
    })
    .inner
}

/// The panel's own controls and the device name.
fn overview(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    view: &PanelView,
) -> PanelResponse {
    let groups = view.groups;
    let has_eq = has_eq(catalog, speaker);
    let mut color = groups.color.clone();
    let color_changed = color_choice::edit(
        ui,
        &format!("{}:strip-colour", panel_place(speaker)),
        texts::COLOR_LIKE_GROUP.get(),
        &mut color,
        groups.start_color,
    );
    let details = details::show(ui, speaker, catalog, view.layout, PanelTab::Overview);
    ui.separator();
    let (open_eq, save_preset, load_preset) = ui
        .horizontal(|ui| {
            let eq = has_eq && ui.button(texts::EQ).clicked();
            if has_eq {
                ui.separator();
            }
            let save = ui.button(texts::SAVE_PRESET).clicked();
            let load = ui.button(texts::LOAD_PRESET).clicked();
            (eq, save, load)
        })
        .inner;
    // Apart and in red: it sat right under the harmless EQ button in the same look.
    ui.add_space(REMOVE_GAP);
    ui.separator();
    let remove = ui
        .horizontal(|ui| {
            let tokens = Tokens::current(ui.ctx());
            let text = RichText::new(texts::REMOVE).color(tokens.danger);
            let clicked = ui.button(text).clicked();
            ui.weak(texts::REMOVE_HINT);
            clicked
        })
        .inner;
    PanelResponse {
        commands: details.commands,
        layout: details.layout,
        remove,
        open_eq,
        save_preset,
        load_preset,
        color: color_changed.then_some(color),
        ..PanelResponse::default()
    }
}

/// The speaker's trends; the temperature only where the catalog lists it for the model.
fn trends_of<'a>(
    ui: &Ui,
    speaker: &'a SpeakerState,
    catalog: &'a Catalog,
    wall_now: OffsetDateTime,
) -> Trends<'a> {
    let path = paths::path(paths::TEMPERATURE);
    let temperature = catalog
        .entries_for(speaker.product())
        .into_iter()
        .find(|entry| entry.path == path)
        .and_then(|entry| {
            Some(TemperatureTrend {
                trend: &speaker.temperature,
                conversion: conversion_of(entry)?,
                label: entry.label(texts::language()),
            })
        });
    Trends {
        now: ui.input(|input| input.time),
        temperature,
        warnings: &speaker.warnings,
        link: speaker.link.trend(),
        wall_now,
    }
}

/// Name, model, masked serial and firmware. The window's own ✕ and Escape close it.
fn header(ui: &mut Ui, speaker: &SpeakerState) {
    ui.add(Label::new(RichText::new(speaker.display_name()).strong()).truncate());
    let model = capped(speaker.model().unwrap_or_default());
    if let Some(identity) = &speaker.identity {
        let line = texts::status_line(
            &firmware_version(&identity.version),
            &mask_serial(&identity.serial),
        );
        ui.add(Label::new(RichText::new(format!("{model} · {line}")).small().weak()).wrap());
    }
}

/// The speaker's group: which one it is in, that group's settings, copying a linked value to
/// the other members, and the way to the groups window.
/// The panel of this speaker, as a key for what it edits.
fn panel_place(speaker: &SpeakerState) -> String {
    format!("panel:{:?}", speaker.key)
}

fn group_tab(
    ui: &mut Ui,
    groups: &GroupChoice,
    edit: Option<&mut GroupEdit>,
    place: &str,
) -> PanelResponse {
    let mut response = PanelResponse {
        group: group_choice(ui, groups),
        ..PanelResponse::default()
    };
    if let Some(edit) = edit {
        ui.separator();
        let edit = GroupEdit {
            settings: &mut *edit.settings,
            palette: edit.palette,
            members: &mut *edit.members,
        };
        response.group_changed = group_settings::edit(ui, edit, &format!("{place}:group"));
        response.copy_to_group = copy_buttons(ui, groups);
    }
    ui.separator();
    response.manage_groups = ui.button(texts::MANAGE_GROUPS).clicked();
    response
}

/// "Gruppe: keine / <name>"; returns a different choice.
fn group_choice(ui: &mut Ui, groups: &GroupChoice) -> Option<Option<usize>> {
    let shown = groups
        .current
        .and_then(|index| groups.names.get(index))
        .map_or(texts::NO_GROUP.get(), String::as_str);
    let mut chosen = None;
    ui.horizontal(|ui| {
        let label = ui.label(texts::GROUP);
        ComboBox::from_id_salt(GROUP_CHOICE_ID)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(groups.current.is_none(), texts::NO_GROUP)
                    .clicked()
                {
                    chosen = Some(None);
                }
                for (index, name) in groups.names.iter().enumerate() {
                    let selected = groups.current == Some(index);
                    if ui.selectable_label(selected, name).clicked() {
                        chosen = Some(Some(index));
                    }
                }
            })
            .response
            .labelled_by(label.id);
    });
    chosen.filter(|choice| *choice != groups.current)
}

/// One button per setting the speaker's group links.
fn copy_buttons(ui: &mut Ui, groups: &GroupChoice) -> Option<Linkable> {
    groups.current?;
    let mut copy = None;
    ui.horizontal_wrapped(|ui| {
        for linkable in groups.linked {
            let text = texts::copy_to_group(linkable_label(*linkable));
            if ui.button(text).clicked() {
                copy = Some(*linkable);
            }
        }
    });
    copy
}
