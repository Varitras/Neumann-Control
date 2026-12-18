//! Every clip the speakers reported since the last reset, newest first, in a window of its own
//! that the toolbar's clip button and a clip count on a meter open.

use eframe::egui::{
    self, Context, Grid, Id, RichText, ScrollArea, Ui, Vec2, ViewportClass, ViewportId,
};

use super::{escape_closes, placed, Opening};
use crate::texts;
use crate::ui_kit::theme::Tokens;

pub const CLIP_LIST_SIZE: [f32; 2] = [420.0, 360.0];
pub const CLIP_LIST_MIN_SIZE: [f32; 2] = [300.0, 200.0];
const WINDOW_ID: &str = "clip_list";
const GRID_SPACING: [f32; 2] = [16.0, 3.0];

pub fn viewport() -> ViewportId {
    ViewportId::from_hash_of(WINDOW_ID)
}

/// One clip: when (clock time), whose and which channel, as shown.
pub struct ClipRow {
    pub time: String,
    pub speaker: String,
    pub channel: String,
}

pub struct ClipListView<'a> {
    /// The clock time of the last reset of all clips, or of the app's start.
    pub since: &'a str,
    pub rows: &'a [ClipRow],
    /// Older clips were left out to keep the newest.
    pub dropped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipListAction {
    None,
    Close,
    ResetAll,
}

pub fn show(context: &Context, opening: Opening, view: ClipListView) -> ClipListAction {
    let title = texts::clip_list_title(view.since);
    let builder = super::window()
        .with_title(title)
        .with_min_inner_size(CLIP_LIST_MIN_SIZE);
    let builder = placed(builder, opening, Vec2::from(CLIP_LIST_SIZE));
    context.show_viewport_immediate(viewport(), builder, |ui, class| {
        super::note_repaint_causes(ui);
        let action = match class {
            ViewportClass::EmbeddedWindow => contents(ui, &view),
            _ => {
                egui::CentralPanel::default()
                    .show(ui, |ui| contents(ui, &view))
                    .inner
            }
        };
        let escape = escape_closes(ui, Id::unique(WINDOW_ID));
        let close_requested = ui.input(|input| input.viewport().close_requested());
        if escape || close_requested {
            return ClipListAction::Close;
        }
        action
    })
}

fn contents(ui: &mut Ui, view: &ClipListView) -> ClipListAction {
    let reset = ui.button(texts::RESET_ALL_CLIPS).clicked();
    if view.dropped {
        ui.weak(texts::CLIPS_DROPPED);
    }
    ui.separator();
    let danger = Tokens::current(ui.ctx()).danger;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            Grid::new(WINDOW_ID)
                .num_columns(3)
                .spacing(GRID_SPACING)
                .striped(true)
                .show(ui, |ui| {
                    ui.weak(texts::CLIP_TIME);
                    ui.weak(texts::CLIP_SPEAKER);
                    ui.weak(texts::CLIP_CHANNEL);
                    ui.end_row();
                    for row in view.rows {
                        ui.label(&row.time);
                        ui.label(&row.speaker);
                        ui.label(RichText::new(&row.channel).color(danger));
                        ui.end_row();
                    }
                });
        });
    if reset {
        return ClipListAction::ResetAll;
    }
    ClipListAction::None
}
