//! A group as the head over its members and the master strip, as the plain design draws them. They
//! report the same gestures as the classic strips; what a group links is set in the groups window.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, vec2, Align, Button, Color32, Layout, Response, RichText, Role, Sense, Ui,
};
use neumann_control_core::settings::GroupSettings;

use super::compact::{swatch, SWATCH_SIZE};
use super::fader::{self, Orientation};
use super::fader_line;
use super::group_strip::{
    delete_menu, framed, level_unit, mute_button, shared_readout, GroupStripResponse,
    MasterResponse, STRIP_WIDTH,
};
use super::named_region;
use crate::groups::SharedLevel;
use crate::texts;
use crate::ui_kit::theme::Tokens;
use crate::ui_kit::{icons, labels};

pub const HEAD_HEIGHT: f32 = 28.0;
/// The mute with its symbol alone, and the readout "120.0" with room beside it.
const MUTE_WIDTH: f32 = 30.0;
const READOUT_WIDTH: f32 = 40.0;
/// The least room for the name, and the shortest fader worth having: at 90 points one of them is
/// about 1.3 dB, and Shift makes it ten times finer.
const NAME_WIDTH: f32 = 70.0;
const SHORTEST_FADER: f32 = 90.0;

/// How long the head's fader is, `width` being the whole head; none where only one strip stands
/// below it: that strip's own fader moves the same speaker.
fn fader_length(width: f32, gap: f32) -> Option<f32> {
    let others = SWATCH_SIZE + NAME_WIDTH + READOUT_WIDTH + MUTE_WIDTH + 4.0 * gap;
    let room = width - others;
    (room >= SHORTEST_FADER).then(|| room.min(fader::BAR_LENGTH))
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
        // From left to right as it reads, so that Tab goes the same way.
        let layout = Layout::left_to_right(Align::Center);
        let area = ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.set_min_size(size);
            let gap = ui.spacing().item_spacing.x;
            let fader_length = fader_length(width, gap);
            if let Some(color) = color {
                swatch(ui, color);
            }
            let behind = fader_length.map_or(0.0, |length| length + gap)
                + READOUT_WIDTH
                + MUTE_WIDTH
                + 2.0 * gap;
            let room = vec2((ui.available_width() - behind).max(0.0), HEAD_HEIGHT);
            response.open_settings = ui
                .allocate_ui_with_layout(room, layout, |ui| {
                    ui.set_min_size(room);
                    name(ui, &group.name)
                })
                .inner;
            if let Some(length) = fader_length {
                let label = texts::group_level(&group.name);
                let lying = Orientation::Horizontal(length);
                response.level = fader::shared(ui, &label, level, range, lying, texts::level_move);
            }
            readout(ui, level);
            response.mute = mute(ui, &texts::group_mute(&group.name), muted);
        });
        response.delete = delete_menu(ui, &group.name, area.response.rect);
        response
    })
}

/// The group's name, which opens the groups window.
fn name(ui: &mut Ui, name: &str) -> bool {
    let text = RichText::new(name).strong();
    let button = ui.add(Button::new(text).frame(false).truncate());
    button.on_hover_text(texts::GROUPS).clicked()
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
    let look = super::switches::Look::Bar(MUTE_WIDTH);
    let enabled = muted.is_some();
    ui.spacing_mut().button_padding.x = 0.0;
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
    framed(ui, STRIP_WIDTH, tokens.border, |ui| {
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

/// Lowers every speaker by 20 dB, or brings the levels back: that also while none is `connected`,
/// as each gets its level back once it is there again.
pub(super) fn dim_button(ui: &mut Ui, dimmed: bool, connected: bool) -> Response {
    let enabled = dimmed || connected;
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
