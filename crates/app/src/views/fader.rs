//! The level fader, upright on a strip and lying in a compact row: dragged relative to the
//! pointer (Shift for fine moves), written once when let go, and the mouse wheel in 0.5 dB steps
//! per notch. The shared faders (group, master, the Windows volume in percent) take a drag only.

use std::ops::RangeInclusive;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, vec2, Align2, Area, CornerRadius, CursorIcon, FontId, Frame, Id, Label, Order, Rect,
    Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};
use neumann_control_core::catalog::Catalog;
use neumann_control_core::speaker::Command;

use super::drag::{self, Drag, PastTheEnd};
use super::wheel::notches_for;
use crate::fader::WHEEL_STEP_DB;
use crate::gesture::{self, on_grid};
use crate::groups::SharedLevel;
use crate::paths;
use crate::state::SpeakerState;
use crate::texts;
use crate::ui_kit::theme::Tokens;
use crate::writes::{self, Intent};

const HANDLE_LABEL_ID: &str = "fader_handle_label";
const FADER_WIDTH: f32 = 24.0;
const TRACK_WIDTH: f32 = 4.0;
const TRACK_RADIUS: u8 = 2;
const CAP_WIDTH: f32 = 22.0;
const CAP_HEIGHT: f32 = 12.0;
const CAP_RADIUS: u8 = 3;
const CAP_BORDER_WIDTH: f32 = 1.0;
const CAP_LINE_WIDTH: f32 = 1.5;
/// Shift makes a drag this many times finer, on the fader and on knobs.
pub(super) const FINE_DIVISOR: f64 = 10.0;
/// Space between the fader and the value shown beside its handle while dragging.
const HANDLE_LABEL_GAP: f32 = 6.0;

/// The upright fader's length; the whole range spans it.
pub const FADER_HEIGHT: f32 = 200.0;
/// The number of a fader's value under it, a little larger than body text.
const VALUE_SIZE: f32 = 13.0;
/// The number across the plain design's strip.
const LARGE_VALUE_SIZE: f32 = 20.0;
/// Between a large value and its unit.
const UNIT_GAP: f32 = 4.0;
/// The lying fader's length in a compact row.
pub const BAR_LENGTH: f32 = 160.0;
/// Space between a lying fader and the value shown above its handle while dragging.
const VALUE_ABOVE_GAP: f32 = 4.0;

/// Which way a fader runs: upright on a strip, lying (and how long) in a compact row or over a
/// group's strips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Orientation {
    Vertical,
    Horizontal(f32),
}

impl Orientation {
    fn size(self) -> Vec2 {
        match self {
            Orientation::Vertical => vec2(FADER_WIDTH, FADER_HEIGHT),
            Orientation::Horizontal(length) => vec2(length, FADER_WIDTH),
        }
    }

    fn length(self) -> f32 {
        match self {
            Orientation::Vertical => FADER_HEIGHT,
            Orientation::Horizontal(length) => length,
        }
    }

    /// The part of a drag along the fader, towards higher values positive.
    fn along(self, delta: Vec2) -> f64 {
        match self {
            Orientation::Vertical => -f64::from(delta.y),
            Orientation::Horizontal(_) => f64::from(delta.x),
        }
    }

    fn cursor(self) -> CursorIcon {
        match self {
            Orientation::Vertical => CursorIcon::ResizeVertical,
            Orientation::Horizontal(_) => CursorIcon::ResizeHorizontal,
        }
    }
}

/// What a speaker's fader spans and how it lies.
pub struct Scale<'a> {
    pub range: RangeInclusive<f64>,
    pub unit: &'a str,
    pub orientation: Orientation,
}

/// A speaker's level fader; returns the value it shows. It moves relative to the pointer from
/// wherever it is grabbed, never jumping to the pointer; Shift makes it `FINE_DIVISOR` times
/// finer. While dragging, the value also stands beside the fader, where the eye is.
pub fn show(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    commands: &mut Vec<Command>,
    device: Option<f64>,
    scale: Scale,
) -> f64 {
    let Scale {
        range,
        unit,
        orientation,
    } = scale;
    let tokens = Tokens::current(ui.ctx());
    let path = paths::path(paths::OUTPUT_LEVEL);
    let enabled = device.is_some() && writes::can_write(speaker, catalog, &path);
    let device = device.unwrap_or(*range.start());
    let now = ui.input(|input| input.time);
    let mut value = speaker.fader.shown(device, now);
    // Drag only: a drag then starts on the press itself, so a wheel step pending from just
    // before cannot fall due in between and reach the speaker.
    let sense = if enabled {
        Sense::drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(orientation.size(), sense);
    if response.drag_started() {
        speaker.fader.drag_started();
    }
    let drag = drag_value(ui, &response, value, &range, &range, orientation);
    let dragging = drag.current.is_some();
    if let Some(current) = drag.current {
        value = current;
    }
    // The speaker hears nothing while dragging; the release sends the value once, if it moved.
    if let Some(level) = drag.released {
        value = level;
        commands.extend(speaker.request(Intent::Level(level), catalog, now));
    }
    // A held fader ignores the wheel: steps added now would overwrite the drag's value.
    let held = response.is_pointer_button_down_on() || response.dragged();
    if enabled && response.hovered() && !held {
        ui.ctx().set_cursor_icon(orientation.cursor());
        let wheel = notches_for(ui, rect);
        for notches in &wheel {
            speaker
                .fader
                .on_wheel(*notches, WHEEL_STEP_DB, device, range.clone(), now);
        }
        if !wheel.is_empty() {
            value = speaker.fader.shown(device, now);
        }
    }
    paint(ui, rect, &range, value, enabled, orientation, &tokens);
    response.widget_info(|| WidgetInfo::slider(enabled, value, texts::LEVEL));
    let id = response.id;
    if enabled {
        response.on_hover_text(texts::FADER_HINT);
    }
    if dragging {
        let text = texts::readout(value, unit);
        dragged_value(ui, id, rect, &range, value, orientation, &text);
    }
    if let Some(due) = speaker.fader.due(now) {
        commands.extend(speaker.request(Intent::Level(due), catalog, now));
    }
    if let Some(deadline) = speaker.fader.deadline() {
        let wait = (deadline - now).max(0.0);
        ui.ctx().request_repaint_after_secs(wait as f32);
    }
    value
}

/// A fader for several speakers at once (group, master): it shows the loudest member and
/// returns the move it was let go at, in dB from where the drag started; the caller moves every
/// member by it from its own current level. It reaches past the loudest member's limit as far as
/// the quietest can follow (`SharedLevel::reach`). No wheel, so a group move is always one
/// deliberate gesture.
/// `move_text` words the move shown while dragging: dB for speakers, percent for the Windows
/// volume.
pub fn shared(
    ui: &mut Ui,
    label: &str,
    level: Option<&SharedLevel>,
    range: RangeInclusive<f64>,
    orientation: Orientation,
    move_text: fn(f64) -> String,
) -> Option<f64> {
    let tokens = Tokens::current(ui.ctx());
    let enabled = level.is_some();
    let reference = level.map_or(*range.start(), |level| level.reference);
    let reach = level.map_or(range.clone(), |level| level.reach.clone());
    let sense = if enabled {
        Sense::drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(orientation.size(), sense);
    let drag = drag_value(ui, &response, reference, &range, &reach, orientation);
    let value = drag.current.unwrap_or(reference);
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(orientation.cursor());
    }
    paint(ui, rect, &range, value, enabled, orientation, &tokens);
    response.widget_info(|| WidgetInfo::slider(enabled, value, label));
    let id = response.id;
    if enabled {
        response.on_hover_text(texts::FADER_HINT);
    }
    if drag.current.is_some() {
        let moved = gesture::released(drag.started, value, WHEEL_STEP_DB)
            .map_or(0.0, |end| end - drag.started);
        let text = move_text(moved);
        dragged_value(ui, id, rect, &range, value, orientation, &text);
    }
    drag.released.map(|released| released - drag.started)
}

/// `start` is the value when the drag began, `range` what the fader's length spans, `reach` how
/// far the drag may go (beyond `range` for a group fader). The held value shows on the level
/// grid.
fn drag_value(
    ui: &Ui,
    response: &Response,
    start: f64,
    range: &RangeInclusive<f64>,
    reach: &RangeInclusive<f64>,
    orientation: Orientation,
) -> Drag {
    let fine = ui.input(|input| input.modifiers.shift);
    // A fine drag leaves the pointer anyway, and at a tenth of its way the handle would wait at
    // the end ten times as long.
    let past_the_end = if fine {
        PastTheEnd::TurnsBack
    } else {
        PastTheEnd::Waits
    };
    let change = || {
        let points = orientation.along(response.drag_delta());
        drag_change(range, points, fine, orientation.length())
    };
    let mut drag = drag::follow(
        ui,
        response,
        response.id,
        start,
        reach,
        WHEEL_STEP_DB,
        past_the_end,
        change,
    );
    drag.current = drag.current.map(|moved| on_grid(moved, WHEEL_STEP_DB));
    drag
}

/// The value change for a drag of `points` along a fader of `length`, which spans the whole
/// range.
fn drag_change(range: &RangeInclusive<f64>, points: f64, fine: bool, length: f32) -> f64 {
    let span = range.end() - range.start();
    let divisor = if fine { FINE_DIVISOR } else { 1.0 };
    points / f64::from(length) * span / divisor
}

/// Where `value` sits along the fader: a y on an upright one, an x on a lying one.
fn value_position(
    rect: Rect,
    range: &RangeInclusive<f64>,
    value: f64,
    orientation: Orientation,
) -> f32 {
    let span = range.end() - range.start();
    let position = ((value - range.start()) / span).clamp(0.0, 1.0) as f32;
    match orientation {
        Orientation::Vertical => rect.bottom() - position * rect.height(),
        Orientation::Horizontal(_) => rect.left() + position * rect.width(),
    }
}

fn paint(
    ui: &Ui,
    rect: Rect,
    range: &RangeInclusive<f64>,
    value: f64,
    enabled: bool,
    orientation: Orientation,
    tokens: &Tokens,
) {
    let painter = ui.painter();
    let at = value_position(rect, range, value, orientation);
    let color = if enabled {
        tokens.accent
    } else {
        tokens.text_dim
    };
    let (track, fill, cap) = match orientation {
        Orientation::Vertical => {
            let track = Rect::from_center_size(rect.center(), vec2(TRACK_WIDTH, rect.height()));
            let fill = Rect::from_min_max(egui::pos2(track.left(), at), track.right_bottom());
            let center = egui::pos2(rect.center().x, at);
            (
                track,
                fill,
                Rect::from_center_size(center, vec2(CAP_WIDTH, CAP_HEIGHT)),
            )
        }
        Orientation::Horizontal(_) => {
            let track = Rect::from_center_size(rect.center(), vec2(rect.width(), TRACK_WIDTH));
            let fill = Rect::from_min_max(track.left_top(), egui::pos2(at, track.bottom()));
            let center = egui::pos2(at, rect.center().y);
            (
                track,
                fill,
                Rect::from_center_size(center, vec2(CAP_HEIGHT, CAP_WIDTH)),
            )
        }
    };
    painter.rect_filled(track, CornerRadius::same(TRACK_RADIUS), tokens.meter_track);
    painter.rect_filled(fill, CornerRadius::same(TRACK_RADIUS), color);
    painter.rect(
        cap,
        CornerRadius::same(CAP_RADIUS),
        tokens.field,
        Stroke::new(CAP_BORDER_WIDTH, tokens.border),
        StrokeKind::Inside,
    );
    let line = Stroke::new(CAP_LINE_WIDTH, tokens.text);
    match orientation {
        Orientation::Vertical => painter.hline(cap.x_range(), at, line),
        Orientation::Horizontal(_) => painter.vline(at, cap.y_range(), line),
    };
}

/// The value while dragging, by the handle: beside an upright fader, above a lying one, so the
/// pointer never covers it.
fn dragged_value(
    ui: &Ui,
    id: Id,
    rect: Rect,
    range: &RangeInclusive<f64>,
    value: f64,
    orientation: Orientation,
    text: &str,
) {
    let at = value_position(rect, range, value, orientation);
    match orientation {
        Orientation::Vertical => value_beside(ui, id, rect, at, text),
        Orientation::Horizontal(_) => {
            let anchor = egui::pos2(at, rect.top() - VALUE_ABOVE_GAP);
            floating_value(ui, id, anchor, Align2::CENTER_BOTTOM, text);
        }
    }
}

/// A value floating right of `rect` at height `y` while a control is being moved, where the
/// eye is; fader and knob both use it.
pub(super) fn value_beside(ui: &Ui, id: Id, rect: Rect, y: f32, text: &str) {
    let anchor = egui::pos2(rect.right() + HANDLE_LABEL_GAP, y);
    floating_value(ui, id, anchor, Align2::LEFT_CENTER, text);
}

fn floating_value(ui: &Ui, id: Id, anchor: egui::Pos2, pivot: Align2, text: &str) {
    Area::new(id.with(HANDLE_LABEL_ID))
        .order(Order::Tooltip)
        .fixed_pos(anchor)
        .pivot(pivot)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            // One line: the area is narrow and would wrap the value letter by letter.
            Frame::popup(ui.style()).show(ui, |ui| ui.add(Label::new(text).extend()));
        });
}

/// A fader's value right under it: the number large, its unit small below, read out as one
/// ("100,0 dB SPL"). Under the meters it stood a block away from the fader it belongs to.
/// `highest` is the highest value the fader shows: the room is kept for it, or the meters beside
/// would move when the value gets another digit.
pub fn value_under(
    ui: &mut Ui,
    value: Option<f64>,
    highest: f64,
    unit: &str,
    sense: Sense,
) -> Response {
    let Some(value) = value else {
        return ui.add(Label::new("").sense(sense));
    };
    let tokens = Tokens::current(ui.ctx());
    let small = egui::TextStyle::Small.resolve(ui.style()).size;
    let line = |font_id: FontId, color| TextFormat {
        font_id,
        color,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    let widest = ui.painter().layout_no_wrap(
        texts::readout(highest, "").trim().to_owned(),
        FontId::monospace(VALUE_SIZE),
        tokens.text,
    );
    ui.set_min_width(widest.size().x);
    let number = texts::readout(value, "");
    job.append(
        number.trim(),
        0.0,
        line(FontId::monospace(VALUE_SIZE), tokens.text),
    );
    job.append(
        &format!("\n{unit}"),
        0.0,
        line(FontId::proportional(small), tokens.text_dim),
    );
    spoken_value(ui, job, &texts::readout(value, unit), sense)
}

/// A fader's value across the strip: the number large, its unit small beside it.
pub fn large_value(ui: &mut Ui, value: Option<f64>, unit: &str, sense: Sense) -> Response {
    let tokens = Tokens::current(ui.ctx());
    let small = egui::TextStyle::Small.resolve(ui.style()).size;
    let part = |font_id: FontId, color| TextFormat {
        font_id,
        color,
        valign: egui::Align::BOTTOM,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    // Without a value the line keeps its height, or the strip would jump when it arrives.
    let number = value.map_or_else(|| " ".to_owned(), |value| texts::readout(value, ""));
    let large = FontId::proportional(LARGE_VALUE_SIZE);
    job.append(number.trim_end(), 0.0, part(large.clone(), tokens.text));
    let Some(value) = value else {
        job.append(" ", 0.0, part(large, tokens.text));
        return ui.add(Label::new(job).sense(sense));
    };
    let unit_part = part(FontId::proportional(small), tokens.text_dim);
    job.append(unit, UNIT_GAP, unit_part);
    spoken_value(ui, job, &texts::readout(value, unit), sense)
}

/// Drawn in parts, read out as one.
fn spoken_value(ui: &mut Ui, job: LayoutJob, spoken: &str, sense: Sense) -> Response {
    let response = ui.add(Label::new(job).sense(sense).extend());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, spoken));
    response
}
