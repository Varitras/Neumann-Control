//! The compact mode's rows: LEDs (or the group's colour), name, a lying level fader with its
//! value, the loudest input as a small meter, then buttons: on a speaker's row the ones chosen
//! for its model, or for the speaker itself when layouts are kept per speaker, on a group's and
//! the master's mute. One row per ungrouped speaker and per group, in the plain design also per
//! member, the master at the bottom. The plain rows have one dot, the levels before the fader and
//! no frames. The rows only report gestures, as the strips do.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, vec2, Align, Button, Color32, CornerRadius, Layout, RichText, Role, Sense, Stroke, Ui,
    WidgetInfo,
};
use neumann_control_core::catalog::Catalog;
use neumann_control_core::settings::{CompactButton, Design, DeskSettings, GroupSettings};
use neumann_control_core::speaker::Command;
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

use super::compact_menu;
use super::fader::{self, Orientation, Scale};
use super::group_strip::{mute_button, shared_readout, GroupStripResponse, MasterResponse};
use super::layout_menu::{popup, right_clicked};
use super::meters;
use super::named_region;
use super::plain_group;
use super::plain_strip;
use super::strip::{self, UNREACHABLE_OPACITY};
use crate::compact_layout::CompactChange;
use crate::fader::output_level_range;
use crate::groups::SharedLevel;
use crate::paths;
use crate::state::{SpeakerState, Status};
use crate::texts;
use crate::ui_kit::theme::Tokens;
use crate::ui_kit::{icons, labels};

const ROW_MARGIN: i8 = 4;
const ROW_RADIUS: u8 = 4;
const BORDER_WIDTH: f32 = 1.0;
/// The columns line up from row to row; the LED column is as wide as four LEDs.
const MARK_WIDTH: f32 = 50.0;
const NAME_WIDTH: f32 = 120.0;
/// Wide enough for the longest readout, "120.0 dB SPL".
const READOUT_WIDTH: f32 = 96.0;
const ROW_HEIGHT: f32 = 22.0;
pub(super) const SWATCH_SIZE: f32 = 10.0;
const SWATCH_RADIUS: u8 = 2;
const MESSAGE_MARK: &str = "!";
/// The plain design's columns: the dot (or the group's colour), and the levels before the fader.
const DOT_WIDTH: f32 = 10.0;
const LEVELS_WIDTH: f32 = 92.0;
const DIVIDER_HEIGHT: f32 = 5.0;
pub const PLAIN_ROW_GAP: f32 = 0.0;
const GROUP_MENU_ID: &str = "compact_group_menu";

pub struct SpeakerRowResponse {
    /// The writes the user asked for that the write policy allowed.
    pub commands: Vec<Command>,
    /// The name or Details was clicked: the speaker's panel opens.
    pub open_panel: bool,
    pub open_eq: bool,
    /// A change of the compact buttons (the model's, or the speaker's own).
    pub layout: Option<CompactChange>,
}

/// `color`: the speaker's own strip colour for the row's frame; without one the plain border.
pub fn speaker(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    desk: &DeskSettings,
    buttons: &[CompactButton],
    color: Option<Color32>,
) -> SpeakerRowResponse {
    let tokens = Tokens::current(ui.ctx());
    let mut commands = Vec::new();
    let path = paths::path(paths::OUTPUT_LEVEL);
    let device = speaker.latest(&path).and_then(Value::as_f64);
    let unit = paths::catalog_entry(catalog, &path)
        .and_then(|entry| entry.unit.clone())
        .unwrap_or_default();
    let now = ui.input(|input| input.time);
    let loudest = speaker.loudest_input(now);
    // Before the model is known there is nothing to offer that it surely has.
    let offers = speaker
        .identity
        .is_some()
        .then(|| compact_menu::offers(buttons, speaker.product(), catalog));
    let mut open_eq = false;
    let mut layout = None;
    let name = speaker.display_name();
    let plain = desk.design == Design::Plain;
    let floor = desk.meter_floor.db();
    let open_panel = row(ui, &name, desk.design, color, |ui| {
        if speaker.status == Status::Unreachable {
            ui.multiply_opacity(UNREACHABLE_OPACITY);
        }
        if plain {
            cell(ui, DOT_WIDTH, |ui| plain_strip::dot(ui, speaker, &tokens));
        } else {
            cell(ui, MARK_WIDTH, |ui| strip::leds(ui, speaker, &tokens));
        }
        let open_panel = cell(ui, NAME_WIDTH, |ui| strip::name(ui, speaker));
        if plain {
            cell(ui, LEVELS_WIDTH, |ui| {
                levels(ui, speaker, now, floor, &tokens)
            });
        }
        let range = output_level_range();
        let scale = Scale {
            range,
            unit: &unit,
            orientation: Orientation::Horizontal(fader::BAR_LENGTH),
        };
        let shown = fader::show(ui, speaker, catalog, &mut commands, device, scale);
        let readout = device
            .map(|_| texts::readout(shown, &unit))
            .unwrap_or_default();
        cell(ui, READOUT_WIDTH, |ui| {
            readout_label(ui, readout, desk.design)
        });
        if !plain {
            meters::bar(ui, loudest, floor, texts::INPUT_METERS.get(), &tokens);
        }
        let mut open_details = false;
        let mut rects = Vec::new();
        for button in buttons {
            let response = match button {
                CompactButton::Switch(path) => {
                    let text = switch_text(path, catalog);
                    let path = path.clone();
                    strip::toggle(ui, speaker, catalog, &mut commands, path, &text, true)
                }
                CompactButton::Eq => {
                    let eq = labels::button(ui, icons::EQ, texts::EQ.get());
                    open_eq |= eq.clicked();
                    eq
                }
                CompactButton::Details => {
                    let details = labels::button(ui, icons::DETAILS, texts::DETAILS.get());
                    open_details |= details.clicked();
                    details
                }
            };
            if let Some(offers) = &offers {
                let change = compact_menu::button_menu(ui, response.rect, button, offers);
                layout = change.or(layout.take());
            }
            rects.push(response.rect);
        }
        if let Some(message) = &speaker.message {
            message_mark(ui, &texts::describe_message(message), &tokens);
        }
        if let Some(offers) = &offers {
            let change = compact_menu::row_menu(ui, ui.min_rect(), &rects, offers);
            layout = change.or(layout.take());
        }
        open_panel || open_details
    });
    SpeakerRowResponse {
        commands,
        open_panel,
        open_eq,
        layout,
    }
}

/// A monitor's two inputs; of a speaker with output meters the loudest input and the output
/// played by itself (the KH 750's woofer). In words instead while there is no level to show.
fn levels(ui: &mut Ui, speaker: &SpeakerState, now: f64, floor: f64, tokens: &Tokens) {
    if speaker.status == Status::Unreachable {
        let text = RichText::new(texts::STATE_UNREACHABLE).small();
        ui.add(egui::Label::new(text.color(tokens.danger)).truncate());
        return;
    }
    let input = texts::INPUT_METERS.get();
    let shown: Vec<(String, Option<f64>)> = match speaker.output_meters.last() {
        Some(own_output) => {
            let last = speaker.output_meters.len() - 1;
            let name = texts::channel_name(texts::OUTPUT_CHANNELS, last);
            let output = texts::meter_label(texts::OUTPUT_METERS.get(), &name);
            vec![
                (input.to_owned(), speaker.loudest_input(now)),
                (output, Some(own_output.shown(now))),
            ]
        }
        None => (0..texts::INPUT_CHANNELS.len())
            .map(|channel| {
                let name = texts::channel_name(texts::INPUT_CHANNELS, channel);
                let meter = speaker.input_meters.get(channel);
                let level = meter.map(|meter| meter.shown(now));
                (texts::meter_label(input, &name), level)
            })
            .collect(),
    };
    meters::thin_bars(ui, LEVELS_WIDTH, &shown, floor, tokens);
}

/// Short as on the strip, so the row stays one line.
fn switch_text(path: &SscPath, catalog: &Catalog) -> String {
    paths::catalog_entry(catalog, path).map_or_else(
        || path.to_string(),
        |entry| strip::button_text(entry).to_owned(),
    )
}

/// What a group or master row shows: the level of the loudest connected member, whether all are
/// muted, and the loudest input among them.
pub struct SharedRow {
    pub level: Option<SharedLevel>,
    pub muted: Option<bool>,
    pub loudest: Option<f64>,
    pub range: RangeInclusive<f64>,
    pub floor: f64,
    /// A member's message, worded with its name: in the classic design grouped members have no row
    /// of their own.
    pub message: Option<String>,
}

pub fn group(
    ui: &mut Ui,
    group: &GroupSettings,
    color: Option<Color32>,
    design: Design,
    shown: SharedRow,
) -> GroupStripResponse {
    let tokens = Tokens::current(ui.ctx());
    let mut response = GroupStripResponse::default();
    let plain = design == Design::Plain;
    let frame = color.filter(|_| !plain);
    row(ui, &group.name, design, frame, |ui| {
        cell(ui, if plain { DOT_WIDTH } else { MARK_WIDTH }, |ui| {
            if let Some(color) = color {
                swatch(ui, color);
            }
        });
        let mut name = RichText::new(&group.name).strong();
        // The palette's colours are too light to read on the plain design's light rows.
        if let Some(color) = frame {
            name = name.color(color);
        }
        response.open_settings = cell(ui, NAME_WIDTH, |ui| {
            ui.add(Button::new(name).frame(false).truncate()).clicked()
        });
        let label = texts::group_level(&group.name);
        let (level, mute) = shared_controls(
            ui,
            &label,
            &texts::group_mute(&group.name),
            shown,
            design,
            &tokens,
        );
        response.level = level;
        response.mute = mute;
        // As on the group strip: the groups window asks before the group goes.
        let menu = ui.scope_id().with(GROUP_MENU_ID);
        let row_rect = ui.min_rect();
        popup(ui, menu, right_clicked(ui, row_rect), |ui| {
            response.delete = ui.button(texts::DELETE_GROUP_MENU).clicked();
        });
    });
    response
}

/// `dimmed`: whether every speaker is lowered by dim.
pub fn master(ui: &mut Ui, design: Design, shown: SharedRow, dimmed: bool) -> MasterResponse {
    let tokens = Tokens::current(ui.ctx());
    let mut response = MasterResponse::default();
    let plain = design == Design::Plain;
    let frame = (!plain).then_some(tokens.accent);
    row(ui, texts::MASTER.get(), design, frame, |ui| {
        cell(ui, if plain { DOT_WIDTH } else { MARK_WIDTH }, |_| {});
        let connected = shown.level.is_some();
        cell(ui, NAME_WIDTH, |ui| {
            ui.add(egui::Label::new(RichText::new(texts::MASTER).strong()))
        });
        let (level, mute) = shared_controls(
            ui,
            texts::MASTER_LEVEL.get(),
            texts::MUTE_ALL.get(),
            shown,
            design,
            &tokens,
        );
        response.level = level;
        response.mute = mute;
        if plain {
            response.dim = plain_group::dim_button(ui, dimmed, connected).clicked();
        }
    });
    response
}

/// Fader, value, meter and mute of a row that moves several speakers at once.
fn shared_controls(
    ui: &mut Ui,
    level_label: &str,
    mute_label: &str,
    shown: SharedRow,
    design: Design,
    tokens: &Tokens,
) -> (Option<f64>, Option<bool>) {
    let plain = design == Design::Plain;
    if plain {
        // The members' own rows show their levels, and their messages.
        cell(ui, LEVELS_WIDTH, |_| {});
    }
    let level = shown.level.as_ref();
    let range = shown.range;
    let moved = fader::shared(
        ui,
        level_label,
        level,
        range,
        Orientation::Horizontal(fader::BAR_LENGTH),
        texts::level_move,
    );
    let readout = shared_readout(level);
    cell(ui, READOUT_WIDTH, |ui| readout_label(ui, readout, design));
    if !plain {
        meters::bar(
            ui,
            shown.loudest,
            shown.floor,
            texts::INPUT_METERS.get(),
            tokens,
        );
    }
    let mute = mute_button(ui, mute_label, shown.muted);
    if let Some(message) = shown.message.as_ref().filter(|_| !plain) {
        message_mark(ui, message, tokens);
    }
    (moved, mute)
}

/// One row, named after what it shows (`name`) for screen readers.
/// `color` frames it; without one the classic design draws its plain border, the plain design
/// none.
fn row<R>(
    ui: &mut Ui,
    name: &str,
    design: Design,
    color: Option<Color32>,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    named_region(ui, &texts::row_region(name), |ui| {
        framed_row(ui, design, color, contents)
    })
}

fn framed_row<R>(
    ui: &mut Ui,
    design: Design,
    color: Option<Color32>,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let tokens = Tokens::current(ui.ctx());
    let (fill, border) = match design {
        Design::Classic => (tokens.card, tokens.border),
        Design::Plain => (Color32::TRANSPARENT, Color32::TRANSPARENT),
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(BORDER_WIDTH, color.unwrap_or(border)))
        .corner_radius(CornerRadius::same(ROW_RADIUS))
        .inner_margin(ROW_MARGIN)
        // `horizontal` starts one line high; a centred layout would fill all the height left.
        .show(ui, |ui| ui.horizontal(contents).inner)
        .inner
}

/// A column of fixed width, so that the rows line up.
fn cell<R>(ui: &mut Ui, width: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(width, ROW_HEIGHT);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(size);
        contents(ui)
    })
    .inner
}

/// The strip's message line has no room in a row; a mark stands for it, the text on hover.
fn message_mark(ui: &mut Ui, text: &str, tokens: &Tokens) {
    let mark = RichText::new(MESSAGE_MARK).strong().color(tokens.danger);
    let response = ui.add(egui::Label::new(mark).sense(Sense::hover()));
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    response.on_hover_text(text);
}

/// Cut rather than pushing the columns behind it out of line.
fn readout_label(ui: &mut Ui, readout: String, design: Design) {
    let text = match design {
        Design::Classic => RichText::new(readout).monospace(),
        Design::Plain => RichText::new(readout).strong(),
    };
    ui.add(egui::Label::new(text).truncate());
}

/// Above a group's row and the master's in the plain design, in place of frames.
pub fn divider(ui: &mut Ui) {
    let line = Stroke::new(BORDER_WIDTH, Tokens::current(ui.ctx()).border);
    let (rect, _) = ui.allocate_exact_size(vec2(0.0, DIVIDER_HEIGHT), Sense::hover());
    let right = ui.max_rect().right().max(ui.min_rect().right());
    ui.painter()
        .hline(rect.left()..=right, rect.center().y, line);
}

/// A group's colour as a small square.
pub(super) fn swatch(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(SWATCH_SIZE, SWATCH_SIZE), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(SWATCH_RADIUS), color);
}
