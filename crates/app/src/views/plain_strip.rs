//! The parts only the plain design's strip has: one dot for the four LEDs beside the name, the
//! EQ button with the curve on it, and what is wrong in words at the strip's foot. The strip
//! itself, its gestures and its layout are `strip`'s in both designs.

use std::sync::Arc;

use eframe::egui::{
    self, pos2, vec2, Align, Button, Color32, FontId, Id, Label, Layout, Rect, Response, RichText,
    Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
};
use neumann_control_core::catalog::Catalog;
use neumann_control_core::settings::ButtonLabels;

use super::meters::MeterLook;
use super::strip;
use crate::eq_overview::{overview, EqOverview};
use crate::paths;
use crate::state::{SpeakerState, Status};
use crate::status_leds::{active_warnings, reported, status_leds, StatusLeds, Summary};
use crate::texts;
use crate::ui_kit::theme::Tokens;
use crate::ui_kit::{icons, labels};

/// With the output meters a strip needs more room.
pub const MONITOR_WIDTH: f32 = 204.0;
const SUBWOOFER_WIDTH: f32 = 240.0;
const MONITOR_METERS: MeterLook = MeterLook {
    width: 26.0,
    solid: true,
    gap: 12.0,
};
pub(super) const SUBWOOFER_METERS: MeterLook = MeterLook {
    width: 17.0,
    solid: true,
    gap: 5.0,
};
const DOT_RADIUS: f32 = 3.5;
/// The details button at the end of the name's line.
const DETAILS_WIDTH: f32 = 24.0;
const DETAILS_SIZE: f32 = 14.0;
const EQ_HEIGHT: f32 = 30.0;
const EQ_PADDING: f32 = 9.0;
/// The curve's height at the graph's own ±12 dB; higher bands are cut off.
const CURVE_RANGE_DB: f64 = 12.0;
const CURVE_MARGIN: f32 = 4.0;
const CURVE_WIDTH: f32 = 1.5;
const OVERVIEW_ID: &str = "eq_overview";

/// From the catalog, not from the meters: before their first reading there are none, and the
/// strip would jump.
fn has_output_meters(product: &str, catalog: &Catalog) -> bool {
    let meter = paths::path(paths::OUTPUT_METER);
    catalog
        .entries_for(product)
        .iter()
        .any(|entry| entry.path == meter)
}

pub fn width(product: &str, catalog: &Catalog) -> f32 {
    match has_output_meters(product, catalog) {
        true => SUBWOOFER_WIDTH,
        false => MONITOR_WIDTH,
    }
}

pub fn meter_look(product: &str, catalog: &Catalog) -> MeterLook {
    match has_output_meters(product, catalog) {
        true => SUBWOOFER_METERS,
        false => MONITOR_METERS,
    }
}

/// The dot, the name and the details button on one line. True when one of the last two was
/// clicked.
pub fn title(ui: &mut Ui, speaker: &SpeakerState, tokens: &Tokens) -> bool {
    dot(ui, speaker, tokens);
    let room = ui.available_width() - DETAILS_WIDTH - ui.spacing().item_spacing.x;
    let size = vec2(room.max(0.0), ui.spacing().interact_size.y);
    let named = ui
        .allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(size.x);
            strip::name(ui, speaker)
        })
        .inner;
    let symbol = RichText::new(icons::DETAILS.to_string()).size(DETAILS_SIZE);
    ui.spacing_mut().button_padding.x = 0.0;
    let size = vec2(DETAILS_WIDTH, ui.spacing().interact_size.y);
    let details = ui.add_sized(size, Button::new(symbol).frame_when_inactive(false));
    let details = labels::named(details, texts::DETAILS.get(), true, Role::Button, None);
    named || details.clicked()
}

/// One dot in the colour of the most pressing state, naming every state there is.
pub fn dot(ui: &mut Ui, speaker: &SpeakerState, tokens: &Tokens) {
    let leds = status_leds(speaker);
    let color = match leds.summary() {
        Summary::Unreachable => tokens.unreachable,
        Summary::Clip => tokens.danger,
        Summary::Warning | Summary::Connecting => tokens.connecting,
        Summary::Local => tokens.accent,
        Summary::Connected => tokens.connected,
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(2.0 * DOT_RADIUS), Sense::hover());
    ui.painter().circle_filled(rect.center(), DOT_RADIUS, color);
    let states = states(speaker, &leds);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &states));
    response.on_hover_text(states);
}

fn states(speaker: &SpeakerState, leds: &StatusLeds) -> String {
    let connection = match speaker.status {
        Status::Connected => texts::COLOR_CONNECTED,
        Status::Connecting => texts::COLOR_CONNECTING,
        Status::Unreachable => texts::STATE_UNREACHABLE,
    };
    let lit = [
        (leds.clip, texts::LED_CLIP),
        (leds.warning, texts::LED_WARNING),
        (leds.local, texts::LED_LOCAL),
    ];
    let mut states = vec![connection.get()];
    states.extend(lit.iter().filter(|(on, _)| *on).map(|(_, text)| text.get()));
    states.join(", ")
}

/// A device warning and LOCAL in words; clips show on the meters. At the foot, as the messages:
/// above the fader a line that comes and goes would move every fader of the desk.
pub fn problems(ui: &mut Ui, speaker: &SpeakerState, tokens: &Tokens) {
    for problem in problem_texts(speaker) {
        let text = RichText::new(problem).small().color(tokens.danger);
        ui.add(Label::new(text).wrap());
    }
}

fn problem_texts(speaker: &SpeakerState) -> Vec<String> {
    let leds = status_leds(speaker);
    let mut problems = Vec::new();
    if leds.warning {
        let warnings = reported(speaker, paths::WARNINGS).and_then(active_warnings);
        problems.extend(warnings.unwrap_or_default());
    }
    if leds.local {
        problems.push(texts::LED_LOCAL.get().to_owned());
    }
    problems
}

/// EQ as a button across the strip with the speaker's curve on it.
pub fn eq_button(
    ui: &mut Ui,
    speaker: &SpeakerState,
    catalog: &Catalog,
    enabled: bool,
) -> Response {
    let tokens = Tokens::current(ui.ctx());
    let size = vec2(ui.available_width(), EQ_HEIGHT);
    let response = ui.add_enabled(enabled, Button::new("").min_size(size));
    let rect = response.rect;
    let font = FontId::proportional(labels::body_size(ui));
    // The curve needs the room of a symbol beside the word; "symbols only" shows it instead.
    let symbols_only = labels::current() == ButtonLabels::Symbols;
    let word = ui.painter().text(
        pos2(rect.left() + EQ_PADDING, rect.center().y),
        egui::Align2::LEFT_CENTER,
        match symbols_only {
            true => icons::EQ.to_string(),
            false => texts::EQ.get().to_owned(),
        },
        font,
        tokens.text,
    );
    let area = Rect::from_min_max(
        pos2(word.right() + EQ_PADDING, rect.top() + CURVE_MARGIN),
        pos2(rect.right() - CURVE_MARGIN, rect.bottom() - CURVE_MARGIN),
    );
    if let Some(overview) = kept_overview(ui, speaker, catalog) {
        paint_curve(ui, area, &overview.curve, tokens.accent, &tokens);
    }
    labels::named(response, texts::EQ.get(), symbols_only, Role::Button, None)
}

fn kept_overview(ui: &Ui, speaker: &SpeakerState, catalog: &Catalog) -> Option<Arc<EqOverview>> {
    let id = Id::unique((OVERVIEW_ID, speaker.instance));
    let kept = ui.data(|data| data.get_temp::<Arc<EqOverview>>(id));
    let shown = overview(kept.clone(), speaker, catalog)?;
    let unchanged = kept.is_some_and(|kept| Arc::ptr_eq(&kept, &shown));
    if !unchanged {
        let fresh = Arc::clone(&shown);
        ui.data_mut(|data| data.insert_temp(id, fresh));
    }
    Some(shown)
}

fn paint_curve(ui: &Ui, area: Rect, curve: &[f64], color: Color32, tokens: &Tokens) {
    let last = curve.len().saturating_sub(1).max(1) as f32;
    let points = curve
        .iter()
        .enumerate()
        .map(|(point, db)| {
            let height = (db / CURVE_RANGE_DB).clamp(-1.0, 1.0) as f32;
            pos2(
                area.left() + area.width() * point as f32 / last,
                area.center().y - height * area.height() / 2.0,
            )
        })
        .collect();
    let zero = Stroke::new(1.0, tokens.border);
    ui.painter().hline(area.x_range(), area.center().y, zero);
    ui.painter()
        .add(Shape::line(points, Stroke::new(CURVE_WIDTH, color)));
}
