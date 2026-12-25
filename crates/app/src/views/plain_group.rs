//! A group as the head over its members and the master strip, as the plain design draws them. They
//! report the same gestures as the classic strips; what a group links is set in the groups window.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, vec2, Align, Button, Color32, CornerRadius, Layout, Response, RichText, Role, Sense, Ui,
};
use neumann_control_core::settings::GroupSettings;

use super::fader::{self, Orientation};
use super::fader_line;
use super::group_strip::{
    delete_menu, framed, level_unit, mute_button, shared_readout, GroupStripResponse,
    MasterResponse,
};
use super::named_region;
use crate::groups::SharedLevel;
use crate::texts;
use crate::ui_kit::theme::Tokens;
use crate::ui_kit::{icons, labels};

pub const HEAD_HEIGHT: f32 = 28.0;
const MASTER_WIDTH: f32 = 121.0;
const SWATCH_SIZE: f32 = 8.0;
const SWATCH_RADIUS: u8 = 2;
/// The mute with its symbol alone, and the readout "120.0" with room beside it.
const MUTE_WIDTH: f32 = 30.0;
const READOUT_WIDTH: f32 = 40.0;
/// The least room for the name, and the shortest fader that can still be set to half a dB.
const NAME_WIDTH: f32 = 70.0;
const SHORTEST_FADER: f32 = 90.0;
const LONGEST_FADER: f32 = 160.0;

/// How long the head's fader is, `width` being the whole head; none where only one strip stands
/// below it: that strip's own fader moves the same speaker.
fn fader_length(width: f32, gap: f32) -> Option<f32> {
    let others = SWATCH_SIZE + NAME_WIDTH + READOUT_WIDTH + MUTE_WIDTH + 4.0 * gap;
    let room = width - others;
    (room >= SHORTEST_FADER).then(|| room.min(LONGEST_FADER))
}

/// The head of a group over its members' strips, `width` wide.
pub fn head(
    ui: &mut Ui,
    group: &GroupSettings,
    color: Option<Color32>,
    level: Option<&SharedLevel>,
    muted: Option<bool>,
    range: RangeInclusive<f64>,
    width: f32,
) -> GroupStripResponse {
    named_region(ui, &texts::strip_region(&group.name), |ui| {
        let mut response = GroupStripResponse::default();
        let size = vec2(width, HEAD_HEIGHT);
        let area = ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_size(size);
            let gap = ui.spacing().item_spacing.x;
            response.mute = mute(ui, &texts::group_mute(&group.name), muted);
            readout(ui, level);
            if let Some(length) = fader_length(width, gap) {
                let label = texts::group_level(&group.name);
                let lying = Orientation::Horizontal(length);
                response.level = fader::shared(ui, &label, level, range, lying, texts::level_move);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some(color) = color {
                    swatch(ui, color);
                }
                response.open_settings = name(ui, &group.name);
            });
        });
        response.delete = delete_menu(ui, &group.name, area.response.rect);
        response
    })
}

/// The group's name, which opens the groups window.
pub(super) fn name(ui: &mut Ui, name: &str) -> bool {
    let text = RichText::new(name).strong();
    let button = ui.add(Button::new(text).frame(false).truncate());
    button.on_hover_text(texts::GROUPS).clicked()
}

pub(super) fn swatch(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(SWATCH_SIZE), Sense::hover());
    let radius = CornerRadius::same(SWATCH_RADIUS);
    ui.painter().rect_filled(rect, radius, color);
}

fn readout(ui: &mut Ui, level: Option<&SharedLevel>) {
    let number = level.map_or_else(String::new, |level| texts::readout(level.reference, ""));
    let label = egui::Label::new(RichText::new(number.trim()).strong());
    let shown = ui.add_sized(vec2(READOUT_WIDTH, HEAD_HEIGHT), label);
    let spoken = shared_readout(level);
    shown.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, &spoken));
    shown.on_hover_text(spoken);
}

/// The mute with its symbol alone: the head has no room for the word.
fn mute(ui: &mut Ui, label: &str, muted: Option<bool>) -> Option<bool> {
    let all = muted.unwrap_or(false);
    let shown = labels::shown_in(
        neumann_control_core::settings::ButtonLabels::Symbols,
        icons::MUTE,
        texts::MUTE.get(),
        labels::body_size(ui),
        None,
    )
    .0;
    let look = super::switches::Look::Plain;
    let enabled = muted.is_some();
    let button = super::switches::button(ui, shown, label, true, all, true, enabled, look);
    button.clicked().then_some(!all)
}

/// `dimmed`: whether every speaker is lowered by dim.
pub fn master(
    ui: &mut Ui,
    level: Option<&SharedLevel>,
    muted: Option<bool>,
    dimmed: bool,
    range: RangeInclusive<f64>,
) -> MasterResponse {
    let tokens = Tokens::current(ui.ctx());
    let mut response = MasterResponse::default();
    framed(ui, MASTER_WIDTH, tokens.border, |ui| {
        let top = ui.cursor().top();
        ui.add(egui::Label::new(RichText::new(texts::MASTER).strong()));
        fader_line::align(ui, top, true);
        ui.vertical_centered(|ui| {
            let label = texts::MASTER_LEVEL.get();
            let upright = Orientation::Vertical;
            response.level = fader::shared(ui, label, level, range, upright, texts::level_move);
        });
        let value = level.map(|level| level.reference);
        fader::large_value(ui, value, &level_unit(), Sense::hover());
        ui.vertical_centered_justified(|ui| {
            response.mute = mute_button(ui, texts::MUTE_ALL.get(), muted);
            response.dim = dim_button(ui, dimmed, level.is_some()).clicked();
        });
    });
    response
}

/// Lowers every speaker by 20 dB, or brings the levels back.
pub(super) fn dim_button(ui: &mut Ui, dimmed: bool, enabled: bool) -> Response {
    let size = labels::body_size(ui);
    let (shown, hidden) = labels::shown(icons::DIM, texts::DIM.get(), size, None);
    let look = super::switches::Look::Plain;
    let name = texts::DIM.get();
    let button = super::switches::button(ui, shown, name, hidden, dimmed, false, enabled, look);
    button.on_hover_text(match dimmed {
        true => texts::DIM_HINT,
        false => texts::DIM_ON_HINT,
    })
}
