//! One speaker as a channel strip, in either design (what only the plain one draws is in
//! `plain_strip`): name (opens the device panel), status LEDs, the elements of its
//! layout (its model's, or the speaker's own) above and below the level fader with meters, readout
//! and response time, and the last message. The strip only reports gestures; `writes` decides what
//! becomes a command.

use eframe::egui::{
    self, vec2, Align, Button, Color32, ComboBox, CornerRadius, CursorIcon, DragAndDrop, Label,
    Layout, PointerButton, Rect, Response, RichText, Role, Sense, TextWrapMode, Ui, UiBuilder,
    Vec2, WidgetInfo, WidgetText,
};
use neumann_control_core::catalog::{Catalog, Entry, Kind};
use neumann_control_core::settings::{Design, DeskSettings, StripElement};
use neumann_control_core::speaker::Command;
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;
use time::OffsetDateTime;

use super::fader::{self, Orientation, Scale, FADER_HEIGHT};
use super::fader_line;
use super::group_strip;
use super::knob;
use super::layout_menu::{self, Offer};
use super::meters::{self, CountedClips, MeterLook, Meters};
use super::named_region;
use super::plain_strip;
use super::strip_drop::{self, DragItem, Dragged, Geometry, Slot};
use super::switches::{self, Look};
use crate::clip_log::MeterSide;
use crate::display::{shown_value, shown_word};
use crate::eq::has_eq;
use crate::fader::{output_level_range, WHEEL_STEP_DB};
use crate::gesture::on_grid;
use crate::input_source::input_source;
use crate::meter::MeterState;
use crate::paths;
use crate::state::{SpeakerState, Status};
use crate::state_history::clock_at;
use crate::status_leds::{self, status_leds, ConnectionLed};
use crate::strip_layout::{self, Area, LayoutChange, StripLayout};
use crate::texts;
use crate::ui_kit::theme::Tokens;
use crate::ui_kit::{icons, labels};
use crate::writes::{self, Intent};

pub const STRIP_WIDTH: f32 = 140.0;
/// The frame of every strip; the group strip draws the same.
pub(super) const STRIP_MARGIN: i8 = 6;
pub(super) const STRIP_RADIUS: u8 = 6;
const GRIP_ID: &str = "grip";
const GROUP_MENU_ID: &str = "strip_group_menu";
const GRIP_ROWS: usize = 3;
const GRIP_COLUMNS: usize = 2;
const GRIP_DOT_SPACING: f32 = 4.0;
const GRIP_DOT_RADIUS: f32 = 1.2;
const GRIP_WIDTH: f32 = GRIP_COLUMNS as f32 * GRIP_DOT_SPACING;
const GRIP_HEIGHT: f32 = GRIP_ROWS as f32 * GRIP_DOT_SPACING;
/// Between a chip and the grip of the next one while customising.
const GRIP_GAP: f32 = 5.0;
pub(super) const BORDER_WIDTH: f32 = 1.0;
const LED_RADIUS: f32 = 3.5;
const LED_SPACING: f32 = 6.0;
pub(super) const UNREACHABLE_OPACITY: f32 = 0.55;
const METER_GROUP_GAP: f32 = 4.0;
const CAPTION_HEIGHT: f32 = 16.0;
const LEVEL_ENTRY_ID: &str = "level_entry";
const KNOBS_PER_ROW: usize = 2;
/// Three digits: a speaker slower than that has other troubles.
const WIDEST_RESPONSE_MS: u128 = 999;
/// Between the values gathered under a plain strip's name.
const VALUE_GAP: Vec2 = Vec2::new(8.0, 2.0);
const DRAG_ID: &str = "strip_element_drag";
const GEOMETRY_ID: &str = "strip_geometry";
/// The drag and menu key of the fader with its meters, apart from every element's.
const LEVEL_KEY: &str = "level";
const LEVEL_MENU_ID: &str = "strip_level_menu";
/// How much of the card colour lies over the dragged element at its landing place.
const LANDING_COVER: f32 = 0.6;

pub struct StripResponse {
    /// The writes the user asked for that the write policy allowed.
    pub commands: Vec<Command>,
    /// The name or "Details" was clicked: the speaker's panel opens.
    pub open_panel: bool,
    /// The strip's area, where another strip can be dropped.
    pub rect: Rect,
    pub open_eq: bool,
    /// A change of the layout (the model's, or the speaker's own) from an element's context menu.
    pub layout: Option<LayoutChange>,
    /// From the name's context menu: the speaker's group in the groups window.
    pub edit_group: bool,
    /// A clip count on a meter was clicked: the clip list opens.
    pub open_clips: bool,
}

/// How one area is drawn: what it holds as stored, whether it is being edited, and what could
/// still be added (none before the speaker reported its model).
struct Arrange<'a> {
    offers: Option<&'a [Offer]>,
    editing: bool,
    area: Area,
    stored: &'a [StripElement],
    catalog: &'a Catalog,
    /// Whose layout it is (`LayoutOwner::key`); a drag lands only on strips of the same one.
    layout_key: &'a str,
    /// The dragged element at its landing place, drawn faded.
    landing: Option<&'a StripElement>,
    design: Design,
}

impl Arrange<'_> {
    /// The plain design shows the read-only values together under the name. While customising
    /// every element stands at its own place, so that it can be moved from there.
    fn gathers_values(&self) -> bool {
        self.design == Design::Plain && !self.editing
    }
}

/// What the strip's areas asked for besides writes, and where its elements were drawn.
#[derive(Default)]
struct Wishes {
    open_eq: bool,
    open_clips: bool,
    layout: Option<LayoutChange>,
    slots: Vec<Slot>,
}

/// What the strip shows besides its fixed part, and whether it is being edited.
pub struct StripView<'a> {
    pub layout: &'a StripLayout,
    pub editing: bool,
    /// Whose layout it is (`LayoutOwner::key`).
    pub layout_key: &'a str,
    /// The name of the speaker's group, if it is in one.
    pub group: Option<&'a str>,
    /// The wall clock now, for the clock time of the last clip.
    pub wall_now: OffsetDateTime,
}

/// The clips counted per channel of each meter group; empty when clips are not counted.
#[derive(Default)]
struct StripClips {
    input: Vec<CountedClips>,
    output: Vec<CountedClips>,
}

fn strip_clips(
    speaker: &SpeakerState,
    desk: &DeskSettings,
    wall_now: OffsetDateTime,
    now: f64,
) -> StripClips {
    if !desk.clip_history {
        return StripClips::default();
    }
    let counted = |side: MeterSide, channels: usize| -> Vec<CountedClips> {
        (0..channels)
            .map(|channel| {
                let clips = speaker.clips.channel(side, channel);
                let latest = clips.map(|clips| clock_at(wall_now, now, clips.latest));
                CountedClips {
                    count: clips.map_or(0, |clips| clips.count),
                    latest: latest.map_or_else(String::new, |clock| {
                        texts::clock_minutes(clock.hour, clock.minute)
                    }),
                }
            })
            .collect()
    };
    StripClips {
        input: counted(MeterSide::Input, texts::INPUT_CHANNELS.len()),
        output: counted(MeterSide::Output, texts::OUTPUT_CHANNELS.len()),
    }
}

/// How wide a strip of `product` is in the plain design, with room for the grips while customising.
pub fn plain_width(product: &str, catalog: &Catalog, editing: bool) -> f32 {
    let gutter = if editing { EDIT_GUTTER } else { 0.0 };
    plain_strip::width(product, catalog) + gutter
}

/// The strip, named after its speaker for screen readers.
pub fn show(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    desk: &DeskSettings,
    view: StripView,
    color: Option<Color32>,
    member: &str,
) -> StripResponse {
    let name = texts::strip_region(&speaker.display_name());
    named_region(ui, &name, |ui| {
        contents(ui, speaker, catalog, desk, view, color, member)
    })
}

fn contents(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    desk: &DeskSettings,
    view: StripView,
    color: Option<Color32>,
    member: &str,
) -> StripResponse {
    let StripView {
        layout,
        editing,
        layout_key,
        group,
        wall_now,
    } = view;
    let clips = strip_clips(speaker, desk, wall_now, ui.input(|input| input.time));
    let tokens = Tokens::current(ui.ctx());
    let mut commands = Vec::new();
    let mut wishes = Wishes::default();
    // While an element of this layout is dragged over the strip, it is drawn where it would land.
    let geometry_id = ui.scope_id().with(GEOMETRY_ID);
    let dragged = editing
        .then(|| DragAndDrop::payload::<Dragged>(ui.ctx()))
        .flatten()
        .filter(|dragged| dragged.layout == layout_key);
    let pointer = ui.ctx().pointer_latest_pos();
    let previous = ui.data(|data| data.get_temp::<Geometry>(geometry_id));
    let landing = match (&dragged, pointer, &previous) {
        (Some(dragged), Some(pointer), Some(previous)) if previous.strip.contains(pointer) => Some(
            strip_drop::landing_of(previous, layout, &dragged.item, pointer),
        ),
        _ => None,
    };
    let preview = landing
        .as_ref()
        .and_then(|change| strip_layout::apply(layout, change))
        .map(|stored| StripLayout {
            above: stored.above,
            below: stored.below,
        });
    let shown = preview.as_ref().unwrap_or(layout);
    let landed_item = preview
        .as_ref()
        .and(dragged.as_deref())
        .map(|dragged| &dragged.item);
    let landed = match landed_item {
        Some(DragItem::Element(element)) => Some(element),
        _ => None,
    };
    let level_landed = landed_item == Some(&DragItem::Level);
    // Only a speaker that reported its model can change that model's layout.
    let offers = speaker
        .identity
        .is_some()
        .then(|| layout_menu::offers(layout, speaker.product(), catalog));
    let offers = offers.as_deref();
    let arrange = |area: Area| Arrange {
        offers,
        editing,
        area,
        stored: match area {
            Area::Above => &shown.above,
            Area::Below => &shown.below,
        },
        catalog,
        layout_key,
        landing: landed,
        design: desk.design,
    };
    let plain = desk.design == Design::Plain;
    let strip_width = match plain {
        true => plain_strip::width(speaker.product(), catalog),
        false => STRIP_WIDTH,
    };
    let mut fader = Rect::NOTHING;
    let mut edit_group = false;
    // Framed in the strip's colour (its own, else its group's); none leaves the plain border.
    let color = color.unwrap_or(tokens.border);
    // While customising, the grips stand in a margin of their own; the content keeps its width.
    let gutter = if editing { EDIT_GUTTER } else { 0.0 };
    let frame = group_strip::framed(ui, strip_width + gutter, color, |ui| {
        with_gutter(ui, strip_width, gutter, |ui| {
            let top = ui.cursor().top();
            if speaker.status == Status::Unreachable {
                ui.multiply_opacity(UNREACHABLE_OPACITY);
            }
            let header = ui.horizontal(|ui| {
                grip(ui, member, &tokens);
                match plain {
                    true => plain_strip::title(ui, speaker, &tokens),
                    false => name(ui, speaker),
                }
            });
            if let Some(group) = group {
                edit_group = group_menu(ui, header.response.rect, group);
            }
            let open_panel = header.inner;
            if plain {
                let areas = [Area::Above, Area::Below].map(arrange);
                gathered_values(ui, speaker, desk, &areas, &mut wishes);
            } else {
                leds(ui, speaker, &tokens);
            }
            elements(
                ui,
                speaker,
                &arrange(Area::Above),
                &mut commands,
                &mut wishes,
            );
            fader_line::align(
                ui,
                top,
                joins_the_line(shown, speaker.product(), catalog, plain && !editing),
            );
            // While editing the fader is as still as the other controls.
            fader = ui
                .add_enabled_ui(!editing, |ui| {
                    wishes.open_clips |=
                        level(ui, speaker, catalog, desk, &mut commands, &tokens, &clips);
                })
                .response
                .rect;
            if offers.is_some() {
                level_unit(ui, fader, editing, level_landed, layout_key, &mut wishes);
            }
            // The plain strip has it among the values under the name.
            if desk.show_response_times && !plain {
                response_time(ui, speaker);
            }
            elements(
                ui,
                speaker,
                &arrange(Area::Below),
                &mut commands,
                &mut wishes,
            );
            if let (true, Some(offers)) = (editing, offers) {
                let applies = match desk.layouts_per_speaker {
                    true => texts::APPLIES_TO_THIS_SPEAKER.get().to_owned(),
                    false => texts::applies_to_every(speaker.product()),
                };
                edit_controls(ui, &applies, offers, &mut wishes);
            }
            if plain {
                plain_strip::problems(ui, speaker, &tokens);
                message(ui, speaker, &tokens);
                return open_panel;
            }
            message(ui, speaker, &tokens);
            let details = labels::button(ui, icons::DETAILS, texts::DETAILS.get()).clicked();
            open_panel || details
        })
    });
    if landing.is_some() && ui.input(|input| input.pointer.primary_released()) {
        wishes.layout = landing;
        DragAndDrop::clear_payload(ui.ctx());
    }
    if editing {
        let geometry = Geometry {
            slots: wishes.slots,
            fader,
            strip: frame.response.rect,
        };
        ui.data_mut(|data| data.insert_temp(geometry_id, geometry));
    }
    StripResponse {
        commands,
        open_panel: frame.inner,
        rect: frame.response.rect,
        open_eq: wishes.open_eq,
        layout: wishes.layout,
        edit_group,
        open_clips: wishes.open_clips,
    }
}

/// A member strip's context menu on its name: its group in the groups window, which the group
/// strip opens too, also while the group has none.
fn group_menu(ui: &Ui, rect: Rect, group: &str) -> bool {
    let id = ui.scope_id().with(GROUP_MENU_ID);
    let mut edit = false;
    layout_menu::popup(ui, id, layout_menu::right_clicked(ui, rect), |ui| {
        edit = ui.button(texts::edit_group(group)).clicked();
    });
    edit
}

/// The handle a strip is dragged by to another place on the desk; the payload is the speaker's
/// identity in the saved order.
fn grip(ui: &mut Ui, member: &str, tokens: &Tokens) {
    let id = ui.scope_id().with(GRIP_ID);
    let response = ui
        .dnd_drag_source(id, member.to_owned(), |ui| {
            let size = vec2(GRIP_WIDTH, GRIP_HEIGHT);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            paint_dots(ui, rect, tokens);
        })
        .response;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, texts::MOVE_STRIP));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
}

/// The six dots of a grip in `rect`.
fn paint_dots(ui: &Ui, rect: Rect, tokens: &Tokens) {
    for row in 0..GRIP_ROWS {
        for column in 0..GRIP_COLUMNS {
            let center = rect.left_top()
                + vec2(
                    GRIP_DOT_SPACING * (column as f32 + 0.5),
                    GRIP_DOT_SPACING * (row as f32 + 0.5),
                );
            ui.painter()
                .circle_filled(center, GRIP_DOT_RADIUS, tokens.text_dim);
        }
    }
}

/// True when clicked: the name opens the speaker's panel.
pub(super) fn name(ui: &mut Ui, speaker: &SpeakerState) -> bool {
    let text = RichText::new(speaker.display_name()).strong();
    ui.add(Button::new(text).frame(false).truncate()).clicked()
}

pub(super) fn leds(ui: &mut Ui, speaker: &SpeakerState, tokens: &Tokens) {
    let state = status_leds(speaker);
    let connection = match state.connection {
        ConnectionLed::Connected => tokens.connected,
        ConnectionLed::Connecting => tokens.connecting,
        ConnectionLed::Off => tokens.unreachable,
    };
    let lit = |on: bool, color: Color32| if on { color } else { tokens.clip_off };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = LED_SPACING;
        led(ui, connection, texts::LED_CONNECTION.get());
        led(ui, lit(state.clip, tokens.danger), texts::LED_CLIP.get());
        led(
            ui,
            lit(state.warning, tokens.connecting),
            texts::LED_WARNING.get(),
        );
        led(ui, lit(state.local, tokens.accent), texts::LED_LOCAL.get());
    });
}

fn led(ui: &mut Ui, color: Color32, text: &str) {
    let size = Vec2::splat(2.0 * LED_RADIUS);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().circle_filled(rect.center(), LED_RADIUS, color);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    response.on_hover_text(text);
}

/// One area of the layout. Neighbours of one kind share a row: knobs two by two, buttons
/// wrapped; a select or a display takes the whole width. Paths the speaker lacks are skipped.
fn elements(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    arrange: &Arrange,
    commands: &mut Vec<Command>,
    wishes: &mut Wishes,
) {
    let catalog = arrange.catalog;
    let mut open_eq = false;
    let gathered = |drawn: &Drawn| arrange.gathers_values() && drawn.row() == Row::Display;
    let drawn: Vec<Drawn> = drawn_of(speaker, arrange)
        .into_iter()
        .filter(|drawn| !gathered(drawn))
        .collect();
    let row_of = |drawn: &Drawn| match (arrange.design, drawn) {
        (Design::Plain, Drawn::Eq) => Row::Curve,
        _ => drawn.row(),
    };
    for run in drawn.chunk_by(|left, right| row_of(left) == row_of(right)) {
        match row_of(&run[0]) {
            Row::Curve => {
                element_cell(ui, StripElement::Eq, arrange, wishes, |ui| {
                    let eq = plain_strip::eq_button(ui, speaker, catalog, !arrange.editing);
                    open_eq |= eq.clicked();
                });
            }
            Row::Knobs => knob_rows(ui, speaker, arrange, run, commands, wishes),
            Row::Buttons => button_row(ui, speaker, arrange, run, commands, wishes),
            Row::Select | Row::Display => {
                for drawn in run {
                    element_cell(ui, drawn.element(), arrange, wishes, |ui| {
                        match drawn.entry() {
                            Some(entry) if entry.kind == Kind::Select => {
                                let captioned = arrange.design == Design::Classic;
                                select(ui, speaker, catalog, entry, captioned, commands);
                            }
                            Some(entry) => display(ui, speaker, entry),
                            None => {}
                        }
                    });
                }
            }
        }
    }
    wishes.open_eq |= open_eq;
}

/// What the speaker has of the area's stored elements.
fn drawn_of<'a>(speaker: &SpeakerState, arrange: &Arrange<'a>) -> Vec<Drawn<'a>> {
    let catalog = arrange.catalog;
    let entries = catalog.entries_for(speaker.product());
    arrange
        .stored
        .iter()
        .filter_map(|element| match element {
            StripElement::Eq => has_eq(catalog, speaker).then_some(Drawn::Eq),
            StripElement::Path(path) => entries
                .iter()
                .copied()
                .find(|entry| entry.path == *path)
                .filter(|_| !speaker.absent.contains(path))
                .map(Drawn::Entry),
        })
        .collect()
}

/// The read-only values of both areas and the response time, together under the plain strip's
/// name; each keeps its context menu.
fn gathered_values(
    ui: &mut Ui,
    speaker: &SpeakerState,
    desk: &DeskSettings,
    areas: &[Arrange],
    wishes: &mut Wishes,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = VALUE_GAP;
        for arrange in areas.iter().filter(|arrange| arrange.gathers_values()) {
            for entry in drawn_of(speaker, arrange).iter().filter_map(|drawn| {
                let shown = drawn.row() == Row::Display;
                drawn.entry().filter(|_| shown)
            }) {
                let element = StripElement::Path(entry.path.clone());
                inline_cell(ui, element, arrange, wishes, |ui, _| {
                    gathered_value(ui, speaker, entry)
                });
            }
        }
        if desk.show_response_times {
            steady_response_time(ui, speaker);
        }
    });
}

/// The response time in a place of its own width, also while there is none: its digits come and go
/// with every answer, and in a line that wraps they would move every fader of the desk.
fn steady_response_time(ui: &mut Ui, speaker: &SpeakerState) {
    let text = speaker
        .response_time
        .map(|time| texts::response_time(time.as_millis()))
        .unwrap_or_default();
    let widest = small_size(ui, &texts::response_time(WIDEST_RESPONSE_MS));
    let (place, _) = ui.allocate_exact_size(widest, Sense::hover());
    let label = Label::new(RichText::new(text).small().weak()).extend();
    let within = UiBuilder::new()
        .max_rect(place)
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(within, |ui| ui.add(label));
}

/// How large `text` is in the strips' small letters, on one line.
fn small_size(ui: &Ui, text: &str) -> Vec2 {
    let font = small_font(ui);
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
        .size()
}

/// A value without its name where it speaks for itself ("Analog", "50 °C"); the name is in the
/// tooltip and read out.
fn gathered_value(ui: &mut Ui, speaker: &SpeakerState, entry: &Entry) -> Response {
    let label = entry.label(texts::language());
    let value = displayed(speaker, entry);
    let named = format!("{label} {value}");
    let speaks_for_itself = [paths::CURRENT_INPUT, paths::TEMPERATURE]
        .into_iter()
        .any(|path| entry.path == paths::path(path));
    let shown = match speaks_for_itself {
        true => value,
        false => named.clone(),
    };
    // Wider than the strip, it would widen it and push the others aside.
    let room = ui.max_rect().width();
    let size = small_size(ui, &shown);
    let label = Label::new(RichText::new(shown).small().weak()).sense(Sense::hover());
    let response = match size.x > room {
        true => ui.add_sized(vec2(room, size.y), label.truncate()),
        false => ui.add(label.extend()),
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &named));
    response.on_hover_text(named)
}

/// Draws one element with its context menu (which also hides it). While editing it is a still
/// control, dragged as a whole with the primary button.
fn element_cell(
    ui: &mut Ui,
    element: StripElement,
    arrange: &Arrange,
    wishes: &mut Wishes,
    draw: impl FnOnce(&mut Ui),
) {
    let Some(offers) = arrange.offers else {
        ui.add_enabled_ui(!arrange.editing, draw);
        return;
    };
    let rect = match arrange.editing {
        false => ui.scope(draw).response.rect,
        true => {
            let rect = ui.scope(|ui| ui.add_enabled_ui(false, draw)).response.rect;
            arrange_while_editing(ui, rect, &element, arrange, wishes);
            rect
        }
    };
    element_menu(ui, rect, &element, offers, wishes);
}

/// Like `element_cell` for a button in a wrapped row. It gets no child area of its own: one would
/// only get the rest of the line and wrap the button's text instead of the row. `draw` is told
/// whether the button may be used and returns its response.
fn inline_cell(
    ui: &mut Ui,
    element: StripElement,
    arrange: &Arrange,
    wishes: &mut Wishes,
    draw: impl FnOnce(&mut Ui, bool) -> Response,
) {
    let response = draw(ui, !arrange.editing);
    let Some(offers) = arrange.offers else {
        return;
    };
    if arrange.editing {
        arrange_while_editing(ui, response.rect, &element, arrange, wishes);
    }
    element_menu(ui, response.rect, &element, offers, wishes);
}

fn element_menu(
    ui: &mut Ui,
    rect: Rect,
    element: &StripElement,
    offers: &[Offer],
    wishes: &mut Wishes,
) {
    if let Some(change) = layout_menu::element_menu(ui, rect, element, offers) {
        wishes.layout = Some(change);
    }
}

/// While editing: notes where the element is (for the next frame's landing), fades it when it
/// is the dragged one shown at its landing place, and lets it be dragged.
fn arrange_while_editing(
    ui: &mut Ui,
    rect: Rect,
    element: &StripElement,
    arrange: &Arrange,
    wishes: &mut Wishes,
) {
    wishes.slots.push(Slot {
        area: arrange.area,
        element: element.clone(),
        rect,
    });
    if arrange.landing == Some(element) {
        let cover = Tokens::current(ui.ctx()).card.gamma_multiply(LANDING_COVER);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(STRIP_RADIUS), cover);
    }
    grip_beside(ui, rect);
    let item = DragItem::Element(element.clone());
    drag_handle(
        ui,
        rect,
        item,
        &layout_menu::menu_key(element),
        arrange.layout_key,
    );
}

/// Whether the strip's fader stands on the desk's common line: not when it was moved up, with
/// fewer elements drawn above it than its model's default. `gathered`: the values are not drawn
/// there but under the name.
fn joins_the_line(shown: &StripLayout, product: &str, catalog: &Catalog, gathered: bool) -> bool {
    let entries = catalog.entries_for(product);
    let is_value = |element: &StripElement| match element {
        StripElement::Eq => false,
        StripElement::Path(path) => entries
            .iter()
            .any(|entry| entry.path == *path && Drawn::Entry(entry).row() == Row::Display),
    };
    let drawn = |layout: &StripLayout| {
        let above = layout.above.iter();
        above
            .filter(|element| !(gathered && is_value(element)))
            .count()
    };
    drawn(shown) >= drawn(&strip_layout::resolve(None, product, catalog))
}

/// The fader with its meters as one unit: its menu moves it up or down past one element; while
/// editing it shows a grip, is dragged as a whole, and is faded where it would land.
fn level_unit(
    ui: &mut Ui,
    rect: Rect,
    editing: bool,
    landed: bool,
    layout_key: &str,
    wishes: &mut Wishes,
) {
    if editing {
        if landed {
            let cover = Tokens::current(ui.ctx()).card.gamma_multiply(LANDING_COVER);
            ui.painter()
                .rect_filled(rect, CornerRadius::same(STRIP_RADIUS), cover);
        }
        grip_beside(ui, rect);
        drag_handle(ui, rect, DragItem::Level, LEVEL_KEY, layout_key);
    }
    let id = ui.scope_id().with(LEVEL_MENU_ID);
    layout_menu::popup(ui, id, layout_menu::right_clicked(ui, rect), |ui| {
        if ui.button(texts::MOVE_UP).clicked() {
            wishes.layout = Some(LayoutChange::LevelUp);
        }
        if ui.button(texts::MOVE_DOWN).clicked() {
            wishes.layout = Some(LayoutChange::LevelDown);
        }
    });
}

/// Lies over a still element while editing. Only the primary button drags: the secondary one
/// opens the element's menu, and egui would start a drag for it as well.
fn drag_handle(ui: &mut Ui, rect: Rect, item: DragItem, key: &str, layout_key: &str) {
    let drag_id = ui.scope_id().with((DRAG_ID, key));
    let handle = ui.interact(rect, drag_id, Sense::drag());
    if handle.drag_started_by(PointerButton::Primary) {
        let dragged = Dragged {
            layout: layout_key.to_owned(),
            item,
        };
        DragAndDrop::set_payload(ui.ctx(), dragged);
    }
    if handle.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
}

/// Under the strip while editing: whose layout it is (`applies`), "+ Add" and "Default".
fn edit_controls(ui: &mut Ui, applies: &str, offers: &[Offer], wishes: &mut Wishes) {
    ui.label(RichText::new(applies).small().weak());
    ui.horizontal_wrapped(|ui| {
        let chosen =
            layout_menu::chosen_offer(ui, texts::ADD_ELEMENT, offers, |offer| &offer.label);
        if let Some(offer) = chosen {
            wishes.layout = Some(LayoutChange::Add(offer.element.clone(), Area::Below));
        }
        if ui.button(texts::DEFAULT_LAYOUT).clicked() {
            wishes.layout = Some(LayoutChange::Reset);
        }
    });
}

#[derive(Clone, Copy)]
enum Drawn<'a> {
    Entry(&'a Entry),
    Eq,
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    Knobs,
    Buttons,
    Select,
    Display,
    /// The plain design's EQ button with the curve.
    Curve,
}

impl<'a> Drawn<'a> {
    fn entry(&self) -> Option<&'a Entry> {
        match self {
            Drawn::Entry(entry) => Some(entry),
            Drawn::Eq => None,
        }
    }

    fn element(&self) -> StripElement {
        match self {
            Drawn::Entry(entry) => StripElement::Path(entry.path.clone()),
            Drawn::Eq => StripElement::Eq,
        }
    }

    fn row(&self) -> Row {
        let Some(entry) = self.entry() else {
            return Row::Buttons;
        };
        match entry.kind {
            Kind::Number => Row::Knobs,
            Kind::Switch => Row::Buttons,
            Kind::Select => Row::Select,
            _ => Row::Display,
        }
    }
}

fn knob_rows(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    arrange: &Arrange,
    run: &[Drawn],
    commands: &mut Vec<Command>,
    wishes: &mut Wishes,
) {
    let catalog = arrange.catalog;
    for pair in run.chunks(KNOBS_PER_ROW) {
        ui.columns(KNOBS_PER_ROW, |columns| {
            for (column, entry) in columns.iter_mut().zip(pair.iter().filter_map(Drawn::entry)) {
                let element = StripElement::Path(entry.path.clone());
                element_cell(column, element, arrange, wishes, |ui| {
                    // Named as in the device panel, so one setting has one name.
                    let label = entry.label(texts::language());
                    let sent = knob::for_entry(
                        ui,
                        speaker,
                        catalog,
                        entry,
                        label,
                        true,
                        knob::KNOB_DIAMETER,
                    );
                    commands.extend(sent);
                });
            }
        });
    }
}

fn button_row(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    arrange: &Arrange,
    run: &[Drawn],
    commands: &mut Vec<Command>,
    wishes: &mut Wishes,
) {
    let catalog = arrange.catalog;
    let mut open_eq = false;
    let in_bar = |drawn: &&Drawn| matches!(drawn, Drawn::Entry(entry) if is_mute(&entry.path));
    // While editing, the row keeps the layout's order, so a dragged element lands where it shows.
    let (mut bar, chips): (Vec<&Drawn>, Vec<&Drawn>) = match arrange.editing {
        true => (Vec::new(), run.iter().collect()),
        false => run.iter().partition(in_bar),
    };
    // The wide first segment is the mute of all outputs, the letters follow it.
    bar.sort_by_key(|drawn| drawn.entry().and_then(|entry| mute_rank(&entry.path)));
    if !bar.is_empty() {
        let widths = switches::bar_widths(ui.available_width(), bar.len());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = switches::BAR_GAP;
            for (place, (drawn, width)) in bar.iter().zip(widths).enumerate() {
                let Drawn::Entry(entry) = drawn else {
                    continue;
                };
                let name = button_text(entry);
                let letter = (place > 0).then(|| bar_letter(entry));
                let look = Look::Bar(width);
                inline_cell(ui, drawn.element(), arrange, wishes, |ui, usable| {
                    let path = entry.path.clone();
                    switch(
                        ui, speaker, catalog, commands, path, name, letter, usable, look,
                    )
                });
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        // Inside the row only: set on the strip, it kept the text below from wrapping.
        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        ui.spacing_mut().item_spacing = switches::CHIP_GAP;
        // While customising each chip's grip stands in the gap before it.
        if arrange.editing {
            ui.spacing_mut().item_spacing.x += GRIP_WIDTH + GRIP_GAP;
        }
        for drawn in chips {
            inline_cell(
                ui,
                drawn.element(),
                arrange,
                wishes,
                |ui, usable| match drawn {
                    Drawn::Eq => {
                        let eq = switches::chip_action(ui, icons::EQ, texts::EQ.get(), usable);
                        open_eq |= eq.clicked();
                        eq
                    }
                    Drawn::Entry(entry) => {
                        let name = button_text(entry);
                        let path = entry.path.clone();
                        let look = match arrange.design {
                            Design::Classic => Look::Chip,
                            Design::Plain => Look::QuietChip,
                        };
                        switch(
                            ui, speaker, catalog, commands, path, name, None, usable, look,
                        )
                    }
                },
            );
        }
    });
    wishes.open_eq |= open_eq;
}

/// The KH 750's output mutes beside the wide one in the bar.
fn bar_letter(entry: &Entry) -> &'static str {
    if entry.path == paths::path(paths::MUTE_OUTPUT_B) {
        texts::OUTPUT_B_LETTER.get()
    } else {
        texts::OUTPUT_A_LETTER.get()
    }
}

/// The name from the panel, but some keep a short one of the strip's: identify to fit beside
/// mute, and the KH 750's three mutes, which the panel tells apart by their headings only.
pub(super) fn button_text(entry: &Entry) -> &str {
    let short = [
        (paths::IDENTIFY, texts::IDENTIFY),
        (paths::MUTE_OUTPUT_A, texts::MUTE_OUTPUT_A),
        (paths::MUTE_OUTPUT_B, texts::MUTE_OUTPUT_B),
    ];
    short
        .into_iter()
        .find(|(path, _)| entry.path == paths::path(path))
        .map_or_else(|| entry.label(texts::language()), |(_, text)| text.get())
}

fn select(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    entry: &Entry,
    captioned: bool,
    commands: &mut Vec<Command>,
) {
    let current = speaker
        .latest(&entry.path)
        .and_then(Value::as_str)
        .map(str::to_owned);
    let enabled = current.is_some() && writes::can_write(speaker, catalog, &entry.path);
    let current = current.unwrap_or_default();
    let label = entry.label(texts::language());
    let caption = captioned.then(|| ui.label(RichText::new(label).small()));
    let mut chosen = None;
    ui.add_enabled_ui(enabled, |ui| {
        let response = ComboBox::from_id_salt(entry.path.to_string())
            .selected_text(shown_word(entry, &current))
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for option in &entry.options {
                    let selected = *option == current;
                    let shown = shown_word(entry, option);
                    if ui.selectable_label(selected, shown).clicked() && !selected {
                        chosen = Some(option.clone());
                    }
                }
            })
            .response;
        match caption {
            Some(caption) => response.labelled_by(caption.id),
            None => response.accessible_name(label).on_hover_text(label),
        };
    });
    if let Some(option) = chosen {
        let now = ui.input(|input| input.time);
        let intent = Intent::Write {
            path: entry.path.clone(),
            value: Value::String(option),
        };
        commands.extend(speaker.request(intent, catalog, now));
    }
}

fn displayed(speaker: &SpeakerState, entry: &Entry) -> String {
    speaker
        .values
        .get(&entry.path)
        .map(|value| shown_value(entry, value))
        .unwrap_or_default()
}

fn display(ui: &mut Ui, speaker: &SpeakerState, entry: &Entry) {
    let shown = displayed(speaker, entry);
    ui.horizontal_wrapped(|ui| {
        ui.weak(RichText::new(entry.label(texts::language())).small());
        ui.weak(RichText::new(shown).small());
    });
}

fn level(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    desk: &DeskSettings,
    commands: &mut Vec<Command>,
    tokens: &Tokens,
    clips: &StripClips,
) -> bool {
    let path = paths::path(paths::OUTPUT_LEVEL);
    let device = speaker.latest(&path).and_then(Value::as_f64);
    let unit = paths::catalog_entry(catalog, &path)
        .and_then(|entry| entry.unit.clone())
        .unwrap_or_default();
    let plain = desk.design == Design::Plain;
    let look = match plain {
        true => plain_strip::meter_look(speaker.product(), catalog),
        false => meters::SEGMENTS,
    };
    // Top-aligned: the meter groups are taller than the fader (names, caption) and a centred
    // row would shift them against it and against each other.
    let ((shown, under), clip_clicked) = ui
        .with_layout(Layout::left_to_right(Align::Min), |ui| {
            let range = output_level_range();
            let highest = *range.end();
            let scale = Scale {
                range,
                unit: &unit,
                orientation: Orientation::Vertical,
            };
            let column = ui.vertical(|ui| {
                let shown = fader::show(ui, speaker, catalog, commands, device, scale);
                let value = device.map(|_| shown);
                let under =
                    (!plain).then(|| fader::value_under(ui, value, highest, &unit, Sense::click()));
                (shown, under)
            });
            let clip_clicked = meters(ui, speaker, desk, look, tokens, clips);
            (column.inner, clip_clicked)
        })
        .inner;
    let response = under
        .unwrap_or_else(|| fader::large_value(ui, device.map(|_| shown), &unit, Sense::click()));
    let response = response.on_hover_text(texts::CONTROL_HINT);
    let entry_id = response.id.with(LEVEL_ENTRY_ID);
    let open_now = response.double_clicked() && device.is_some();
    let label = texts::LEVEL.get();
    if let Some(level) = knob::value_entry(ui, entry_id, open_now, shown, None, label) {
        // Outside the range the typed value stays as typed, so the write policy refuses it
        // instead of the grid pulling it in ("120,2" is not 120).
        let level = if output_level_range().contains(&level) {
            on_grid(level, WHEEL_STEP_DB)
        } else {
            level
        };
        let now = ui.input(|input| input.time);
        commands.extend(speaker.request(Intent::Level(level), catalog, now));
    }
    clip_clicked
}

/// Input meters, then the output meters of models that report them (KH 750), set apart.
/// True when a clip count was clicked.
fn meters(
    ui: &mut Ui,
    speaker: &SpeakerState,
    desk: &DeskSettings,
    look: MeterLook,
    tokens: &Tokens,
    clips: &StripClips,
) -> bool {
    let source = input_source(speaker);
    let caption = source.map_or(texts::METER_INPUT_SHORT, |source| source.caption);
    let played = source.map(|source| source.played).unwrap_or_default();
    let played: &[bool] = if source.is_some() { &played } else { &[] };
    let floor = desk.meter_floor.db();
    // Before its first reading a speaker has no meters; empty ones keep the strip's shape.
    let unread;
    let input_levels: &[MeterState] = if speaker.input_meters.is_empty() {
        unread = vec![MeterState::default(); texts::INPUT_CHANNELS.len()];
        &unread
    } else {
        &speaker.input_meters
    };
    let input = MeterGroup {
        with_scale: true,
        caption: caption.get(),
        meters: Meters {
            look,
            name: texts::INPUT_METERS.get(),
            channels: texts::INPUT_CHANNELS,
            levels: input_levels,
            clips: status_leds::reported(speaker, paths::INPUT_CLIP),
            played,
            counted: &clips.input,
        },
    };
    let input_clicked = meter_group(ui, &input, floor, tokens);
    if speaker.output_meters.is_empty() {
        return input_clicked;
    }
    ui.add_space(METER_GROUP_GAP);
    let output = MeterGroup {
        with_scale: false,
        caption: texts::METER_OUTPUT_SHORT.get(),
        meters: Meters {
            look,
            name: texts::OUTPUT_METERS.get(),
            channels: texts::OUTPUT_CHANNELS,
            levels: &speaker.output_meters,
            clips: status_leds::reported(speaker, paths::OUTPUT_CLIP),
            played: &[],
            counted: &clips.output,
        },
    };
    let output_clicked = meter_group(ui, &output, floor, tokens);
    input_clicked || output_clicked
}

struct MeterGroup<'a> {
    /// The first group carries the dB marks; the others share its heights.
    with_scale: bool,
    /// Under the meters, so input and output can be told apart at a glance.
    caption: &'a str,
    meters: Meters<'a>,
}

/// True when a clip count was clicked.
fn meter_group(ui: &mut Ui, group: &MeterGroup, floor: f64, tokens: &Tokens) -> bool {
    ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.x = group.meters.look.gap;
        if group.with_scale {
            meters::scale(ui, FADER_HEIGHT, floor, tokens);
        }
        // The caption belongs to the meters, not to the scale beside them.
        ui.vertical(|ui| {
            let shown = ui
                .horizontal(|ui| meters::show(ui, &group.meters, FADER_HEIGHT, floor, tokens))
                .inner;
            let meters = shown.covered;
            // Centred on the meters but never wrapped: "Analog" is wider than two meters.
            let caption = RichText::new(group.caption).small().weak();
            let width = ui
                .painter()
                .layout_no_wrap(caption.text().to_owned(), small_font(ui), tokens.text_dim)
                .size()
                .x;
            let size = vec2(meters.width(), CAPTION_HEIGHT);
            let (reserved, _) = ui.allocate_exact_size(size, Sense::hover());
            let row = Rect::from_center_size(
                egui::pos2(meters.center().x, reserved.center().y),
                vec2(width.max(meters.width()), CAPTION_HEIGHT),
            );
            ui.put(row, Label::new(caption).extend());
            shown.clip_clicked
        })
        .inner
    })
    .inner
}

fn response_time(ui: &mut Ui, speaker: &SpeakerState) {
    let text = speaker
        .response_time
        .map(|time| texts::response_time(time.as_millis()))
        .unwrap_or_default();
    ui.add(Label::new(RichText::new(text).small().weak().monospace()));
}

/// A button showing a switch value of the speaker; a click asks for the opposite.
pub(super) fn toggle(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    commands: &mut Vec<Command>,
    path: SscPath,
    text: &str,
    usable: bool,
) -> Response {
    switch(
        ui,
        speaker,
        catalog,
        commands,
        path,
        text,
        None,
        usable,
        Look::Plain,
    )
}

/// A switch of the speaker in `look`, named `name` and showing it with its symbol as the labels
/// setting says, or `letter` alone (the bar's "A"); a click asks for the opposite.
#[allow(clippy::too_many_arguments)]
fn switch(
    ui: &mut Ui,
    speaker: &mut SpeakerState,
    catalog: &Catalog,
    commands: &mut Vec<Command>,
    path: SscPath,
    name: &str,
    letter: Option<&str>,
    usable: bool,
    look: Look,
) -> Response {
    let current = speaker.values.get(&path).and_then(Value::as_bool);
    let enabled = usable && current.is_some() && writes::can_write(speaker, catalog, &path);
    let on = current.unwrap_or(false);
    let size = match look {
        Look::Chip | Look::QuietChip => switches::CHIP_TEXT_SIZE,
        Look::Plain | Look::Bar(_) => labels::body_size(ui),
    };
    let (shown, hidden) = match (letter, symbol_of(&path)) {
        (Some(letter), _) => (WidgetText::from(letter), false),
        (None, Some(symbol)) => labels::shown(symbol, name, size, None),
        (None, None) => (WidgetText::from(name), false),
    };
    let mute = is_mute(&path);
    let response = switches::button(ui, shown, name, hidden, on, mute, enabled, look);
    if response.clicked() {
        let now = ui.input(|input| input.time);
        commands.extend(speaker.request(Intent::Toggle(path), catalog, now));
    }
    response
}

/// The symbol of a switch, where there is one; the others keep their word in every labels
/// setting.
pub(super) fn symbol_of(path: &SscPath) -> Option<char> {
    if is_mute(path) {
        return Some(icons::MUTE);
    }
    [
        (paths::IDENTIFY, icons::IDENTIFY),
        (paths::STANDBY_ENABLED, icons::STANDBY),
    ]
    .into_iter()
    .find(|(switch, _)| *path == paths::path(switch))
    .map(|(_, symbol)| symbol)
}

/// One of the speaker's mutes: all outputs, or the KH 750's A and B.
pub(super) fn is_mute(path: &SscPath) -> bool {
    mute_rank(path).is_some()
}

/// Where a mute stands in the bar: all outputs first, then A and B.
fn mute_rank(path: &SscPath) -> Option<usize> {
    [paths::MUTE, paths::MUTE_OUTPUT_A, paths::MUTE_OUTPUT_B]
        .into_iter()
        .position(|mute| *path == paths::path(mute))
}

fn message(ui: &mut Ui, speaker: &SpeakerState, tokens: &Tokens) {
    if let Some(message) = &speaker.message {
        let text = texts::describe_message(message);
        ui.add(Label::new(RichText::new(text).small().color(tokens.danger)).wrap());
    }
}

fn small_font(ui: &Ui) -> egui::FontId {
    egui::TextStyle::Small.resolve(ui.style())
}

/// Room left of the strip's content while customising, for the grips of its elements.
const EDIT_GUTTER: f32 = 10.0;
/// From an element's left edge to the middle of its grip.
const GRIP_OFFSET: f32 = GRIP_WIDTH / 2.0 + 3.0;
/// A grip stands at the middle of its element, but no lower than this below its top.
const GRIP_MAX_DROP: f32 = 10.0;

/// The six dots that mark an element as draggable while customising, left of it in the margin
/// or the gap before it: the elements are still, and nothing else showed that they move.
fn grip_beside(ui: &Ui, rect: Rect) {
    let tokens = Tokens::current(ui.ctx());
    let center = egui::pos2(
        rect.left() - GRIP_OFFSET,
        rect.center().y.min(rect.top() + GRIP_MAX_DROP),
    );
    paint_dots(
        ui,
        Rect::from_center_size(center, vec2(GRIP_WIDTH, GRIP_HEIGHT)),
        &tokens,
    );
}

/// Draws the strip's content `gutter` to the right, at the usual width of a strip `strip_width`
/// wide.
fn with_gutter<R>(
    ui: &mut Ui,
    strip_width: f32,
    gutter: f32,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    if gutter == 0.0 {
        return contents(ui);
    }
    let width = strip_width - 2.0 * (f32::from(STRIP_MARGIN) + BORDER_WIDTH);
    ui.horizontal_top(|ui| {
        ui.add_space(gutter);
        ui.vertical(|ui| {
            ui.set_width(width);
            contents(ui)
        })
        .inner
    })
    .inner
}
