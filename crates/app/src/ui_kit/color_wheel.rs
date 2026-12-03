//! The colour picker of the settings: a swatch per colour that opens a colour wheel (hue around,
//! saturation outwards), a brightness slider and a hex code field below it.

use eframe::egui::{
    accesskit::Role, epaint::Mesh, vec2, Color32, CornerRadius, Id, Pos2, Response, Sense, Shape,
    Slider, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};

use super::eq_palette::{hex, parse_hex};
use super::text_field::text_field;
use crate::hsv::{hsv_of, rgb_of, wheel_pick, wheel_point, Hsv, FULL_TURN};
use crate::texts;

/// The wheel's last position, so brightness 0 (black for every hue) does not lose hue and
/// saturation.
const LAST_POSITION_ID: &str = "colour-last-position";
const HEX_TYPED_ID: &str = "colour-hex-being-typed";
/// The key of the one colour whose picker is open.
const OPEN_ID: &str = "colour-picker-open";
const WHEEL_DIAMETER: f32 = 140.0;
/// Enough quads that the rings and sectors do not show as steps.
const WHEEL_SEGMENTS: usize = 72;
const WHEEL_RINGS: usize = 8;
const MARKER_RADIUS: f32 = 6.0;
const MARKER_INNER_WIDTH: f32 = 2.0;
const MARKER_OUTER_WIDTH: f32 = 1.0;
const HEX_FIELD_WIDTH: f32 = 80.0;
const HEX_ERROR_WIDTH: f32 = 1.0;
const HEX_PREFIX: char = '#';

/// A swatch of `shown` named `name` with the name beside it, and below it the picker while it
/// is open. Returns a new colour as `picker_for` does.
pub fn color_row(ui: &mut Ui, key: &str, name: &str, shown: Color32) -> Option<Color32> {
    ui.horizontal(|ui| {
        swatch(ui, key, name, shown);
        ui.label(name);
    });
    picker_for(ui, key, shown)
}

/// A swatch of `shown`, as large as egui's own colour button; a click opens the picker of `key`
/// (which tells the colours apart) and closes any other, a second click closes it.
pub fn swatch(ui: &mut Ui, key: &str, name: &str, shown: Color32) {
    let (rect, response) = ui.allocate_exact_size(ui.spacing().interact_size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::ColorWell, enabled, name));
    let visuals = ui.visuals().widgets.inactive;
    ui.painter().rect(
        rect,
        visuals.corner_radius,
        shown,
        visuals.bg_stroke,
        StrokeKind::Inside,
    );
    if !response.clicked() {
        return;
    }
    let open_id = Id::unique(OPEN_ID);
    let was_open = is_open(ui, key);
    let opened = (!was_open).then(|| key.to_owned());
    ui.data_mut(|data| data.insert_temp(open_id, opened.unwrap_or_default()));
}

fn is_open(ui: &Ui, key: &str) -> bool {
    ui.data(|data| data.get_temp::<String>(Id::unique(OPEN_ID)))
        .as_deref()
        == Some(key)
}

/// The picker of `key` while its swatch has opened it, else nothing. Returns a new colour as
/// soon as the wheel, the slider or a complete code changes it, also while dragging (the app
/// saves once the pointer is let go).
pub fn picker_for(ui: &mut Ui, key: &str, shown: Color32) -> Option<Color32> {
    if !is_open(ui, key) {
        return None;
    }
    ui.indent(key, |ui| color_picker(ui, key, shown)).inner
}

/// The wheel, the slider and the code field for `shown`, the colour under `key`.
fn color_picker(ui: &mut Ui, key: &str, shown: Color32) -> Option<Color32> {
    let last_id = Id::unique(LAST_POSITION_ID).with(key);
    let remembered = ui.data(|data| data.get_temp::<Hsv>(last_id));
    let mut hsv = remembered_hsv(remembered, shown);
    let before = hsv;
    colour_wheel(ui, &mut hsv);
    let slider = Slider::new(&mut hsv.value, 0.0..=1.0)
        .show_value(false)
        .text(texts::ACCENT_BRIGHTNESS.get());
    ui.add(slider);
    ui.data_mut(|data| data.insert_temp(last_id, hsv));
    let picked = (hsv != before).then(|| color_of(rgb_of(hsv)));
    let typed = hex_field(ui, key, picked.unwrap_or(shown));
    typed.or(picked)
}

fn colour_wheel(ui: &mut Ui, hsv: &mut Hsv) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(WHEEL_DIAMETER), Sense::click_and_drag());
    let enabled = ui.is_enabled();
    let value = hex(color_of(rgb_of(*hsv)));
    response.widget_info(|| WidgetInfo {
        current_text_value: Some(value.clone()),
        ..WidgetInfo::labeled(Role::ColorWell, enabled, texts::ACCENT_WHEEL.get())
    });
    let centre = rect.center();
    let radius = rect.width() / 2.0;
    if let Some(pointer) = response.interact_pointer_pos() {
        let offset = (pointer - centre) / radius;
        (hsv.hue, hsv.saturation) = wheel_pick(offset.x, offset.y);
    }
    ui.painter()
        .add(Shape::mesh(wheel_mesh(centre, radius, hsv.value)));
    let (x, y) = wheel_point(hsv.hue, hsv.saturation);
    let marker = centre + vec2(x, y) * radius;
    let painter = ui.painter();
    painter.circle_stroke(
        marker,
        MARKER_RADIUS,
        Stroke::new(MARKER_INNER_WIDTH, Color32::WHITE),
    );
    painter.circle_stroke(
        marker,
        MARKER_RADIUS + MARKER_INNER_WIDTH,
        Stroke::new(MARKER_OUTER_WIDTH, Color32::BLACK),
    );
    response
}

/// Rings of quads with vertex colours: saturation grows with the ring, hue with the angle.
fn wheel_mesh(centre: Pos2, radius: f32, value: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let point = |ring: usize, segment: usize| {
        let saturation = ring as f32 / WHEEL_RINGS as f32;
        let hue = segment as f32 * FULL_TURN / WHEEL_SEGMENTS as f32;
        let (x, y) = wheel_point(hue, saturation);
        let colour = color_of(rgb_of(Hsv {
            hue,
            saturation,
            value,
        }));
        (centre + vec2(x, y) * radius, colour)
    };
    for ring in 0..WHEEL_RINGS {
        for segment in 0..WHEEL_SEGMENTS {
            let first = mesh.vertices.len() as u32;
            for (corner_ring, corner_segment) in [
                (ring, segment),
                (ring + 1, segment),
                (ring + 1, segment + 1),
                (ring, segment + 1),
            ] {
                let (position, colour) = point(corner_ring, corner_segment);
                mesh.colored_vertex(position, colour);
            }
            mesh.add_triangle(first, first + 1, first + 2);
            mesh.add_triangle(first, first + 2, first + 3);
        }
    }
    mesh
}

/// The code being typed stays in the field while it has focus; without focus it shows `shown`.
/// An incomplete or wrong code gets a red frame and chooses nothing.
fn hex_field(ui: &mut Ui, key: &str, shown: Color32) -> Option<Color32> {
    let id = Id::unique(HEX_TYPED_ID).with(key);
    let mut text = ui
        .data(|data| data.get_temp::<String>(id))
        .unwrap_or_else(|| hex(shown));
    let response = ui
        .horizontal(|ui| {
            let label = ui.label(texts::HEX_CODE.get());
            let edit = text_field(&mut text).desired_width(HEX_FIELD_WIDTH);
            ui.add(edit).labelled_by(label.id)
        })
        .inner;
    let parsed = typed_hex(&text);
    if parsed.is_none() {
        let error = ui.visuals().error_fg_color;
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::ZERO,
            Stroke::new(HEX_ERROR_WIDTH, error),
            StrokeKind::Outside,
        );
    }
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, text));
    } else {
        ui.data_mut(|data| data.remove_temp::<String>(id));
    }
    let typed_new = response.changed() && parsed != Some(shown);
    parsed.filter(|_| typed_new)
}

/// `#rrggbb` or `rrggbb`, any case, spaces around ignored: as codes are copied from elsewhere.
fn typed_hex(text: &str) -> Option<Color32> {
    let text = text.trim();
    let digits = text.strip_prefix(HEX_PREFIX).unwrap_or(text);
    parse_hex(&format!("{HEX_PREFIX}{digits}"))
}

/// The wheel's last position while its colour is still the one shown; otherwise the shown
/// colour's.
fn remembered_hsv(remembered: Option<Hsv>, shown: Color32) -> Hsv {
    match remembered {
        Some(hsv) if color_of(rgb_of(hsv)) == shown => hsv,
        _ => hsv_of([shown.r(), shown.g(), shown.b()]),
    }
}

fn color_of([red, green, blue]: [u8; 3]) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: Hsv = Hsv {
        hue: 200.0,
        saturation: 0.5,
        value: 0.0,
    };

    #[test]
    fn brightness_zero_keeps_hue_and_saturation() {
        assert_eq!(remembered_hsv(Some(DARK), Color32::BLACK), DARK);
    }

    #[test]
    fn another_shown_colour_wins_over_the_remembered_one() {
        let red = Color32::from_rgb(255, 0, 0);
        assert_eq!(remembered_hsv(Some(DARK), red), hsv_of([255, 0, 0]));
    }

    #[test]
    fn a_copied_code_is_read_without_its_hash_and_spaces() {
        let colour = Some(Color32::from_rgb(0xa3, 0xa0, 0xd8));
        for text in ["#A3A0D8", "a3a0d8", " #a3a0d8 "] {
            assert_eq!(typed_hex(text), colour, "{text}");
        }
        for text in ["#a3a0d", "zzzzzz", "#a3a0d8ff", "", "##a3a0d8"] {
            assert_eq!(typed_hex(text), None, "{text}");
        }
    }
}
