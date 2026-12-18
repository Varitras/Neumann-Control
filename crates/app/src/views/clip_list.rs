//! Every clip the speakers reported since the last reset, newest first, in a window of its own
//! that the toolbar's clip button and a clip count on a meter open.

use eframe::egui::{
    self, Align, Context, Id, Layout, RichText, ScrollArea, TextStyle, TextWrapMode, Ui, Vec2,
    ViewportClass, ViewportId, WidgetText,
};

use super::{escape_closes, placed, Opening};
use crate::texts;
use crate::ui_kit::theme::Tokens;

pub const CLIP_LIST_SIZE: [f32; 2] = [420.0, 360.0];
pub const CLIP_LIST_MIN_SIZE: [f32; 2] = [300.0, 200.0];
const WINDOW_ID: &str = "clip_list";
const COLUMN_GAP: f32 = 16.0;
const ROW_GAP: f32 = 3.0;
const COLUMNS: usize = 3;

pub fn viewport() -> ViewportId {
    ViewportId::from_hash_of(Id::unique(WINDOW_ID))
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
    let widths_id = Id::unique(WINDOW_ID).with("column_widths");
    let mut widths: [f32; COLUMNS] = ui.data(|data| data.get_temp(widths_id).unwrap_or_default());
    let header = [texts::CLIP_TIME, texts::CLIP_SPEAKER, texts::CLIP_CHANNEL]
        .map(|text| WidgetText::from(RichText::new(text).weak()));
    widen(ui, &mut widths, &header);
    let row_height = ui.text_style_height(&TextStyle::Body) + ROW_GAP;
    row(ui, &widths, row_height, header, false);
    // Only the rows in sight are laid out: the list holds up to 500 clips a speaker and is
    // drawn in every frame while the meters repaint.
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, row_height, view.rows.len(), |ui, range| {
            for index in range {
                let clip = &view.rows[index];
                let cells = [
                    WidgetText::from(clip.time.as_str()),
                    WidgetText::from(clip.speaker.as_str()),
                    WidgetText::from(RichText::new(&clip.channel).color(danger)),
                ];
                widen(ui, &mut widths, &cells);
                row(ui, &widths, row_height, cells, index % 2 == 0);
            }
        });
    ui.data_mut(|data| data.insert_temp(widths_id, widths));
    if reset {
        return ClipListAction::ResetAll;
    }
    ClipListAction::None
}

/// Columns only grow while the list is scrolled, so they do not jump with the rows in sight.
fn widen(ui: &Ui, widths: &mut [f32; COLUMNS], cells: &[WidgetText; COLUMNS]) {
    for (width, cell) in widths.iter_mut().zip(cells) {
        let galley = cell.clone().into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            TextStyle::Body,
        );
        *width = width.max(galley.size().x);
    }
}

fn row(
    ui: &mut Ui,
    widths: &[f32; COLUMNS],
    height: f32,
    cells: [WidgetText; COLUMNS],
    striped: bool,
) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::hover(),
    );
    if striped {
        ui.painter()
            .rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
    }
    let mut left = rect.left();
    for (width, cell) in widths.iter().zip(cells) {
        let cell_rect =
            egui::Rect::from_min_size(egui::pos2(left, rect.top()), Vec2::new(*width, height));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(cell_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| ui.label(cell),
        );
        left += width + COLUMN_GAP;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    const MANY_ROWS: usize = 300;

    fn rows() -> Vec<ClipRow> {
        (0..MANY_ROWS)
            .map(|index| ClipRow {
                time: "12:00".to_owned(),
                speaker: format!("Speaker {index}"),
                channel: "Input A".to_owned(),
            })
            .collect()
    }

    /// Up to 500 clips a speaker, laid out in every frame while the meters repaint: only the rows
    /// in sight are drawn.
    #[test]
    fn a_long_clip_list_draws_only_the_rows_in_sight() {
        let rows = rows();
        let mut harness = Harness::new_ui(|ui| {
            let view = ClipListView {
                since: "12:00",
                rows: &rows,
                dropped: false,
            };
            contents(ui, &view);
        });
        harness.run();
        assert!(harness.query_by_label("Speaker 0").is_some());
        let last = format!("Speaker {}", MANY_ROWS - 1);
        assert!(harness.query_by_label(&last).is_none());
    }
}
