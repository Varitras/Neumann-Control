//! Level meters drawn side by side, one per channel: segments in the colour of their zone
//! (lit up to the level, dimmed above it, so the eye always sees where red begins), the held
//! peak as a thin line, the held peak as a number below, and a clip lamp on top, or the count of
//! clips while they are counted. The scale is the spread one from `meter`.

use eframe::egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Label, Pos2, Rect, Response,
    RichText, Role, Sense, Stroke, Ui, Vec2, WidgetInfo,
};
use std::time::Duration;

use serde_json::Value;

use crate::meter::{
    level_at, position, zone, MeterState, Zone, HOT_FROM_DB, METER_CEILING_DB, OVER_FROM_DB,
};
use crate::texts;
use crate::ui_kit::theme::{Tokens, MUTED_TEXT};

const METER_WIDTH: f32 = 14.0;
const SEGMENTS_GAP: f32 = 3.0;
const CLIP_LAMP_RADIUS: f32 = 3.5;
const CLIP_LAMP_SPACE: f32 = 10.0;
const CLIP_BADGE_HEIGHT: f32 = 11.0;
const CLIP_BADGE_FONT_SIZE: f32 = 9.0;
const CLIP_BADGE_PADDING: f32 = 3.0;
const CLIP_BADGE_ID: &str = "clip_badge";
/// Two digits fit the meter's width; more show as "99+".
const MAX_SHOWN_COUNT: usize = 99;
/// One segment and the gap below it.
const SEGMENT_PITCH: f32 = 5.0;
const SEGMENT_GAP: f32 = 1.0;
const SEGMENT_RADIUS: u8 = 1;
/// How strongly a segment above the level still shows its zone colour.
const UNLIT_OPACITY: f32 = 0.22;
const SCALE_WIDTH: f32 = 24.0;
const SCALE_TICK_LENGTH: f32 = 3.0;
const SCALE_FONT_SIZE: f32 = 8.5;
const SCALE_MARKS_DB: [f64; 5] = [0.0, -6.0, -20.0, -60.0, -90.0];
const CHANNEL_NAME_HEIGHT: f32 = 12.0;
const CHANNEL_NAME_SIZE: f32 = 9.0;
const READOUT_HEIGHT: f32 = 12.0;
const READOUT_WIDTH_ID: &str = "meter_readout_width";
const PEAK_LINE_HEIGHT: f32 = 2.0;
const SOLID_RADIUS: u8 = 1;
const PLAYED_MARK_SPACE: f32 = 8.0;
const PLAYED_MARK_RADIUS: f32 = 2.0;
const BAR_WIDTH: f32 = 72.0;
const BAR_HEIGHT: f32 = 6.0;
const BAR_RADIUS: u8 = 2;
const THIN_BAR_HEIGHT: f32 = 5.0;
const THIN_BAR_GAP: f32 = 4.0;
/// How often a falling meter is drawn anew; the monitor's own rate would keep the GPU busy for
/// a movement the eye does not resolve finer.
pub(crate) const METER_FRAME: Duration = Duration::from_millis(50);

/// How a meter is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterLook {
    pub width: f32,
    /// One bar filled up to the level instead of segments.
    pub solid: bool,
    /// Between two meters, and between the scale and the first.
    pub gap: f32,
}

/// The classic design's meters.
pub const SEGMENTS: MeterLook = MeterLook {
    width: METER_WIDTH,
    solid: false,
    gap: SEGMENTS_GAP,
};

/// One group of meters, side by side.
pub struct Meters<'a> {
    pub look: MeterLook,
    /// Names the meters for screen readers.
    pub name: &'a str,
    /// What the speaker calls each channel.
    pub channels: &'a [&'a str],
    pub levels: &'a [MeterState],
    /// The speaker's clip list for the same channels, if it reported one.
    pub clips: Option<&'a Value>,
    /// Which channels the speaker plays; empty when it does not say.
    pub played: &'a [bool],
    /// The clips counted per channel; empty when clips are not counted.
    pub counted: &'a [CountedClips],
}

/// How often a channel clipped since the count was reset, and when last (clock time).
#[derive(Clone, Debug, PartialEq)]
pub struct CountedClips {
    pub count: u32,
    pub latest: String,
}

/// What the meters covered, and whether a clip count was clicked.
pub struct MetersShown {
    pub covered: Rect,
    pub clip_clicked: bool,
}

/// The count as the badge shows it: two digits fit the meter's width, more read "99+".
fn shown_count(count: usize) -> String {
    if count > MAX_SHOWN_COUNT {
        return format!("{MAX_SHOWN_COUNT}+");
    }
    count.to_string()
}

/// Draws the meters with their channel names below.
pub fn show(ui: &mut Ui, group: &Meters, height: f32, floor: f64, tokens: &Tokens) -> MetersShown {
    let mut covered = Rect::NOTHING;
    let mut clip_clicked = false;
    let (name_of_group, channels, meters) = (group.name, group.channels, group.levels);
    let now = ui.input(|input| input.time);
    let clips = group.clips.and_then(Value::as_array);
    let font = FontId::proportional(CHANNEL_NAME_SIZE);
    let painter = ui.painter().clone();
    let text_width = |text: String| {
        painter
            .layout_no_wrap(text, font.clone(), tokens.text_dim)
            .size()
            .x
    };
    // Digits differ in width ("−104" is wider than "−120"), so a column keeps its width whatever
    // the level only if it fits every readout the meter can show.
    let readout_width = kept_readout_width(ui, floor, || {
        readouts(floor)
            .map(|readout| text_width(texts::meter_readout(readout)))
            .fold(0.0, f32::max)
    });
    for (channel, meter) in meters.iter().enumerate() {
        let clipped = clips
            .and_then(|clips| clips.get(channel))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // The channel's name goes below `height`, so the scale beside stays level with it; the
        // column is as wide as the name ("Sub"), with the meter in its middle.
        let name = texts::channel_name(channels, channel);
        let name_width = text_width(name.clone()).max(readout_width);
        let mark_space = if group.played.is_empty() {
            0.0
        } else {
            PLAYED_MARK_SPACE
        };
        let size = vec2(
            group.look.width.max(name_width),
            height + CHANNEL_NAME_HEIGHT + READOUT_HEIGHT + mark_space,
        );
        let (cell, response) = ui.allocate_exact_size(size, Sense::hover());
        covered = covered.union(cell);
        let rect = Rect::from_center_size(
            pos2(cell.center().x, cell.top() + height / 2.0),
            vec2(group.look.width, height),
        );
        let name_bottom = rect.bottom() + CHANNEL_NAME_HEIGHT;
        let name_rect = Rect::from_min_max(
            pos2(cell.left(), rect.bottom()),
            pos2(cell.right(), name_bottom),
        );
        let caption = Label::new(RichText::new(&name).size(CHANNEL_NAME_SIZE).weak());
        ui.put(name_rect, caption);
        let readout = meter.readout(now, floor);
        let readout_bottom = name_bottom + READOUT_HEIGHT;
        let readout_rect = Rect::from_min_max(
            pos2(cell.left(), name_bottom),
            pos2(cell.right(), readout_bottom),
        );
        let readout_text = RichText::new(texts::meter_readout(readout)).size(CHANNEL_NAME_SIZE);
        ui.put(readout_rect, Label::new(readout_text));
        if group.played.get(channel).copied().unwrap_or(false) {
            let mark = Rect::from_min_max(pos2(cell.left(), readout_bottom), cell.max);
            ui.put(mark, |ui: &mut Ui| played_mark(ui, tokens));
        }
        let label = texts::meter_label(name_of_group, &name);
        let counted = group
            .counted
            .get(channel)
            .filter(|counted| counted.count > 0 && !clipped);
        response.widget_info(|| WidgetInfo {
            value: readout.map(f64::from),
            ..WidgetInfo::labeled(Role::ProgressIndicator, true, &label)
        });
        let lamp_color = if clipped {
            tokens.danger
        } else {
            tokens.clip_off
        };
        let painter = ui.painter();
        let lamp_center = pos2(rect.center().x, rect.top() + CLIP_LAMP_RADIUS);
        match counted {
            Some(counted) => {
                clip_clicked |= clip_badge(ui, lamp_center, counted, &label, tokens);
            }
            None => {
                painter.circle_filled(lamp_center, CLIP_LAMP_RADIUS, lamp_color);
            }
        }
        let track = Rect::from_min_max(pos2(rect.left(), rect.top() + CLIP_LAMP_SPACE), rect.max);
        let level = position(meter.shown(now), floor);
        let peak = position(meter.peak(now), floor);
        if group.look.solid {
            paint_solid(ui, track, level, peak, floor, tokens);
        } else {
            paint_segments(ui, track, level, peak, floor, tokens);
        }
        if clipped {
            response.on_hover_text(texts::CLIP);
        }
    }
    if meters.iter().any(|meter| meter.is_moving(now)) {
        ui.ctx().request_repaint_after(METER_FRAME);
    }
    // Before the first reading there are no meters; an empty area would be infinitely negative.
    if meters.is_empty() {
        covered = Rect::from_min_size(ui.cursor().min, Vec2::ZERO);
    }
    MetersShown {
        covered,
        clip_clicked,
    }
}

/// The count of clips in place of the lamp, in the fill of a mute that is on (white text stays
/// readable on it in both themes); a click on it opens the clip list. True when clicked.
fn clip_badge(
    ui: &mut Ui,
    center: Pos2,
    counted: &CountedClips,
    meter: &str,
    tokens: &Tokens,
) -> bool {
    let shown = shown_count(counted.count as usize);
    let font = FontId::proportional(CLIP_BADGE_FONT_SIZE);
    let text_width = ui
        .painter()
        .layout_no_wrap(shown.clone(), font.clone(), MUTED_TEXT)
        .size()
        .x;
    // "99+" is wider than the meter: the badge grows around its middle.
    let width = METER_WIDTH.max(text_width + 2.0 * CLIP_BADGE_PADDING);
    let badge = Rect::from_center_size(center, vec2(width, CLIP_BADGE_HEIGHT));
    let id = ui.scope_id().with((CLIP_BADGE_ID, meter));
    let response = ui
        .interact(badge, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let count = counted.count as usize;
    response
        .widget_info(|| WidgetInfo::labeled(Role::Button, true, texts::meter_clips(meter, count)));
    let painter = ui.painter();
    painter.rect_filled(badge, CLIP_BADGE_HEIGHT / 2.0, tokens.muted);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        shown,
        font,
        MUTED_TEXT,
    );
    let clicked = response.clicked();
    response.on_hover_text(texts::clip_hover(count, &counted.latest));
    clicked
}

/// The readouts' width from `measure`, kept from frame to frame. Only the floor and the scale
/// (glyphs sit on whole pixels) change it: the fonts are installed once, before the first frame.
fn kept_readout_width(ui: &Ui, floor: f64, measure: impl FnOnce() -> f32) -> f32 {
    let scale = ui.ctx().pixels_per_point();
    let id = Id::unique((READOUT_WIDTH_ID, floor.to_bits(), scale.to_bits()));
    if let Some(width) = ui.data(|data| data.get_temp(id)) {
        return width;
    }
    let width = measure();
    ui.data_mut(|data| data.insert_temp(id, width));
    width
}

/// Every readout a meter can show above `floor`, and none.
fn readouts(floor: f64) -> impl Iterator<Item = Option<i32>> {
    let lowest = floor.round() as i32;
    let highest = METER_CEILING_DB.round() as i32;
    std::iter::once(None).chain((lowest..=highest).map(Some))
}

/// The dot under a channel the speaker plays.
fn played_mark(ui: &mut Ui, tokens: &Tokens) -> Response {
    let size = Vec2::splat(2.0 * PLAYED_MARK_RADIUS);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), PLAYED_MARK_RADIUS, tokens.text);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, texts::PLAYED_CHANNEL));
    response.on_hover_text(texts::PLAYED_CHANNEL)
}

/// dB marks beside the meters, at the same heights; marks below `floor` are left out.
pub fn scale(ui: &mut Ui, height: f32, floor: f64, tokens: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(vec2(SCALE_WIDTH, height), Sense::hover());
    let track = Rect::from_min_max(pos2(rect.left(), rect.top() + CLIP_LAMP_SPACE), rect.max);
    let painter = ui.painter();
    for mark in SCALE_MARKS_DB.into_iter().filter(|mark| *mark > floor) {
        let y = track.bottom() - track.height() * position(mark, floor);
        let tick = [
            pos2(track.right() - SCALE_TICK_LENGTH, y),
            pos2(track.right(), y),
        ];
        painter.line_segment(tick, Stroke::new(1.0, tokens.text_dim));
        painter.text(
            pos2(track.right() - SCALE_TICK_LENGTH - 1.0, y),
            Align2::RIGHT_CENTER,
            texts::scale_mark(mark),
            FontId::monospace(SCALE_FONT_SIZE),
            tokens.text_dim,
        );
    }
}

fn paint_segments(ui: &Ui, track: Rect, level: f32, peak: f32, floor: f64, tokens: &Tokens) {
    let painter = ui.painter();
    let rects = segment_rects(track, ui.ctx().pixels_per_point());
    let count = rects.len().max(1);
    let lit = (level * count as f32).round() as usize;
    for (segment, rect) in rects.into_iter().enumerate() {
        let middle = (segment as f32 + 0.5) / count as f32;
        let color = zone_color(zone(level_at(middle, floor)), tokens);
        let color = if segment < lit {
            color
        } else {
            color.gamma_multiply(UNLIT_OPACITY)
        };
        painter.rect_filled(rect, CornerRadius::same(SEGMENT_RADIUS), color);
    }
    if let Some(line) = peak_line(track, level, peak, ui.ctx().pixels_per_point()) {
        let color = zone_color(zone(level_at(peak, floor)), tokens);
        // Round ends, so the line reads as a mark and not as a thin segment.
        let round = CornerRadius::same((PEAK_LINE_HEIGHT / 2.0) as u8);
        painter.rect_filled(line, round, color);
    }
}

/// One bar up to the level, each zone in its colour, on an empty track.
fn paint_solid(ui: &Ui, track: Rect, level: f32, peak: f32, floor: f64, tokens: &Tokens) {
    let painter = ui.painter();
    let pixels_per_point = ui.ctx().pixels_per_point();
    let (left, right) = pixel_columns(track, pixels_per_point);
    let radius = CornerRadius::same(SOLID_RADIUS);
    let whole = Rect::from_x_y_ranges(left..=right, track.y_range());
    painter.rect_filled(whole, radius, tokens.meter_track);
    let zones = [
        (Zone::Safe, floor, HOT_FROM_DB),
        (Zone::Hot, HOT_FROM_DB, OVER_FROM_DB),
        (Zone::Over, OVER_FROM_DB, METER_CEILING_DB),
    ];
    let y = |share: f32| {
        let y = track.bottom() - share * track.height();
        (y * pixels_per_point).round() / pixels_per_point
    };
    for (zone, from, to) in zones {
        let (start, end) = (position(from, floor), position(to, floor));
        if level > start {
            let lit = Rect::from_x_y_ranges(left..=right, y(level.min(end))..=y(start));
            painter.rect_filled(lit, radius, zone_color(zone, tokens));
        }
    }
    if let Some(line) = peak_line(track, level, peak, pixels_per_point) {
        painter.rect_filled(line, CornerRadius::ZERO, tokens.text);
    }
}

/// The held peak as a thin line at its height, kept inside the track; none when the bar
/// reaches it. On the segments' pixel grid: off it, the line stood out beside them and looked
/// different at each level.
fn peak_line(track: Rect, level: f32, peak: f32, pixels_per_point: f32) -> Option<Rect> {
    if peak <= level {
        return None;
    }
    let (left, right) = pixel_columns(track, pixels_per_point);
    let height = (PEAK_LINE_HEIGHT * pixels_per_point).round().max(1.0);
    let center = (track.bottom() - track.height() * peak) * pixels_per_point;
    let top = (center - height / 2.0)
        .round()
        .max((track.top() * pixels_per_point).ceil());
    Some(Rect::from_min_max(
        pos2(left, top / pixels_per_point),
        pos2(right, (top + height) / pixels_per_point),
    ))
}

/// The track's left and right edges on whole physical pixels, in points.
fn pixel_columns(track: Rect, pixels_per_point: f32) -> (f32, f32) {
    let snapped = |points: f32| (points * pixels_per_point).round() / pixels_per_point;
    (snapped(track.left()), snapped(track.right()))
}

/// The segments from the bottom up, each the same whole number of physical pixels high with the
/// same gap: sizes derived from the track's height would round to uneven pixels.
fn segment_rects(track: Rect, pixels_per_point: f32) -> Vec<Rect> {
    let to_points = |pixels: f32| pixels / pixels_per_point;
    let pitch = (SEGMENT_PITCH * pixels_per_point).round().max(2.0);
    let gap = (SEGMENT_GAP * pixels_per_point).round().max(1.0);
    let top = (track.top() * pixels_per_point).ceil();
    let bottom = (track.bottom() * pixels_per_point).floor();
    let (left, right) = pixel_columns(track, pixels_per_point);
    let count = ((bottom - top + gap) / pitch).floor().max(0.0) as usize;
    (0..count)
        .map(|segment| {
            let segment_bottom = bottom - segment as f32 * pitch;
            let segment_top = segment_bottom - (pitch - gap);
            Rect::from_min_max(
                pos2(left, to_points(segment_top)),
                pos2(right, to_points(segment_bottom)),
            )
        })
        .collect()
}

/// One level lying in a compact row: the zones side by side, lit up to `db` and dimmed above,
/// like the strip's meters.
pub fn bar(ui: &mut Ui, db: Option<f64>, floor: f64, label: &str, tokens: &Tokens) {
    let size = vec2(BAR_WIDTH, BAR_HEIGHT);
    sized_bar(ui, size, db, floor, label, false, tokens);
}

/// Several levels of one speaker lying one below the other on empty tracks, `width` wide.
pub fn thin_bars(
    ui: &mut Ui,
    width: f32,
    levels: &[(String, Option<f64>)],
    floor: f64,
    tokens: &Tokens,
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = THIN_BAR_GAP;
        let bars = levels.len() as f32;
        let height = bars * THIN_BAR_HEIGHT + (bars - 1.0) * THIN_BAR_GAP;
        ui.add_space((ui.available_height() - height).max(0.0) / 2.0);
        for (label, db) in levels {
            let size = vec2(width, THIN_BAR_HEIGHT);
            sized_bar(ui, size, *db, floor, label, true, tokens);
        }
    });
}

fn sized_bar(
    ui: &mut Ui,
    size: Vec2,
    db: Option<f64>,
    floor: f64,
    label: &str,
    on_track: bool,
    tokens: &Tokens,
) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let lit = db.map_or(0.0, |db| position(db, floor));
    let zones = [
        (Zone::Safe, floor, HOT_FROM_DB),
        (Zone::Hot, HOT_FROM_DB, OVER_FROM_DB),
        (Zone::Over, OVER_FROM_DB, METER_CEILING_DB),
    ];
    let painter = ui.painter();
    let x = |at: f32| rect.left() + at * rect.width();
    if on_track {
        painter.rect_filled(rect, CornerRadius::same(BAR_RADIUS), tokens.meter_track);
    }
    for (zone, from, to) in zones {
        let (start, end) = (position(from, floor), position(to, floor));
        let color = zone_color(zone, tokens);
        let whole = Rect::from_x_y_ranges(x(start)..=x(end), rect.y_range());
        if !on_track {
            let unlit = color.gamma_multiply(UNLIT_OPACITY);
            painter.rect_filled(whole, CornerRadius::same(BAR_RADIUS), unlit);
        }
        let shown = Rect::from_x_y_ranges(x(start)..=x(lit.clamp(start, end)), rect.y_range());
        painter.rect_filled(shown, CornerRadius::same(BAR_RADIUS), color);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, label));
}

fn zone_color(zone: Zone, tokens: &Tokens) -> Color32 {
    match zone {
        Zone::Safe => tokens.meter_safe,
        Zone::Hot => tokens.meter_hot,
        Zone::Over => tokens.meter_over,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_above_two_digits_reads_99_plus() {
        assert_eq!(shown_count(7), "7");
        assert_eq!(shown_count(99), "99");
        assert_eq!(shown_count(100), "99+");
    }
    use eframe::egui::{Context, RawInput, ViewportId};
    use std::cell::Cell;

    /// Measuring every readout anew for each meter group took 768 texts a frame. A width kept too
    /// long would be as bad: the columns would be too narrow or jump with the level.
    #[test]
    fn the_readouts_are_measured_once_for_each_floor_and_scale() {
        let context = Context::default();
        let measured = Cell::new(0);
        let width_at = |floor: f64, pixels_per_point: f32| {
            let mut input = RawInput::default();
            let viewport = input.viewports.entry(ViewportId::ROOT).or_default();
            viewport.native_pixels_per_point = Some(pixels_per_point);
            let width = Cell::new(0.0);
            let mut output = context.run_ui(input, |ui| {
                assert_eq!(ui.ctx().pixels_per_point(), pixels_per_point);
                width.set(kept_readout_width(ui, floor, || {
                    measured.set(measured.get() + 1);
                    measured.get() as f32
                }));
            });
            output.textures_delta.clear();
            width.get()
        };
        let first = width_at(-120.0, 1.0);
        assert_eq!(width_at(-120.0, 1.0), first, "measured again");
        assert_ne!(width_at(-60.0, 1.0), first, "another floor");
        assert_ne!(width_at(-120.0, 1.25), first, "another scale");
        // Two windows on screens of different scales take turns.
        assert_eq!(width_at(-120.0, 1.0), first, "measured again after another");
        assert_eq!(measured.get(), 3);
    }

    #[test]
    fn segments_are_equal_on_whole_pixels() {
        // A track whose edges fall between pixels, as in the strip.
        let track = Rect::from_min_max(pos2(10.3, 20.6), pos2(18.3, 207.4));
        let rects = segment_rects(track, 1.0);
        assert!(rects.len() > 30);
        let heights: Vec<f32> = rects.iter().map(Rect::height).collect();
        assert!(
            heights.iter().all(|height| *height == heights[0]),
            "{heights:?}"
        );
        for rect in &rects {
            assert_eq!(rect.top(), rect.top().round());
            assert_eq!(rect.bottom(), rect.bottom().round());
        }
        for pair in rects.windows(2) {
            assert_eq!(pair[0].top() - pair[1].bottom(), SEGMENT_GAP);
        }
    }

    #[test]
    fn peak_line_sits_at_the_peak_and_vanishes_at_the_bar() {
        let track = Rect::from_min_max(pos2(10.0, 0.0), pos2(24.0, 100.0));
        let line = peak_line(track, 0.2, 0.5, 1.0).expect("a peak above the bar");
        assert_eq!(line.center().y, 50.0);
        assert_eq!(line.height(), PEAK_LINE_HEIGHT);
        assert_eq!(line.x_range(), track.x_range());
        assert_eq!(peak_line(track, 0.5, 0.5, 1.0), None);
        assert_eq!(peak_line(track, 0.6, 0.5, 1.0), None);
        let top = peak_line(track, 0.2, 1.0, 1.0).expect("a peak at the top");
        assert_eq!(top.top(), track.top());
    }

    #[test]
    fn the_peak_line_lies_on_the_segments_pixel_grid() {
        // A meter centred in a column as wide as "−100" (21.1 points) starts on a fraction of a
        // pixel. At 1 px/pt the segments were rounded onto whole pixels and the line was not: it
        // stood half a pixel out to the right, blurred, and changed its look with the level.
        let track = Rect::from_min_max(pos2(77.55, 20.3), pos2(91.55, 200.3));
        for pixels_per_point in [1.0, 1.25, 2.5] {
            let segment = segment_rects(track, pixels_per_point)[0];
            for peak in [0.31, 0.5, 0.774] {
                let line = peak_line(track, 0.1, peak, pixels_per_point).expect("a peak");
                assert_eq!(
                    line.x_range(),
                    segment.x_range(),
                    "{pixels_per_point} {peak}"
                );
                for edge in [line.top(), line.bottom()] {
                    let pixels = edge * pixels_per_point;
                    assert!(
                        (pixels - pixels.round()).abs() < 1e-3,
                        "{line:?} at {pixels_per_point}"
                    );
                }
            }
        }
    }

    #[test]
    fn segments_follow_the_pixel_grid_at_other_scales() {
        let track = Rect::from_min_max(pos2(10.0, 20.0), pos2(18.0, 200.0));
        let pixels_per_point = 1.25;
        for rect in segment_rects(track, pixels_per_point) {
            let top = rect.top() * pixels_per_point;
            assert!((top - top.round()).abs() < 1e-3, "{rect:?}");
        }
    }
}
