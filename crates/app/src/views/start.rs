//! The empty desk: what to do first, with the search as the obvious step and an address by hand
//! as the quiet other way. The toolbar keeps both buttons as well.

use eframe::egui::{Button, RichText, Ui, Vec2};

use crate::texts;
use crate::ui_kit::theme::Tokens;

const TITLE_SIZE: f32 = 20.0;
const ACTION_SIZE: f32 = 14.0;
const SEARCH_BUTTON: Vec2 = Vec2::new(220.0, 34.0);
/// The block stands a little above the middle, where the eye starts on an empty window.
const SPACE_ABOVE_SHARE: f32 = 0.28;
const GAP_SMALL: f32 = 6.0;
const GAP_ACTIONS: f32 = 14.0;
const GAP_SECOND: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartAction {
    None,
    Scan,
    AddAddress,
}

/// `centred` puts the block a little above the middle; without it (the Windows strip follows)
/// it stays at the top. While a scan runs the search waits.
pub fn show(ui: &mut Ui, centred: bool, scanning: bool) -> StartAction {
    let tokens = Tokens::current(ui.ctx());
    if centred {
        ui.add_space(ui.available_height() * SPACE_ABOVE_SHARE);
    }
    let mut action = StartAction::None;
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(texts::NO_SPEAKERS).size(TITLE_SIZE).strong());
        ui.add_space(GAP_SMALL);
        ui.weak(texts::START_HINT);
        ui.add_space(GAP_ACTIONS);
        let search = Button::new(
            RichText::new(texts::START_SCAN)
                .size(ACTION_SIZE)
                .color(tokens.accent_text),
        )
        .fill(tokens.accent)
        .min_size(SEARCH_BUTTON);
        if ui.add_enabled(!scanning, search).clicked() {
            action = StartAction::Scan;
        }
        ui.add_space(GAP_SECOND);
        if ui
            .add(Button::new(texts::START_ADDRESS).frame(false))
            .clicked()
        {
            action = StartAction::AddAddress;
        }
    });
    action
}
