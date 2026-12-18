//! The device panel's trends of this session over the last two hours: the temperature as a step
//! line where the model reports one, the state band (warnings, standby, unreachable) and the
//! event list under it. Hovering tells the time and what was read or held.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Grid, Rect, RichText, Role, Sense, Stroke, Ui, Vec2,
    WidgetInfo,
};
use neumann_control_core::catalog::Conversion;

use crate::display::converted;
use crate::link::Link;
use crate::state_history::{
    self, clock_at, event_rows, reachable, state_at, SpanKind, StateAt, StateSpan,
};
use crate::texts;
use crate::trend::{shown_span, whole_minutes, Trend, TrendPoint, TREND_WINDOW_SECONDS};
use crate::ui_kit::theme::Tokens;

const LINE_HEIGHT: f32 = 48.0;
const STATE_BAND_HEIGHT: f32 = 14.0;
const STATE_BAND_RADIUS: f32 = 2.0;
/// A warning of one poll still gets a visible mark.
const MIN_SPAN_WIDTH: f32 = 3.0;
/// The accent, faded, so standby reads as a quiet state beside the warning red.
const STANDBY_OPACITY: f32 = 0.45;
/// Reachable is the usual state: a quiet green, so warnings and gaps stand out against it.
const REACHABLE_OPACITY: f32 = 0.45;
const LEGEND_SWATCH: f32 = 10.0;
const LEGEND_GAP: f32 = 8.0;
const EVENTS_GAP: f32 = 6.0;
const EVENTS_ID: &str = "state_events";
const EVENTS_SPACING: [f32; 2] = [14.0, 3.0];
const LINE_WIDTH: f32 = 1.5;
/// Keeps the lowest and highest reading off the frame.
const LINE_MARGIN: f32 = 6.0;
/// A temperature that stayed the same still gets a band of this many degrees to sit in.
const MIN_SPAN_DEGREES: f64 = 2.0;
const MARK_FONT_SIZE: f32 = 9.0;
/// Keeps the values at the line off the frame.
const MARK_INSET: f32 = 3.0;
pub struct Trends<'a> {
    /// Seconds of the UI clock, the right edge.
    pub now: f64,
    /// `None` for a model without a temperature.
    pub temperature: Option<TemperatureTrend<'a>>,
    pub warnings: &'a Trend<Vec<String>>,
    pub link: &'a Trend<Link>,
    /// The wall clock at `now`, for the clock times of the band and the events.
    pub wall_now: time::OffsetDateTime,
}

pub struct TemperatureTrend<'a> {
    /// As reported (kelvin).
    pub trend: &'a Trend<f64>,
    pub conversion: Conversion,
    /// The catalog's name of the setting, as in the panel's rows.
    pub label: &'a str,
}

pub fn show(ui: &mut Ui, trends: &Trends) {
    let tokens = Tokens::current(ui.ctx());
    ui.strong(texts::trends_title(TREND_WINDOW_SECONDS));
    let temperature = trends
        .temperature
        .as_ref()
        .filter(|temperature| !temperature.trend.is_empty());
    let recorded = !trends.warnings.is_empty() || !trends.link.is_empty();
    if temperature.is_none() && !recorded {
        ui.weak(texts::NO_TREND_VALUES);
        return;
    }
    let first = [
        temperature.and_then(|temperature| temperature.trend.first_time()),
        trends.warnings.first_time(),
        trends.link.first_time(),
    ]
    .into_iter()
    .flatten()
    .reduce(f64::min);
    let span = shown_span(first, trends.now);
    let start = trends.now - span;
    if let Some(temperature) = temperature {
        temperature_line(ui, temperature, start, trends.now, &tokens);
    }
    let state_spans = state_history::spans(trends.link, trends.warnings, start);
    ui.label(texts::STATE_TITLE);
    state_band(ui, trends, &state_spans, start, &tokens);
    ui.horizontal(|ui| {
        ui.small(RichText::new(texts::trend_start(span)).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(RichText::new(texts::TREND_NOW).weak());
        });
    });
    legend(ui, &tokens);
    event_list(ui, trends, &state_spans);
}

/// Where a time lies on the trend's x axis.
struct Axis {
    rect: Rect,
    start: f64,
    now: f64,
}

impl Axis {
    fn x(&self, time: f64) -> f32 {
        let fraction = ((time - self.start) / (self.now - self.start)).clamp(0.0, 1.0);
        self.rect.left() + fraction as f32 * self.rect.width()
    }

    fn time(&self, x: f32) -> f64 {
        let fraction = f64::from((x - self.rect.left()) / self.rect.width());
        self.start + fraction.clamp(0.0, 1.0) * (self.now - self.start)
    }
}

/// Each point with its end: the next point's time, or now for the last.
fn spans<T>(points: &[&TrendPoint<T>], now: f64) -> Vec<(f64, f64)> {
    points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let end = points.get(index + 1).map_or(now, |next| next.time);
            (point.time, end)
        })
        .collect()
}

fn temperature_line(
    ui: &mut Ui,
    temperature: &TemperatureTrend,
    start: f64,
    now: f64,
    tokens: &Tokens,
) {
    let (trend, conversion) = (temperature.trend, temperature.conversion);
    let points: Vec<&TrendPoint<f64>> = trend.points().collect();
    let shown = |kelvin: f64| conversion.apply(kelvin);
    let reported: Vec<f64> = points.iter().filter_map(|point| point.value).collect();
    let low = reported.iter().copied().fold(f64::INFINITY, f64::min);
    let high = reported.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let middle = shown((low + high) / 2.0);
    // Kelvin to Celsius only shifts the scale, so the span is the same in either unit.
    let half_span = ((high - low) / 2.0).max(MIN_SPAN_DEGREES / 2.0);
    let current_kelvin = trend.value_at(now).copied();
    let current = current_kelvin.map(|kelvin| converted(conversion, kelvin));
    let range = (high > low)
        .then(|| texts::trend_range(&converted(conversion, low), &converted(conversion, high)));
    ui.label(temperature.label);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, LINE_HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, tokens.border),
        egui::StrokeKind::Inside,
    );
    let axis = Axis { rect, start, now };
    let y = |value: f64| {
        let fraction = ((value - middle) / (2.0 * half_span) + 0.5) as f32;
        let inner = rect.shrink2(vec2(0.0, LINE_MARGIN));
        inner.bottom() - fraction * inner.height()
    };
    let stroke = Stroke::new(LINE_WIDTH, tokens.accent);
    let mut previous: Option<egui::Pos2> = None;
    for (point, (from, to)) in points.iter().zip(spans(&points, now)) {
        let Some(value) = point.value.map(shown) else {
            previous = None;
            continue;
        };
        let left = pos2(axis.x(from), y(value));
        let right = pos2(axis.x(to), y(value));
        if let Some(previous) = previous {
            painter.line_segment([previous, left], stroke);
        }
        painter.line_segment([left, right], stroke);
        previous = Some(right);
    }
    // The values at the line: highest top left, lowest bottom left, the current one at its end.
    let font = FontId::proportional(MARK_FONT_SIZE);
    let inside = rect.shrink(MARK_INSET);
    if high > low {
        let marks = [
            (inside.left_top(), Align2::LEFT_TOP, high),
            (inside.left_bottom(), Align2::LEFT_BOTTOM, low),
        ];
        for (position, align, kelvin) in marks {
            let text = converted(conversion, kelvin);
            painter.text(position, align, text, font.clone(), tokens.text_dim);
        }
    }
    if let (Some(kelvin), Some(text)) = (current_kelvin, &current) {
        // Above the line's end, but never above the frame when the line runs along its top.
        let lowest_top = inside.top() + MARK_FONT_SIZE + MARK_INSET;
        let end = pos2(inside.right(), y(shown(kelvin)).max(lowest_top));
        painter.text(end, Align2::RIGHT_BOTTOM, text, font, tokens.text);
    }
    let mut label = texts::temperature_trend(current.as_deref().unwrap_or_default());
    if let Some(range) = &range {
        label = format!("{label} ({range})");
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));
    if let Some(pointer) = response.hover_pos() {
        let time = axis.time(pointer.x);
        let text = reading_text(trend, time, |kelvin| converted(conversion, *kelvin));
        response.on_hover_text(texts::trend_hover(minutes_ago(now, time), &text));
    }
}

/// Warnings, standby and unreachable on one band; hovering tells the clock time and what held.
fn state_band(ui: &mut Ui, trends: &Trends, spans: &[StateSpan], start: f64, tokens: &Tokens) {
    let now = trends.now;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, STATE_BAND_HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, STATE_BAND_RADIUS, tokens.clip_off);
    let axis = Axis { rect, start, now };
    // Green where the speaker was known reachable; grey stays where nothing is known yet.
    for (from, to) in reachable(trends.link, start) {
        let left = axis.x(from);
        let right = axis.x(to.unwrap_or(now)).max(left + MIN_SPAN_WIDTH);
        let shape = Rect::from_min_max(pos2(left, rect.top()), pos2(right, rect.bottom()));
        painter.rect_filled(shape, 0.0, reachable_color(tokens));
    }
    for span in spans {
        let left = axis.x(span.from);
        let right = axis.x(span.to.unwrap_or(now)).max(left + MIN_SPAN_WIDTH);
        let shape = Rect::from_min_max(pos2(left, rect.top()), pos2(right, rect.bottom()));
        painter.rect_filled(shape, 0.0, span_color(&span.kind, tokens));
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, texts::STATE_TREND.get()));
    if let Some(pointer) = response.hover_pos() {
        let time = axis.time(pointer.x);
        let held = state_at(trends.link, trends.warnings, time);
        let clock = clock_text(trends, time);
        let hover = texts::state_hover(&clock, minutes_ago(now, time), &held_text(&held));
        response.on_hover_text(hover);
    }
}

fn span_color(kind: &SpanKind, tokens: &Tokens) -> Color32 {
    match kind {
        SpanKind::Warning(_) => tokens.danger,
        SpanKind::Standby => standby_color(tokens),
        SpanKind::Unreachable => tokens.unreachable,
    }
}

fn reachable_color(tokens: &Tokens) -> Color32 {
    tokens.connected.gamma_multiply(REACHABLE_OPACITY)
}

fn standby_color(tokens: &Tokens) -> Color32 {
    tokens.accent.gamma_multiply(STANDBY_OPACITY)
}

/// The warning texts where there are any, else the link state.
fn held_text(held: &StateAt) -> String {
    if !held.warnings.is_empty() {
        return texts::state_warning(&held.warnings);
    }
    let text = match held.link {
        Some(Link::Reachable) => texts::STATE_REACHABLE,
        Some(Link::Standby) => texts::STATE_STANDBY,
        Some(Link::Unreachable) => texts::STATE_UNREACHABLE,
        None => texts::NOT_RECORDED_YET,
    };
    text.get().to_owned()
}

fn legend(ui: &mut Ui, tokens: &Tokens) {
    ui.horizontal(|ui| {
        let entries = [
            (reachable_color(tokens), texts::STATE_REACHABLE),
            (tokens.danger, texts::STATE_WARNING),
            (standby_color(tokens), texts::STATE_STANDBY),
            (tokens.unreachable, texts::STATE_UNREACHABLE),
        ];
        for (color, text) in entries {
            let size = Vec2::splat(LEGEND_SWATCH);
            let (swatch, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(swatch, STATE_BAND_RADIUS, color);
            ui.small(text);
            ui.add_space(LEGEND_GAP);
        }
    });
}

/// The event list, newest first.
fn event_list(ui: &mut Ui, trends: &Trends, spans: &[StateSpan]) {
    let rows = event_rows(spans, trends.now);
    if rows.is_empty() {
        return;
    }
    ui.add_space(EVENTS_GAP);
    ui.label(texts::STATE_EVENTS);
    Grid::new(EVENTS_ID)
        .num_columns(3)
        .spacing(EVENTS_SPACING)
        .striped(true)
        .show(ui, |ui| {
            for row in rows {
                let from = clock_text(trends, row.from);
                let to = row.to.map(|to| clock_text(trends, to));
                ui.label(texts::event_time(&from, to.as_deref(), row.with_end));
                ui.label(event_text(&row.kind));
                ui.weak(texts::event_duration(row.lasted));
                ui.end_row();
            }
        });
}

fn event_text(kind: &SpanKind) -> String {
    match kind {
        SpanKind::Warning(warnings) => texts::state_warning(warnings),
        SpanKind::Standby => texts::STATE_STANDBY.get().to_owned(),
        SpanKind::Unreachable => texts::STATE_UNREACHABLE.get().to_owned(),
    }
}

fn clock_text(trends: &Trends, time: f64) -> String {
    let clock = clock_at(trends.wall_now, trends.now, time);
    texts::clock_minutes(clock.hour, clock.minute)
}

fn minutes_ago(now: f64, time: f64) -> u64 {
    whole_minutes(now - time)
}

/// The hover text at `time`: the value, "not reachable" where the speaker did not answer, or
/// "not recorded yet" before the first reading (the axis spans a minute at least).
fn reading_text<T: PartialEq>(
    trend: &Trend<T>,
    time: f64,
    shown: impl FnOnce(&T) -> String,
) -> String {
    let recorded = trend.first_time().is_some_and(|first| first <= time);
    if !recorded {
        return texts::NOT_RECORDED_YET.get().to_owned();
    }
    trend
        .value_at(time)
        .map_or_else(|| texts::NOT_READ.get().to_owned(), shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The axis reaches back a minute even when the first reading is newer: before it, nothing
    /// was recorded, which is not an unreachable speaker.
    #[test]
    fn before_the_first_point_nothing_was_recorded_yet() {
        let mut trend = Trend::default();
        trend.record(30.0, Some(310.0));
        trend.record(40.0, None);
        let text = |time| reading_text(&trend, time, |kelvin: &f64| kelvin.to_string());
        assert_eq!(text(10.0), texts::NOT_RECORDED_YET.get());
        assert_eq!(text(35.0), "310");
        assert_eq!(text(45.0), texts::NOT_READ.get());
    }
}
