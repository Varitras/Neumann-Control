//! A speaker's outputs as a picture: inputs left, outputs right (the KH 750's three, another
//! model's one), a curve for every route its mixes open, a Σ per output and the stages before
//! the output. Boxes, marks and routes are
//! clickable; the editor next to a box writes through the same fields as the columns.

use std::sync::Arc;

use eframe::egui::{
    self, epaint::CubicBezierShape, Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Id,
    Order, Pos2, Rect, Response, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};
use neumann_control_core::catalog::{Catalog, Entry, Group};
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

use super::details_fields::Fields;
use crate::display::shown_value;
use crate::meter;
use crate::panel_tabs::PanelTab;
use crate::paths;
use crate::signal_path::{
    self, passes, route_target, stages, switched_mix, Route, Socket, Stage, StageKind, Target,
    INPUTS,
};
use crate::state::SpeakerState;
use crate::texts;
use crate::ui_kit::theme::Tokens;
use crate::writes;

/// The narrowest the picture is drawn; where its marks need more (`required_width`), it is
/// wider. A narrower panel scrolls it sideways.
pub const SIGNAL_PATH_MIN_WIDTH: f32 = 700.0;
/// Between a focused part and its focus frame.
const FOCUS_GAP: f32 = 2.0;
const PICTURE_HEIGHT: f32 = 224.0;
const INPUT_BOX: Vec2 = Vec2::new(136.0, 56.0);
const OUTPUT_BOX: Vec2 = Vec2::new(140.0, 66.0);
const INPUT_TOP: f32 = 32.0;
const INPUT_STEP: f32 = 98.0;
const OUTPUT_STEP: f32 = 76.0;
/// From an input box's right edge to the Σ of the outputs.
const SUM_OFFSET: f32 = 64.0;
const SUM_RADIUS: f32 = 10.0;
/// Two routes into one Σ enter this far apart, so they do not read as one.
const ROUTE_SPREAD: f32 = 5.6;
/// How near the pointer must be to a curve to point at it.
const ROUTE_TOLERANCE: f32 = 7.0;
const ROUTE_SAMPLES: usize = 40;
/// Where along a route its dB mark and its own click target sit (0 at the input, 1 at Σ).
const ROUTE_MARK_AT: f32 = 0.76;
const ROUTE_TARGET: Vec2 = Vec2::new(16.0, 16.0);
const FULL_ROUTE_WIDTH: f32 = 2.5;
const LOWERED_ROUTE_WIDTH: f32 = 1.5;
const POINTED_ROUTE_WIDTH: f32 = 4.0;
const DIMMED: f32 = 0.2;
const BOX_PADDING: Vec2 = Vec2::new(10.0, 7.0);
const BOX_RADIUS: u8 = 6;
const TITLE_SIZE: f32 = 13.0;
const DETAIL_SIZE: f32 = 11.0;
const DETAIL_OFFSET: f32 = 18.0;
/// From one line under a box's title to the next.
const DETAIL_LINE: f32 = 14.0;
const CHIP_SIZE: f32 = 10.0;
const CHIP_PADDING: Vec2 = Vec2::new(8.0, 6.0);
const CHIP_RADIUS: u8 = 4;
const CHIP_MIN_GAP: f32 = 3.0;
const MARK_SIZE: f32 = 11.0;
const MARK_PADDING: Vec2 = Vec2::new(10.0, 4.0);
/// Between a dB mark and the Σ its route leads into.
const MARK_GAP: f32 = 4.0;
const METER_HEIGHT: f32 = 4.0;
/// Room right of the meter for its readout.
const READOUT_ROOM: f32 = 52.0;
const EDITOR_WIDTH: f32 = 280.0;
const EDITOR_GAP: f32 = 6.0;
const PICKED_ID: &str = "signal_path_picked";
/// The unit the catalog gives the meters.
const METER_UNIT: &str = "dB";

/// Where the picture's parts lie in `area`; also what the clicks are tested against.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub inputs: [Rect; INPUTS],
    /// The outputs in the order of `sockets`, with the Σ in front of each.
    pub sockets: Vec<Socket>,
    pub outputs: Vec<Rect>,
    pub sums: Vec<Pos2>,
}

impl Layout {
    /// The output's place among the drawn ones.
    pub fn place(&self, socket: Socket) -> usize {
        self.sockets
            .iter()
            .position(|drawn| *drawn == socket)
            .unwrap_or_default()
    }
}

/// The parts for `sockets`; a single output sits level with the middle of the inputs.
pub fn layout(area: Rect, sockets: &[Socket]) -> Layout {
    let input = |index: usize| {
        let top = area.top() + INPUT_TOP + index as f32 * INPUT_STEP;
        Rect::from_min_size(Pos2::new(area.left(), top), INPUT_BOX)
    };
    let inputs = [input(0), input(1)];
    let single_top = inputs[0].center().lerp(inputs[1].center(), 0.5).y - OUTPUT_BOX.y / 2.0;
    let output = |index: usize| {
        let left = area.right() - OUTPUT_BOX.x;
        let top = match sockets.len() {
            1 => single_top,
            _ => area.top() + index as f32 * OUTPUT_STEP,
        };
        Rect::from_min_size(Pos2::new(left, top), OUTPUT_BOX)
    };
    let outputs: Vec<Rect> = (0..sockets.len()).map(output).collect();
    let sum_x = area.left() + INPUT_BOX.x + SUM_OFFSET;
    Layout {
        inputs,
        sockets: sockets.to_vec(),
        sums: outputs
            .iter()
            .map(|rect| Pos2::new(sum_x, rect.center().y))
            .collect(),
        outputs,
    }
}

/// The curve from the input's box to the output's Σ, as cubic Bézier points.
pub fn route_points(layout: &Layout, input: usize, socket: Socket) -> [Pos2; 4] {
    let from = layout.inputs[input].right_center();
    let spread = (input as f32 - 0.5) * 2.0 * ROUTE_SPREAD;
    let to = layout.sums[layout.place(socket)] + Vec2::new(-SUM_RADIUS, spread);
    let bend = (to.x - from.x) * 0.5;
    [
        from,
        Pos2::new(from.x + bend, from.y),
        Pos2::new(to.x - bend, to.y),
        to,
    ]
}

fn curve(points: [Pos2; 4]) -> CubicBezierShape {
    CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, Stroke::NONE)
}

/// How far `pointer` is from the curve, measured at its samples.
pub fn route_distance(points: [Pos2; 4], pointer: Pos2) -> f32 {
    let shape = curve(points);
    (0..=ROUTE_SAMPLES)
        .map(|step| shape.sample(step as f32 / ROUTE_SAMPLES as f32))
        .map(|point| point.distance(pointer))
        .fold(f32::INFINITY, f32::min)
}

/// The route nearest to `pointer` within `ROUTE_TOLERANCE`: where curves cross, the highlight,
/// the tooltip and the click all mean the same one.
pub fn pointed_route(routes: &[Route], parts: &Layout, pointer: Pos2) -> Option<Route> {
    routes
        .iter()
        .map(|route| {
            let points = route_points(parts, route.input, route.socket);
            (route, route_distance(points, pointer))
        })
        .filter(|(_, distance)| *distance < ROUTE_TOLERANCE)
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(route, _)| *route)
}

/// What a box shows when clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Picked {
    Input(usize),
    Output(Socket),
}

#[derive(Default)]
pub struct SignalPathResponse {
    pub open_eq_on: Option<SscPath>,
    pub tab: Option<PanelTab>,
}

/// The output's name: as the EQ window gives it where there are several, else the speaker's
/// output as the columns head it.
pub fn socket_name(socket: Socket, several: bool) -> &'static str {
    let group = match socket {
        Socket::A => Group::Output1,
        Socket::B => Group::Output2,
        Socket::Own => Group::Output,
    };
    match several {
        true => texts::eq_output(group),
        false => group.title(texts::language()),
    }
}

fn input_name(input: usize) -> String {
    texts::clip_channel(true, texts::INPUT_CHANNELS[input])
}

/// One frame of the picture; `place` keeps the panels of several speakers apart.
pub(super) fn show(
    ui: &mut Ui,
    fields: &mut Fields,
    place: &str,
    floor: f64,
) -> SignalPathResponse {
    let hint = match signal_path::with_sockets(fields.catalog, fields.speaker.product()) {
        true => texts::SIGNAL_PATH_HINT,
        false => texts::SIGNAL_PATH_HINT_WITHOUT_DIAGRAM,
    };
    ui.weak(hint);
    ui.add_space(8.0);
    ScrollArea::horizontal()
        .id_salt((place, "signal_path"))
        .auto_shrink([false, true])
        .show(ui, |ui| picture(ui, fields, place, floor))
        .inner
}

fn picture(ui: &mut Ui, fields: &mut Fields, place: &str, floor: f64) -> SignalPathResponse {
    let mut response = SignalPathResponse::default();
    let speaker: &SpeakerState = fields.speaker;
    let catalog = fields.catalog;
    let product = speaker.product();
    let sockets = signal_path::outputs(catalog, product);
    let several = sockets.len() > 1;
    let name_of = |socket: Socket| socket_name(socket, several);
    let widest_lane = sockets
        .iter()
        .map(|socket| lane_width(ui, &shown_stages(*socket, speaker, catalog)))
        .fold(0.0, f32::max);
    let width = ui
        .available_width()
        .max(SIGNAL_PATH_MIN_WIDTH)
        .max(required_width(widest_lane));
    let (area, _) = ui.allocate_exact_size(Vec2::new(width, PICTURE_HEIGHT), Sense::hover());
    let parts = layout(area, &sockets);
    let routes = signal_path::routes(speaker, &sockets);
    let picked_id = Id::unique((PICKED_ID, place));
    let frame = ui.ctx().cumulative_frame_nr();
    // The choice belongs to the picture as it was just shown: after another tab or view, or
    // with the panel reopened, it is gone.
    let mut picked: Option<Picked> = ui
        .data(|data| data.get_temp::<(Option<Picked>, u64)>(picked_id))
        .filter(|(_, shown)| shown_just_before(*shown, frame))
        .and_then(|(picked, _)| picked);
    let mut focused: Option<Rect> = None;

    // Under everything else: what is left of the picture are the curves. Not a Tab stop: it
    // has no name of its own; the routes' targets are.
    let background = ui.interact(area, Id::unique((place, "signal_routes")), Sense::CLICK);
    let mut clicked_box = false;
    let mut hovered_box = None;
    let boxes = (0..INPUTS)
        .map(|input| (Picked::Input(input), parts.inputs[input], input_name(input)))
        .chain(sockets.iter().map(|socket| {
            let rect = parts.outputs[parts.place(*socket)];
            (Picked::Output(*socket), rect, name_of(*socket).to_owned())
        }));
    for (which, rect, name) in boxes {
        let clicked = clickable(ui, rect, Id::unique((place, "signal_box", which)), &name)
            .on_hover_cursor(CursorIcon::PointingHand);
        if clicked.has_focus() {
            focused = Some(rect);
        }
        if clicked.hovered() {
            hovered_box = Some(which);
        }
        if clicked.clicked() {
            clicked_box = true;
            picked = (picked != Some(which)).then_some(which);
        }
    }
    let share_entry = paths::catalog_entry(catalog, &Socket::Own.mix_path());
    let mut pointed = None;
    let mut wishes = Vec::new();
    let targets: Vec<Target> = routes
        .iter()
        .map(|route| route_target(route, catalog, product))
        .collect();
    let route_marks: Vec<Option<Mark>> = routes
        .iter()
        .map(|route| {
            let points = route_points(&parts, route.input, route.socket);
            route_mark(ui, route, points, share_entry)
        })
        .collect();
    let tip_of = |route: &Route, target: &Target| route_tip(route, target, share_entry, several);
    for ((route, target), mark) in routes.iter().zip(&targets).zip(&route_marks) {
        let points = route_points(&parts, route.input, route.socket);
        let name = match target {
            Target::Eq(_) => texts::signal_route(route.input, name_of(route.socket)),
            _ => texts::signal_route_into(route.input, name_of(route.socket)),
        };
        let least = Rect::from_center_size(curve(points).sample(ROUTE_MARK_AT), ROUTE_TARGET);
        let hit = mark.as_ref().map_or(least, |mark| least.union(mark.pill));
        let own = clickable(
            ui,
            hit,
            Id::unique((place, "signal_route", route.input, route.socket)),
            &name,
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip_of(route, target));
        if own.has_focus() {
            focused = Some(hit);
        }
        if own.hovered() {
            pointed = Some(*route);
        }
        if own.clicked() {
            wishes.push(target.clone());
        }
    }
    let on_curve = background
        .hover_pos()
        .filter(|_| hovered_box.is_none() && pointed.is_none())
        .and_then(|pointer| pointed_route(&routes, &parts, pointer));
    if let Some(route) = on_curve {
        pointed = Some(route);
        let at = routes
            .iter()
            .position(|known| *known == route)
            .unwrap_or_default();
        if background.clicked() {
            wishes.push(targets[at].clone());
        }
        background
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip_of(&route, &targets[at]));
    }

    let focus = hovered_box.or(picked);
    let tokens = Tokens::current(ui.ctx());
    let painter = ui.painter_at(area.expand(4.0));
    let now = ui.input(|input| input.time);
    let paint = Paint {
        tokens,
        now,
        floor,
        strong: ui.visuals().strong_text_color(),
        weak: ui.visuals().weak_text_color(),
        fill: ui.visuals().extreme_bg_color,
        lit_fill: ui.visuals().widgets.hovered.weak_bg_fill,
        border: ui.visuals().widgets.noninteractive.bg_stroke,
        panel: ui.visuals().panel_fill,
    };
    // A route under the pointer lights alone; else what the box under the pointer or the open
    // editor belongs to.
    let lights = |route: &Route| match (pointed, focus) {
        (Some(pointed), _) => pointed == *route,
        (None, None) => true,
        (None, Some(Picked::Input(input))) => input == route.input,
        (None, Some(Picked::Output(socket))) => socket == route.socket,
    };
    for (route, mark) in routes.iter().zip(&route_marks) {
        let lit = lights(route);
        let is_pointed = pointed == Some(*route);
        draw_route(
            &painter,
            &paint,
            &parts,
            route,
            lit,
            is_pointed,
            mark.as_ref(),
        );
    }
    let about = About {
        speaker,
        catalog,
        place,
        several,
    };
    for &socket in &sockets {
        let lit = match (pointed, focus) {
            (Some(pointed), _) => pointed.socket == socket,
            (None, None) => true,
            (None, Some(Picked::Input(input))) => routes
                .iter()
                .any(|route| route.input == input && route.socket == socket),
            (None, Some(Picked::Output(chosen))) => chosen == socket,
        };
        let color = paint.line(lit);
        let center = parts.sums[parts.place(socket)];
        let target = parts.outputs[parts.place(socket)].left_center();
        painter.line_segment(
            [center + Vec2::new(SUM_RADIUS, 0.0), target],
            Stroke::new(2.0, color),
        );
        painter.circle(center, SUM_RADIUS, paint.panel, Stroke::new(1.5, color));
        // Without a mix of two numbers the sum is unknown, not "every input off".
        let known = signal_path::mix(speaker, socket).is_some();
        let sign = match known {
            true => texts::SIGNAL_SUM,
            false => texts::UNKNOWN_VALUE,
        };
        painter.text(
            center,
            Align2::CENTER_CENTER,
            sign,
            FontId::proportional(12.0),
            paint.strong,
        );
        if !known {
            let unknown = texts::signal_mix_unknown(name_of(socket));
            let circle = Rect::from_center_size(center, Vec2::splat(2.0 * SUM_RADIUS));
            let response = ui.interact(
                circle,
                Id::unique((place, "signal_sum", socket)),
                Sense::hover(),
            );
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &unknown));
            response.on_hover_text(unknown);
        }
        let lane = Lane {
            from: center.x + SUM_RADIUS,
            to: target.x,
            y: center.y,
            color,
        };
        wishes.extend(marks(
            ui,
            &painter,
            &paint,
            &lane,
            &about,
            socket,
            &mut focused,
        ));
    }
    for wish in wishes {
        match wish {
            Target::Editor(socket) => {
                picked = Some(Picked::Output(socket));
                clicked_box = true;
            }
            Target::Eq(container) => response.open_eq_on = Some(container),
            Target::Tab(tab) => response.tab = Some(tab),
        }
    }
    let source_path = paths::path(paths::CURRENT_INPUT);
    let source = speaker
        .latest(&source_path)
        .zip(paths::catalog_entry(catalog, &source_path))
        .map_or_else(
            || texts::UNKNOWN_VALUE.to_owned(),
            |(value, entry)| shown_value(entry, value),
        );
    for (input, rect) in parts.inputs.iter().enumerate() {
        let meter = speaker.input_meters.get(input);
        let shown = BoxText {
            title: input_name(input),
            detail: vec![source.clone()],
            danger: false,
        };
        let state = box_state(Picked::Input(input), hovered_box, picked);
        draw_box(&painter, &paint, *rect, &shown, state, meter);
    }
    for &socket in &sockets {
        let muted = signal_path::muted(speaker, socket) == Some(true);
        let stages = shown_stages(socket, speaker, catalog);
        let shown = BoxText {
            title: name_of(socket).to_owned(),
            detail: output_lines(speaker, catalog, socket, &stages),
            danger: muted,
        };
        let meter = speaker.output_meters.get(socket.meter_index());
        let state = box_state(Picked::Output(socket), hovered_box, picked);
        let rect = parts.outputs[parts.place(socket)];
        draw_box(&painter, &paint, rect, &shown, state, meter);
    }

    if let Some(which) = picked {
        let anchor = match which {
            Picked::Input(input) => (parts.inputs[input].left_bottom(), Align2::LEFT_TOP),
            Picked::Output(socket) => (
                parts.outputs[parts.place(socket)].right_bottom(),
                Align2::RIGHT_TOP,
            ),
        };
        let shown = egui::Area::new(Id::unique((place, "signal_editor")))
            .order(Order::Foreground)
            .pivot(anchor.1)
            .fixed_pos(anchor.0 + Vec2::new(0.0, EDITOR_GAP))
            .constrain(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(EDITOR_WIDTH);
                    match which {
                        Picked::Output(socket) => output_editor(ui, fields, socket, several),
                        Picked::Input(input) => input_editor(ui, fields, input, &sockets),
                    }
                    message_line(ui, fields.speaker);
                    ui.button(texts::SIGNAL_EDITOR_CLOSE).clicked()
                })
            });
        let closed = shown.inner.inner;
        if closed || (shown.response.clicked_elsewhere() && !clicked_box) {
            picked = None;
        }
    }
    if let Some(rect) = focused {
        let stroke = ui.visuals().selection.stroke;
        painter.rect_stroke(
            rect.expand(FOCUS_GAP),
            CornerRadius::same(BOX_RADIUS),
            stroke,
            StrokeKind::Outside,
        );
    }
    ui.data_mut(|data| data.insert_temp(picked_id, (picked, frame)));
    response
}

/// Whether the picture was shown in this frame or the one before; anything older belongs to a
/// picture since left.
fn shown_just_before(shown: u64, frame: u64) -> bool {
    shown <= frame && frame - shown <= 1
}

/// A clickable part of the picture under `name`, for the pointer and for screen readers.
fn clickable(ui: &mut Ui, rect: Rect, id: Id, name: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    // The parts are placed by hand, not laid out, so egui does not scroll a focused one into
    // a narrow panel's view by itself.
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

struct Paint {
    tokens: Tokens,
    /// The UI clock and the meters' floor, for the boxes' meters.
    now: f64,
    floor: f64,
    strong: Color32,
    weak: Color32,
    fill: Color32,
    lit_fill: Color32,
    border: Stroke,
    panel: Color32,
}

impl Paint {
    fn line(&self, lit: bool) -> Color32 {
        match lit {
            true => self.tokens.accent,
            false => self.tokens.accent.gamma_multiply(DIMMED),
        }
    }
}

fn route_tip(route: &Route, target: &Target, entry: Option<&Entry>, several: bool) -> String {
    let share = share_text(entry, route.share_db);
    let name = socket_name(route.socket, several);
    match target {
        Target::Eq(_) => texts::signal_route_tip(route.input, name, &share),
        _ => texts::signal_route_into_tip(route.input, name, &share),
    }
}

/// A route's share as the editor's field shows it.
fn share_text(entry: Option<&Entry>, share_db: f64) -> String {
    entry.map_or_else(
        || texts::UNKNOWN_VALUE.to_owned(),
        |entry| shown_value(entry, &Value::from(share_db)),
    )
}

fn draw_route(
    painter: &egui::Painter,
    paint: &Paint,
    parts: &Layout,
    route: &Route,
    lit: bool,
    pointed: bool,
    mark: Option<&Mark>,
) {
    let points = route_points(parts, route.input, route.socket);
    let full = mark.is_none();
    let width = match (pointed, full) {
        (true, _) => POINTED_ROUTE_WIDTH,
        (false, true) => FULL_ROUTE_WIDTH,
        (false, false) => LOWERED_ROUTE_WIDTH,
    };
    let color = paint.line(lit || pointed);
    painter.add(CubicBezierShape::from_points_stroke(
        points,
        false,
        Color32::TRANSPARENT,
        Stroke::new(width, color),
    ));
    let Some(mark) = mark else {
        return;
    };
    let radius = CornerRadius::same(8);
    painter.rect_filled(mark.pill, radius, paint.panel);
    painter.rect_stroke(
        mark.pill,
        radius,
        Stroke::new(1.0, color),
        StrokeKind::Inside,
    );
    let text_at = mark.pill.center() - mark.galley.size() / 2.0;
    painter.galley(text_at, mark.galley.clone(), paint.strong);
}

/// A lowered route's dB mark: its text and where it is painted, which is also where it is
/// clicked.
struct Mark {
    pill: Rect,
    galley: Arc<Galley>,
}

/// The mark of a route below 0 dB; a route at full level has none.
fn route_mark(
    ui: &Ui,
    route: &Route,
    points: [Pos2; 4],
    share_entry: Option<&Entry>,
) -> Option<Mark> {
    if route.share_db == 0.0 {
        return None;
    }
    let galley = ui.painter().layout_no_wrap(
        share_text(share_entry, route.share_db),
        FontId::proportional(MARK_SIZE),
        ui.visuals().strong_text_color(),
    );
    let pill = Rect::from_center_size(
        curve(points).sample(ROUTE_MARK_AT),
        galley.size() + MARK_PADDING,
    );
    // A long value would reach into the Σ; the curve runs flat there, so the mark moves left.
    let overlap = pill.right() - (points[3].x - MARK_GAP);
    let pill = pill.translate(Vec2::new(-overlap.max(0.0), 0.0));
    Some(Mark { pill, galley })
}

/// The line from Σ to a socket the marks sit on.
struct Lane {
    from: f32,
    to: f32,
    y: f32,
    color: Color32,
}

/// Whose picture it is: the speaker, its catalog and the panel it is drawn in.
struct About<'a> {
    speaker: &'a SpeakerState,
    catalog: &'a Catalog,
    place: &'a str,
    /// The speaker has several outputs (the KH 750), which names them and their stages.
    several: bool,
}

/// The output's stages without those whose setting the speaker answered it does not have, as
/// its editor leaves their fields out.
fn shown_stages(socket: Socket, speaker: &SpeakerState, catalog: &Catalog) -> Vec<Stage> {
    stages(socket, catalog, speaker.product())
        .into_iter()
        .filter(|stage| {
            stage
                .value
                .as_ref()
                .is_none_or(|path| !speaker.absent.contains(path))
        })
        .collect()
}

/// What the marks of `stages` need between Σ and the output: their labels with padding and
/// the smallest gaps.
fn lane_width(ui: &Ui, stages: &[Stage]) -> f32 {
    let font = FontId::proportional(CHIP_SIZE);
    let labels: f32 = stages
        .iter()
        .map(|stage| {
            let name = texts::signal_stage_name(stage.kind).to_owned();
            let width = ui
                .painter()
                .layout_no_wrap(name, font.clone(), Color32::PLACEHOLDER)
                .size()
                .x;
            width + CHIP_PADDING.x
        })
        .sum();
    labels + (stages.len() as f32 + 1.0) * CHIP_MIN_GAP
}

/// The picture's width for a lane of `lane` points between Σ and the outputs.
pub fn required_width(lane: f32) -> f32 {
    INPUT_BOX.x + SUM_OFFSET + SUM_RADIUS + lane + OUTPUT_BOX.x
}

/// The output's stages as marks on its lane; the one clicked says where to go.
fn marks(
    ui: &mut Ui,
    painter: &egui::Painter,
    paint: &Paint,
    lane: &Lane,
    about: &About,
    socket: Socket,
    focused: &mut Option<Rect>,
) -> Option<Target> {
    let About {
        speaker,
        catalog,
        place,
        several,
    } = *about;
    let font = FontId::proportional(CHIP_SIZE);
    let stages = shown_stages(socket, speaker, catalog);
    let galleys: Vec<_> = stages
        .iter()
        .map(|stage| {
            painter.layout_no_wrap(
                texts::signal_stage_name(stage.kind).to_owned(),
                font.clone(),
                paint.strong,
            )
        })
        .collect();
    let widths: f32 = galleys
        .iter()
        .map(|galley| galley.size().x + CHIP_PADDING.x)
        .sum();
    let room = lane.to - lane.from;
    let gap = ((room - widths) / (stages.len() as f32 + 1.0)).max(CHIP_MIN_GAP);
    let mut x = lane.from + gap;
    let mut wish = None;
    for (stage, galley) in stages.iter().zip(galleys) {
        let size = galley.size() + CHIP_PADDING;
        let rect = Rect::from_min_size(Pos2::new(x, lane.y - size.y / 2.0), size);
        x += size.x + gap;
        let name = texts::signal_stage(stage.kind, socket_name(socket, several));
        let id = Id::unique((place, "signal_mark", socket, stage.kind));
        let response = match &stage.target {
            Some(_) => clickable(ui, rect, id, &name).on_hover_cursor(CursorIcon::PointingHand),
            None => {
                let response = ui.interact(rect, id, Sense::hover());
                response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
                response
            }
        };
        // An inverted phase is set on its mark, also for a screen reader, not only in its tip.
        let lit = signal_path::inverted(speaker, std::slice::from_ref(stage));
        if stage.kind == StageKind::Polarity {
            let role = match stage.target {
                Some(_) => Role::Button,
                None => Role::Label,
            };
            response.widget_info(|| {
                let mut info = WidgetInfo::labeled(role, true, &name);
                info.selected = Some(lit);
                info
            });
        }
        if response.has_focus() {
            *focused = Some(rect);
        }
        let hovered = response.hovered() && stage.target.is_some();
        let clicked = response.clicked();
        response.on_hover_text(mark_tip(stage, speaker, catalog, several));
        let look = MarkLook {
            line: lane.color,
            hovered,
            lit,
        };
        draw_mark(painter, paint, rect, galley, stage, look);
        if clicked {
            wish = stage.target.clone();
        }
    }
    wish
}

/// How a mark is drawn: its lane's colour, under the pointer, and filled while its setting is
/// on (an inverted phase).
#[derive(Clone, Copy)]
struct MarkLook {
    line: Color32,
    hovered: bool,
    lit: bool,
}

fn draw_mark(
    painter: &egui::Painter,
    paint: &Paint,
    rect: Rect,
    galley: std::sync::Arc<egui::Galley>,
    stage: &Stage,
    look: MarkLook,
) {
    let MarkLook { line, hovered, lit } = look;
    let radius = CornerRadius::same(CHIP_RADIUS);
    let fill = match lit {
        true => paint.tokens.accent,
        false => paint.fill,
    };
    painter.rect_filled(rect, radius, fill);
    let (border, text) = match (lit, stage.documented) {
        (true, _) => (paint.tokens.accent, paint.tokens.accent_text),
        (false, true) => (line, paint.strong),
        (false, false) => (paint.weak, paint.weak),
    };
    painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    if hovered {
        painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(CHIP_RADIUS + 1),
            Stroke::new(1.5, paint.strong),
            StrokeKind::Outside,
        );
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, text);
}

/// The stage's value, if it has one, above what it is.
/// Without a block diagram the hint above the picture says that no position is documented.
fn mark_tip(stage: &Stage, speaker: &SpeakerState, catalog: &Catalog, several: bool) -> String {
    let tip = texts::signal_stage_tip(stage.kind, several);
    let what = match stage.documented || !several {
        true => tip.to_owned(),
        false => format!("{tip}\n{}", texts::SIGNAL_LEVEL_UNDOCUMENTED.get()),
    };
    match &stage.value {
        Some(path) => format!("{}\n{what}", value_text(speaker, catalog, path)),
        None => what,
    }
}

/// A value as the columns show it, in the chosen unit; "?" while unknown.
fn value_text(speaker: &SpeakerState, catalog: &Catalog, path: &SscPath) -> String {
    let entry = paths::catalog_entry(catalog, path);
    match (speaker.latest(path), entry) {
        (Some(value), Some(entry)) => shown_value(entry, value),
        _ => texts::UNKNOWN_VALUE.to_owned(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BoxState {
    Plain,
    Hovered,
    Picked,
}

fn box_state(which: Picked, hovered: Option<Picked>, picked: Option<Picked>) -> BoxState {
    if picked == Some(which) {
        return BoxState::Picked;
    }
    match hovered == Some(which) {
        true => BoxState::Hovered,
        false => BoxState::Plain,
    }
}

struct BoxText {
    title: String,
    /// One line each, under the title.
    detail: Vec<String>,
    danger: bool,
}

/// What an output's box says under its name: its level, or "muted" instead, and below an
/// inverted phase. Its delay shows when pointing at its mark, and in the editor.
fn output_lines(
    speaker: &SpeakerState,
    catalog: &Catalog,
    socket: Socket,
    stages: &[Stage],
) -> Vec<String> {
    let first = match signal_path::muted(speaker, socket) == Some(true) {
        true => texts::SIGNAL_MUTED.get().to_owned(),
        false => value_text(speaker, catalog, &socket.level_path()),
    };
    let inverted = signal_path::inverted(speaker, stages);
    let below = inverted.then(|| texts::SIGNAL_INVERTED.get().to_owned());
    std::iter::once(first).chain(below).collect()
}

fn draw_box(
    painter: &egui::Painter,
    paint: &Paint,
    rect: Rect,
    shown: &BoxText,
    state: BoxState,
    meter: Option<&meter::MeterState>,
) {
    let (now, floor) = (paint.now, paint.floor);
    let fill = match state {
        BoxState::Plain => paint.fill,
        BoxState::Hovered | BoxState::Picked => paint.lit_fill,
    };
    let border = match (state, shown.danger) {
        (BoxState::Picked, _) => Stroke::new(2.0, paint.tokens.accent),
        (_, true) => Stroke::new(1.5, paint.tokens.danger),
        (BoxState::Hovered, false) => Stroke::new(1.0, paint.strong),
        (BoxState::Plain, false) => paint.border,
    };
    let radius = CornerRadius::same(BOX_RADIUS);
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, border, StrokeKind::Inside);
    let inner = rect.shrink2(BOX_PADDING);
    painter.text(
        inner.left_top(),
        Align2::LEFT_TOP,
        &shown.title,
        FontId::proportional(TITLE_SIZE),
        paint.strong,
    );
    let detail_color = match shown.danger {
        true => paint.tokens.danger,
        false => paint.weak,
    };
    for (index, line) in shown.detail.iter().enumerate() {
        let below = DETAIL_OFFSET + index as f32 * DETAIL_LINE;
        painter.text(
            inner.left_top() + Vec2::new(0.0, below),
            Align2::LEFT_TOP,
            line,
            FontId::proportional(DETAIL_SIZE),
            detail_color,
        );
    }
    // Monitors report no output meters: no bar rather than an empty one.
    let Some(meter) = meter else {
        return;
    };
    let bar = Rect::from_min_size(
        Pos2::new(inner.left(), inner.bottom() - METER_HEIGHT),
        Vec2::new(inner.width() - READOUT_ROOM, METER_HEIGHT),
    );
    painter.rect_filled(bar, CornerRadius::same(2), paint.panel);
    let lit = meter::position(meter.shown(now), floor);
    let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * lit, bar.height()));
    painter.rect_filled(filled, CornerRadius::same(2), paint.tokens.meter_safe);
    let readout = meter_text(meter.readout(now, floor));
    painter.text(
        Pos2::new(inner.right(), bar.center().y),
        Align2::RIGHT_CENTER,
        readout,
        FontId::proportional(DETAIL_SIZE),
        paint.weak,
    );
}

/// A box's meter readout: the strip's, with its unit; a dash below the floor.
fn meter_text(readout: Option<i32>) -> String {
    match readout {
        Some(_) => format!("{} {}", texts::meter_readout(readout), METER_UNIT),
        None => texts::meter_readout(None),
    }
}

/// Level, each input's share with its switch, delay and mute of one output.
fn output_editor(ui: &mut Ui, fields: &mut Fields, socket: Socket, several: bool) {
    ui.strong(socket_name(socket, several));
    let catalog = fields.catalog;
    let entry = |path: SscPath| paths::catalog_entry(catalog, &path);
    // The model's own entries only (the polarity is a monitor's), and none it said it lacks.
    let present = |fields: &Fields, path: &SscPath| {
        signal_path::has(catalog, fields.speaker.product(), path)
            && !fields.speaker.absent.contains(path)
    };
    if let Some(level) =
        entry(socket.level_path()).filter(|_| present(fields, &socket.level_path()))
    {
        match socket {
            // The strip's fader shows this level and holds what was sent.
            Socket::Own => fields.level(ui, level),
            Socket::A | Socket::B => fields.number(ui, level),
        }
    }
    if let Some(mix) = entry(socket.mix_path()).filter(|_| present(fields, &socket.mix_path())) {
        for input in 0..INPUTS {
            ui.horizontal(|ui| {
                let label = ui.label(input_name(input));
                if input_switch(ui, fields, socket, input, socket_name(socket, several)) {
                    fields.list_element(ui, mix, input, label.id);
                }
            });
        }
    }
    if let Some(delay) =
        entry(socket.delay_path()).filter(|_| present(fields, &socket.delay_path()))
    {
        fields.number(ui, delay);
    }
    if let Some(mute) = entry(socket.mute_path()).filter(|_| present(fields, &socket.mute_path())) {
        fields.switch(ui, mute);
    }
    let polarity = socket.polarity_path();
    if let Some(switch) = entry(polarity.clone()).filter(|_| present(fields, &polarity)) {
        fields.switch(ui, switch);
    }
}

/// Where one input goes: its share in each output, with the switch.
fn input_editor(ui: &mut Ui, fields: &mut Fields, input: usize, sockets: &[Socket]) {
    ui.strong(texts::signal_input_reaches(input));
    let catalog = fields.catalog;
    let several = sockets.len() > 1;
    for &socket in sockets {
        let path = socket.mix_path();
        if fields.speaker.absent.contains(&path) {
            continue;
        }
        let Some(mix) = paths::catalog_entry(catalog, &path) else {
            continue;
        };
        ui.horizontal(|ui| {
            let name = socket_name(socket, several);
            let label = ui.label(name);
            if input_switch(ui, fields, socket, input, name) {
                fields.list_element(ui, mix, input, label.id);
            }
        });
    }
}

/// "an" and "aus" for one input into `output`; writes the whole mix, and only while it is
/// known. True while the input is on, also right after switching it on, so its share can be
/// set beside it. Right after switching it off the share is gone in the same frame: a share
/// still held by an unfinished edit would otherwise be written when it loses focus to the
/// click, and switch the input on again.
fn input_switch(
    ui: &mut Ui,
    fields: &mut Fields,
    socket: Socket,
    input: usize,
    output: &str,
) -> bool {
    let on = signal_path::mix(fields.speaker, socket).map(|mix| passes(mix[input]));
    // Greyed like the fields beside it: unknown, not connected, or not writable on this model.
    let known =
        on.is_some() && writes::can_write(fields.speaker, fields.catalog, &socket.mix_path());
    // Short on the button; the input is named in full for screen readers.
    let choose = |ui: &mut Ui, wanted: bool, shown: &str, name: String| {
        let selected = on == Some(wanted);
        let response = ui.add_enabled(known, egui::Button::selectable(selected, shown));
        response.widget_info(|| WidgetInfo::selected(Role::Button, known, selected, &name));
        response.clicked().then_some(wanted)
    };
    let on_word = texts::SIGNAL_INPUT_ON.get();
    let off_word = texts::SIGNAL_INPUT_OFF.get();
    // Both buttons are drawn every frame; the second must not depend on the first's click.
    let switched_on = choose(ui, true, on_word, texts::signal_input_on(input, output));
    let switched_off = choose(ui, false, off_word, texts::signal_input_off(input, output));
    let chosen = switched_on.or(switched_off);
    if let Some(wanted) = chosen.filter(|wanted| Some(*wanted) != on) {
        if let Some(value) = switched_mix(fields.speaker, socket, input, wanted) {
            fields.write(ui, socket.mix_path(), value);
        }
        return wanted;
    }
    on == Some(true)
}

/// The speaker's last message, so a refusal (the policy's or the device's) shows where the
/// change was made.
fn message_line(ui: &mut Ui, speaker: &SpeakerState) {
    if let Some(message) = &speaker.message {
        ui.colored_label(ui.visuals().warn_fg_color, texts::describe_message(message));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SpeakerKey;
    use neumann_control_core::address::{parse_address, SSC_PORT};
    use neumann_control_core::speaker::Event;
    use serde_json::json;

    fn speaker_with(values: &[(&str, Value)]) -> SpeakerState {
        let address = parse_address("fe80::1%7", SSC_PORT).unwrap();
        let mut speaker = SpeakerState::new(SpeakerKey::Address(address), address);
        for (text, value) in values {
            let path = paths::path(text);
            speaker.apply(
                Event::Value {
                    path,
                    value: value.clone(),
                },
                0.0,
            );
        }
        speaker
    }

    /// The box names the output's level and, on its own line below, an inverted phase; muted
    /// says so instead of the level.
    #[test]
    fn an_output_box_shows_its_level_and_an_inverted_phase_below() {
        let catalog = Catalog::embedded();
        let monitor = stages(Socket::Own, catalog, "KH 120 II");
        let speaker = speaker_with(&[
            ("audio/out/level", json!(100.0)),
            ("audio/out/phaseinversion", json!(true)),
        ]);
        let lines = output_lines(&speaker, catalog, Socket::Own, &monitor);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[0].contains("100") && lines[0].contains("dB SPL"),
            "{lines:?}"
        );
        assert_eq!(lines[1], texts::SIGNAL_INVERTED.get());
        let plain = speaker_with(&[("audio/out/level", json!(100.0))]);
        assert_eq!(
            output_lines(&plain, catalog, Socket::Own, &monitor).len(),
            1
        );
        let muted = speaker_with(&[
            ("audio/out/level", json!(100.0)),
            ("audio/out/mute", json!(true)),
        ]);
        let lines = output_lines(&muted, catalog, Socket::Own, &monitor);
        assert_eq!(lines, vec![texts::SIGNAL_MUTED.get().to_owned()]);
    }

    fn area(width: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(width, PICTURE_HEIGHT))
    }

    /// At the narrowest width the picture draws at, no two boxes and no box and Σ overlap.
    #[test]
    fn the_parts_do_not_overlap_at_the_minimum_width() {
        let parts = layout(area(SIGNAL_PATH_MIN_WIDTH), &Socket::ALL);
        let boxes: Vec<Rect> = parts.inputs.iter().chain(&parts.outputs).copied().collect();
        for (index, first) in boxes.iter().enumerate() {
            for second in &boxes[index + 1..] {
                assert!(!first.intersects(*second), "{first:?} {second:?}");
            }
        }
        for sum in parts.sums {
            let circle = Rect::from_center_size(sum, Vec2::splat(2.0 * SUM_RADIUS));
            assert!(boxes.iter().all(|part| !part.intersects(circle)));
        }
    }

    /// The longest dB mark stays left of the Σ it leads into, on every route of both inputs.
    #[test]
    fn a_long_db_mark_ends_before_its_sum() {
        let context = egui::Context::default();
        let mut output = context.run_ui(Default::default(), |ui| {
            let parts = layout(area(SIGNAL_PATH_MIN_WIDTH), &Socket::ALL);
            let share = paths::catalog_entry(Catalog::embedded(), &Socket::Own.mix_path());
            for input in 0..INPUTS {
                for socket in Socket::ALL {
                    let route = Route {
                        input,
                        socket,
                        share_db: -99.5,
                    };
                    let points = route_points(&parts, input, socket);
                    let mark = route_mark(ui, &route, points, share).expect("a mark");
                    assert!(mark.galley.text().contains("99"), "{}", mark.galley.text());
                    let sum = parts.sums[parts.place(socket)].x - SUM_RADIUS;
                    assert!(
                        mark.pill.right() < sum,
                        "{input} {socket:?} {:?}",
                        mark.pill
                    );
                }
            }
        });
        output.textures_delta.clear();
    }

    /// A closed native panel takes its frame count with it; the new one counts from zero, and
    /// a choice from a later frame of the old one is not this picture's.
    #[test]
    fn a_choice_from_a_window_since_closed_is_not_kept() {
        assert!(shown_just_before(41, 42));
        assert!(shown_just_before(42, 42));
        assert!(!shown_just_before(40, 42));
        assert!(!shown_just_before(100, 3));
    }

    #[test]
    fn a_route_runs_from_its_input_to_its_sum() {
        let parts = layout(area(800.0), &Socket::ALL);
        let points = route_points(&parts, 1, Socket::Own);
        assert_eq!(points[0], parts.inputs[1].right_center());
        assert!((points[3].x - (parts.sums[2].x - SUM_RADIUS)).abs() < 0.01);
        assert!(route_distance(points, curve(points).sample(0.5)) < ROUTE_TOLERANCE);
        assert!(route_distance(points, parts.outputs[0].center()) > ROUTE_TOLERANCE);
    }

    /// The two routes into one Σ arrive apart.
    #[test]
    fn two_routes_into_one_sum_arrive_apart() {
        let parts = layout(area(800.0), &Socket::ALL);
        let a = route_points(&parts, 0, Socket::Own)[3];
        let b = route_points(&parts, 1, Socket::Own)[3];
        assert!(b.y - a.y >= ROUTE_SPREAD);
    }

    /// The factory mix's routes, as `signal_path::routes` gives them.
    fn factory_routes() -> Vec<Route> {
        let route = |input, socket, share_db| Route {
            input,
            socket,
            share_db,
        };
        vec![
            route(0, Socket::A, 0.0),
            route(1, Socket::B, -6.0),
            route(0, Socket::Own, 0.0),
            route(1, Socket::Own, 0.0),
        ]
    }

    /// Where two curves cross, the highlight showed the first route near the pointer and the
    /// click opened the last one: both must be the nearest.
    #[test]
    fn at_a_crossing_the_nearest_route_is_pointed_at() {
        let parts = layout(area(800.0), &Socket::ALL);
        let routes = factory_routes();
        let own = route_points(&parts, 1, Socket::B);
        let other = route_points(&parts, 0, Socket::Own);
        let near_both = (1..ROUTE_SAMPLES)
            .map(|step| curve(own).sample(step as f32 / ROUTE_SAMPLES as f32))
            .find(|point| {
                let to_other = route_distance(other, *point);
                to_other < ROUTE_TOLERANCE && to_other > 1.0
            })
            .expect("route B to B passes near route A to the woofer");
        assert_eq!(
            pointed_route(&routes, &parts, near_both).map(|route| (route.input, route.socket)),
            Some((1, Socket::B))
        );
    }

    /// Below the floor the strip shows a dash, not the sign of an unknown value.
    #[test]
    fn a_silent_meter_reads_like_the_strip() {
        assert_eq!(meter_text(None), texts::meter_readout(None));
        assert_eq!(meter_text(Some(-35)), "−35 dB");
    }

    /// The mix has no step: the mark shows what the editor shows, not a rounded value.
    #[test]
    fn a_route_s_mark_shows_the_share_like_the_editor() {
        let catalog = Catalog::embedded();
        let entry = paths::catalog_entry(catalog, &Socket::B.mix_path());
        let shown = |share| share_text(entry, share);
        assert_eq!(
            shown(-6.5),
            shown_value(entry.unwrap(), &serde_json::json!(-6.5))
        );
        assert_ne!(shown(-0.4), shown(0.0));
    }

    /// A monitor's single output sits level with the middle of the two inputs.
    #[test]
    fn a_single_output_sits_between_the_inputs() {
        let parts = layout(area(SIGNAL_PATH_MIN_WIDTH), &[Socket::Own]);
        assert_eq!(parts.outputs.len(), 1);
        let middle = (parts.inputs[0].center().y + parts.inputs[1].center().y) / 2.0;
        assert!((parts.outputs[0].center().y - middle).abs() < 0.5);
        assert!((parts.sums[0].y - middle).abs() < 0.5);
        let points = route_points(&parts, 1, Socket::Own);
        assert!((points[3].x - (parts.sums[0].x - SUM_RADIUS)).abs() < 0.01);
    }

    /// The woofer's seven marks needed more than the narrowest picture's lane in German, and the
    /// limiter lay over the woofer's box: the picture now takes the width its marks need.
    #[test]
    fn the_widest_lane_fits_its_marks_in_both_languages() {
        let context = egui::Context::default();
        crate::ui_kit::fonts::install(&context);
        let stages = stages(Socket::Own, Catalog::embedded(), "KH 750");
        for language in neumann_control_core::settings::Language::ALL {
            texts::set_language(language);
            let mut lane = 0.0;
            context
                .run_ui(egui::RawInput::default(), |ui| {
                    lane = lane_width(ui, &stages);
                })
                .textures_delta
                .clear();
            let width = required_width(lane).max(SIGNAL_PATH_MIN_WIDTH);
            let parts = layout(area(width), &Socket::ALL);
            let room = parts.outputs[2].left() - (parts.sums[2].x + SUM_RADIUS);
            assert!(room >= lane - 0.01, "{language:?}: {room} < {lane}");
        }
        texts::set_language(neumann_control_core::settings::Language::German);
        let mut lane = 0.0;
        context
            .run_ui(egui::RawInput::default(), |ui| {
                lane = lane_width(ui, &stages);
            })
            .textures_delta
            .clear();
        assert!(
            required_width(lane) > SIGNAL_PATH_MIN_WIDTH,
            "the case this guards"
        );
    }

    /// The panel's content at its default width: the window less its frame and the scroll bar.
    const DEFAULT_CONTENT_WIDTH: f32 = super::super::panel::PANEL_WINDOW_SIZE[0] - 24.0;

    /// With the stages named like their settings the woofer's lane outgrew the default panel,
    /// which then scrolled sideways and cut the outputs off.
    #[test]
    fn the_kh750_picture_fits_the_default_panel_in_both_languages() {
        let context = egui::Context::default();
        crate::ui_kit::fonts::install(&context);
        let stages = stages(Socket::Own, Catalog::embedded(), "KH 750");
        for language in neumann_control_core::settings::Language::ALL {
            texts::set_language(language);
            let mut lane = 0.0;
            context
                .run_ui(egui::RawInput::default(), |ui| {
                    lane = lane_width(ui, &stages);
                })
                .textures_delta
                .clear();
            let needed = required_width(lane);
            assert!(needed <= DEFAULT_CONTENT_WIDTH, "{language:?}: {needed}");
        }
        texts::set_language(neumann_control_core::settings::Language::German);
    }
}
