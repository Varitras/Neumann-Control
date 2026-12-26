//! The strip of a group (name, link buttons, group fader, mute) and the master strip at the end
//! of the desk. Both only report gestures; the app turns them into one write per speaker.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Button, Color32, CornerRadius, Rect, RichText, Role, Stroke, Ui, WidgetInfo,
};
use neumann_control_core::catalog::Catalog;
use neumann_control_core::settings::{ButtonLabels, GroupSettings, Linkable};

use super::fader::{self, Orientation};
use super::fader_line;
use super::layout_menu::{popup, right_clicked};
use super::named_region;
use super::strip::{BORDER_WIDTH, STRIP_MARGIN, STRIP_RADIUS};
use super::switches::{self, Look};
use crate::groups::{linkable_label, SharedLevel, LINKABLE};
use crate::paths;
use crate::texts;
use crate::ui_kit::theme::Tokens;
use crate::ui_kit::{icons, labels};

const GROUP_MENU_ID: &str = "group_strip_menu";
/// Where a link too long for one line beside its symbol breaks ("Eingangs-|Interface").
const HYPHEN: char = '-';
/// A link's symbol beside its word, with the gap, in text sizes.
const LINK_SYMBOL_ROOM: f32 = 1.7;
/// Wide enough for "Auto-Standby" with its symbol on one line: stacked, it made the strip taller
/// and moved every fader of the desk down. Longer links break after their hyphen.
pub(super) const STRIP_WIDTH: f32 = 121.0;

#[derive(Default)]
pub struct GroupStripResponse {
    /// The move the group fader was let go at, in dB.
    pub level: Option<f64>,
    /// The mute every member should get.
    pub mute: Option<bool>,
    pub toggled_link: Option<Linkable>,
    pub open_settings: bool,
    /// From the strip's context menu: the groups window asks before deleting.
    pub delete: bool,
}

/// `level` follows the loudest connected member, `muted` says whether all of them are muted. The
/// strip is named after the group for screen readers.
pub fn group(
    ui: &mut Ui,
    group: &GroupSettings,
    color: Option<Color32>,
    level: Option<&SharedLevel>,
    muted: Option<bool>,
    range: RangeInclusive<f64>,
) -> GroupStripResponse {
    named_region(ui, &texts::strip_region(&group.name), |ui| {
        group_contents(ui, group, color, level, muted, range)
    })
}

fn group_contents(
    ui: &mut Ui,
    group: &GroupSettings,
    color: Option<Color32>,
    level: Option<&SharedLevel>,
    muted: Option<bool>,
    range: RangeInclusive<f64>,
) -> GroupStripResponse {
    let tokens = Tokens::current(ui.ctx());
    let mut response = GroupStripResponse::default();
    let rect = frame(ui, color.unwrap_or(tokens.border), |ui| {
        let top = ui.cursor().top();
        let mut name = RichText::new(&group.name).strong();
        if let Some(color) = color {
            name = name.color(color);
        }
        response.open_settings = ui.add(Button::new(name).frame(false).truncate()).clicked();
        ui.add(egui::Label::new(
            RichText::new(texts::LINKED).small().weak(),
        ));
        // Symbols alone fit two to a row; words wrap, the panel's names ("Eingangs-Interface")
        // are wider than the strip, and beside a symbol they break after their hyphen.
        let symbols_only = labels::current() == ButtonLabels::Symbols;
        let mut links = |ui: &mut Ui| {
            for linkable in LINKABLE {
                let word = linkable_label(linkable);
                let on = group.linked.contains(&linkable);
                let small = egui::TextStyle::Small.resolve(ui.style()).size;
                let button = if symbols_only {
                    let (shown, _) = labels::shown(link_symbol(linkable), word, small, None);
                    switches::button(ui, shown, word, true, on, false, true, Look::Chip)
                } else {
                    let symbol = link_symbol(linkable);
                    match labels::current() {
                        ButtonLabels::Text => {
                            let shown = RichText::new(word).small();
                            ui.add(Button::new(shown).wrap().selected(on))
                        }
                        _ if fits_beside(ui, word, small) => {
                            let shown = labels::shown(symbol, word, small, None).0;
                            ui.add(Button::new(shown).selected(on))
                        }
                        _ if word.contains(HYPHEN) => {
                            let shown = labels::beside_broken(symbol, word, HYPHEN, small);
                            ui.add(Button::new(shown).selected(on))
                        }
                        _ => {
                            let shown = labels::stacked(symbol, word, small);
                            ui.add(Button::new(shown).wrap().selected(on))
                        }
                    }
                };
                let label = texts::link_label(word);
                button.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, &label));
                if button.clicked() {
                    response.toggled_link = Some(linkable);
                }
            }
        };
        if symbols_only {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = switches::CHIP_GAP;
                links(ui);
            });
        } else {
            links(ui);
        }
        let label = texts::group_level(&group.name);
        let vertical = Orientation::Vertical;
        fader_line::align(ui, top, true);
        let highest = *range.end();
        response.level = fader::shared(ui, &label, level, range, vertical, texts::level_move);
        let value = level.map(|level| level.reference);
        fader::value_under(ui, value, highest, &level_unit(), egui::Sense::hover());
        response.mute = mute_button(ui, &texts::group_mute(&group.name), muted);
        let details = labels::button(ui, icons::DETAILS, texts::DETAILS.get());
        let label = texts::group_details(&group.name);
        details.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
        response.open_settings |= details.clicked();
    });
    response.delete = delete_menu(ui, &group.name, rect);
    response
}

/// The context menu of a group's strip or head: the groups window asks before deleting.
pub(super) fn delete_menu(ui: &Ui, name: &str, rect: Rect) -> bool {
    let menu = ui.scope_id().with((GROUP_MENU_ID, name));
    let mut delete = false;
    popup(ui, menu, right_clicked(ui, rect), |ui| {
        delete = ui.button(texts::DELETE_GROUP_MENU).clicked();
    });
    delete
}

#[derive(Default)]
pub struct MasterResponse {
    pub level: Option<f64>,
    pub mute: Option<bool>,
    /// Dim on, or off again; only the plain design has a button for it.
    pub dim: bool,
}

pub fn master(
    ui: &mut Ui,
    level: Option<&SharedLevel>,
    muted: Option<bool>,
    range: RangeInclusive<f64>,
) -> MasterResponse {
    let tokens = Tokens::current(ui.ctx());
    let mut response = MasterResponse::default();
    frame(ui, tokens.accent, |ui| {
        let top = ui.cursor().top();
        ui.add(egui::Label::new(RichText::new(texts::MASTER).strong()));
        let label = texts::MASTER_LEVEL.get();
        let vertical = Orientation::Vertical;
        fader_line::align(ui, top, true);
        let highest = *range.end();
        response.level = fader::shared(ui, label, level, range, vertical, texts::level_move);
        let value = level.map(|level| level.reference);
        fader::value_under(ui, value, highest, &level_unit(), egui::Sense::hover());
        response.mute = mute_button(ui, texts::MUTE_ALL.get(), muted);
    });
    response
}

/// The loudest member's level, with the unit the speakers' own strips show.
pub(super) fn shared_readout(level: Option<&SharedLevel>) -> String {
    level
        .map(|level| texts::readout(level.reference, &level_unit()))
        .unwrap_or_default()
}

/// The unit of the speakers' level, as the catalog has it.
pub(super) fn level_unit() -> String {
    paths::catalog_entry(Catalog::embedded(), &paths::path(paths::OUTPUT_LEVEL))
        .and_then(|entry| entry.unit.clone())
        .unwrap_or_default()
}

/// Draws a strip's frame around `contents`; returns where it lies.
pub(super) fn frame(ui: &mut Ui, color: Color32, contents: impl FnOnce(&mut Ui)) -> Rect {
    framed(ui, STRIP_WIDTH, color, contents).response.rect
}

/// A strip's frame, `width` wide in `color`, around `contents`, which the desk lays out in a
/// row and whose own content stacks.
pub(super) fn framed<R>(
    ui: &mut Ui,
    width: f32,
    color: Color32,
    contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let tokens = Tokens::current(ui.ctx());
    let inner_width = width - 2.0 * (f32::from(STRIP_MARGIN) + BORDER_WIDTH);
    let frame = egui::Frame::new()
        .fill(tokens.card)
        .stroke(Stroke::new(BORDER_WIDTH, color))
        .corner_radius(CornerRadius::same(STRIP_RADIUS))
        .inner_margin(STRIP_MARGIN)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_width);
                contents(ui)
            })
            .inner
        });
    egui::InnerResponse::new(frame.inner, frame.response)
}

/// Shows whether all are muted; a click asks for the opposite for all.
pub(super) fn mute_button(ui: &mut Ui, label: &str, muted: Option<bool>) -> Option<bool> {
    let all = muted.unwrap_or(false);
    let size = labels::body_size(ui);
    let (shown, hidden) = labels::shown(icons::MUTE, texts::MUTE.get(), size, None);
    let enabled = muted.is_some();
    let button = switches::button(ui, shown, label, hidden, all, true, enabled, Look::Plain);
    button.clicked().then_some(!all)
}

/// Whether `word` and its symbol fit side by side on a link button of the strip.
fn fits_beside(ui: &Ui, word: &str, size: f32) -> bool {
    let font = egui::FontId::proportional(size);
    let word_width = ui
        .fonts_mut(|fonts| fonts.layout_no_wrap(word.to_owned(), font, Color32::WHITE))
        .size()
        .x;
    let room = ui.available_width() - 2.0 * ui.spacing().button_padding.x;
    word_width + size * LINK_SYMBOL_ROOM <= room
}

/// The symbol of a group's link, as its switch on the strips has it.
fn link_symbol(linkable: Linkable) -> char {
    match linkable {
        Linkable::Level => icons::LEVEL,
        Linkable::Mute => icons::MUTE,
        Linkable::Standby => icons::STANDBY,
        Linkable::Input => icons::INPUT,
    }
}
