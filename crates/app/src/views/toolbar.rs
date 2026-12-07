//! The top bar: "Suchen", "+ Adresse", "Gruppen", the speaker count, a notice when something
//! failed, and at the right the average response time, the pen (edit the strips), "Dim" while
//! dimmed, "Kompakt", "Verlauf", "Einstellungen" and "?" with the manual, the wiki and "Über
//! Neumann Control" (one small button:
//! the narrowest window has no room for two). The compact window is narrow, so there only the
//! count, notice and the right side without the pen remain; adding speakers and groups and
//! editing the strips are the desk's job.

use std::time::Duration;

use eframe::egui::{
    self, containers::Sides, vec2, Button, Color32, Painter, Pos2, RichText, Role, Shape, Stroke,
    TextStyle, TextWrapMode, Ui, WidgetInfo, WidgetText,
};

use super::busy;
use crate::texts;
use crate::ui_kit::{icons, labels};
use neumann_control_core::settings::ButtonLabels;

const PANEL_ID: &str = "toolbar";
/// The drawn pen on the edit button, in points.
const PEN_LENGTH: f32 = 13.0;
const PEN_WIDTH: f32 = 3.5;
const PEN_TIP_LENGTH: f32 = 3.5;
/// A separator with the item spacing on both sides.
const SEPARATOR_ROOM: f32 = 16.0;
/// The plus of "+ Adresse", left out beside the plus symbol.
const ADD_PREFIX: &str = "+ ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarAction {
    None,
    Scan,
    AddAddress,
    Groups,
    Settings,
    History,
    ToggleCompact,
    ToggleEditing,
    /// Dim off again (on with Ctrl+D).
    Dim,
    Manual,
    Wiki,
    About,
}

pub struct ToolbarFacts {
    pub compact: bool,
    /// Whether the strips are being customized.
    pub editing: bool,
    pub scanning: bool,
    pub speaker_count: usize,
    pub notice: Option<texts::Text>,
    /// None while no speaker has measured one or the settings hide it.
    pub average_response_time: Option<Duration>,
    /// Every speaker lowered by dim.
    pub dimmed: bool,
}

pub fn show(ui: &mut Ui, facts: &ToolbarFacts) -> ToolbarAction {
    egui::Panel::top(PANEL_ID)
        .show(ui, |ui| controls(ui, facts))
        .inner
}

/// The right side is placed first, so in a narrow window a notice on the left is cut (whole on
/// hover) and the count left out instead of being drawn under the buttons.
fn controls(ui: &mut Ui, facts: &ToolbarFacts) -> ToolbarAction {
    let labels = fitting_labels(ui, facts);
    let (left, right) = Sides::new()
        .shrink_left()
        .wrap_mode(TextWrapMode::Truncate)
        .show(
            ui,
            |ui| left_side(ui, facts, labels),
            |ui| right_side(ui, facts, labels),
        );
    if right == ToolbarAction::None {
        left
    } else {
        right
    }
}

fn left_side(ui: &mut Ui, facts: &ToolbarFacts, labels: ButtonLabels) -> ToolbarAction {
    let mut action = ToolbarAction::None;
    if !facts.compact {
        action = adding(ui, facts, labels);
    }
    // Cut to "…" the count would still run under the right side's buttons in the narrowest
    // window; there it is left out, the strips show how many there are.
    let count = texts::speaker_count(facts.speaker_count);
    let needed = text_width(ui, &count) + SEPARATOR_ROOM;
    if facts.compact || needed <= ui.available_width() {
        if !facts.compact {
            ui.separator();
        }
        ui.label(count);
    }
    if let Some(notice) = facts.notice {
        ui.separator();
        ui.colored_label(ui.visuals().error_fg_color, notice);
    }
    action
}

fn text_width(ui: &Ui, text: &str) -> f32 {
    WidgetText::from(text)
        .into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            TextStyle::Body,
        )
        .size()
        .x
}

fn right_side(ui: &mut Ui, facts: &ToolbarFacts, labels: ButtonLabels) -> ToolbarAction {
    let mut action = ToolbarAction::None;
    let (help_label, _) = shown(ui, labels, icons::HELP, texts::HELP_WORD.get());
    let help_label = match labels {
        ButtonLabels::Text => WidgetText::from(texts::HELP),
        _ => help_label,
    };
    let help = ui.menu_button(help_label, |ui| {
        if ui.button(texts::MANUAL).clicked() {
            action = ToolbarAction::Manual;
        }
        if ui.button(texts::WIKI).clicked() {
            action = ToolbarAction::Wiki;
        }
        if ui.button(texts::ABOUT).clicked() {
            action = ToolbarAction::About;
        }
    });
    let help = help.response;
    help.widget_info(|| WidgetInfo::labeled(Role::Button, true, texts::HELP.get()));
    help.on_hover_text(texts::HELP_HINT);
    if tool_button(ui, labels, icons::SETTINGS, texts::SETTINGS.get(), None).clicked() {
        action = ToolbarAction::Settings;
    }
    if tool_button(ui, labels, icons::HISTORY, texts::HISTORY.get(), None).clicked() {
        action = ToolbarAction::History;
    }
    let compact = tool_button(
        ui,
        labels,
        icons::COMPACT,
        texts::COMPACT.get(),
        Some(facts.compact),
    );
    if compact.on_hover_text(texts::COMPACT_HINT).clicked() {
        action = ToolbarAction::ToggleCompact;
    }
    // Only while dim is on, to turn it off: Ctrl+D turns it on, and the narrowest toolbar has no
    // room for one more button.
    if facts.dimmed {
        let dim = tool_button(ui, labels, icons::DIM, texts::DIM.get(), Some(true));
        if dim.on_hover_text(texts::DIM_HINT).clicked() {
            action = ToolbarAction::Dim;
        }
    }
    if !facts.compact && edit_button(ui, facts.editing, labels) {
        action = ToolbarAction::ToggleEditing;
    }
    // A symbol, not the word: "Antwortzeit 5 ms" ran under "Gruppen" in the narrowest window.
    // Screen readers and the tooltip get the words.
    if let Some(time) = facts.average_response_time {
        let milliseconds = time.as_millis();
        let shown = format!(
            "{} {}",
            icons::RESPONSE_TIME,
            texts::response_time(milliseconds)
        );
        let named = texts::average_response_time(milliseconds);
        let response = ui
            .label(RichText::new(shown).weak())
            .on_hover_text(texts::RESPONSE_TIME_HINT);
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &named));
    }
    action
}

/// "Suchen", "+ Adresse" and "Gruppen".
fn adding(ui: &mut Ui, facts: &ToolbarFacts, labels: ButtonLabels) -> ToolbarAction {
    let mut action = ToolbarAction::None;
    let scan = ui.add_enabled_ui(!facts.scanning, |ui| {
        tool_button(ui, labels, icons::SEARCH, texts::SCAN.get(), None)
    });
    if scan.inner.clicked() {
        action = ToolbarAction::Scan;
    }
    if facts.scanning {
        busy::spinner(ui);
    }
    if tool_button(ui, labels, icons::ADD, texts::ADD_ADDRESS.get(), None).clicked() {
        action = ToolbarAction::AddAddress;
    }
    if tool_button(ui, labels, icons::GROUPS, texts::GROUPS.get(), None).clicked() {
        action = ToolbarAction::Groups;
    }
    action
}

/// A toolbar button named `word`, showing it, its symbol or both. "+ Adresse" drops its plus
/// beside the plus symbol.
fn tool_button(
    ui: &mut Ui,
    labels: ButtonLabels,
    symbol: char,
    word: &str,
    selected: Option<bool>,
) -> egui::Response {
    let (label, hidden) = shown(ui, labels, symbol, word);
    let response = ui.add(Button::new(label).selected(selected.unwrap_or(false)));
    labels::named(response, word, hidden, Role::Button, selected)
}

fn shown(ui: &Ui, labels: ButtonLabels, symbol: char, word: &str) -> (WidgetText, bool) {
    let beside_symbol = word.trim_start_matches(ADD_PREFIX);
    let size = labels::body_size(ui);
    match labels {
        ButtonLabels::Text => (WidgetText::from(word), false),
        _ => labels::shown_in(labels, symbol, beside_symbol, size, None),
    }
}

/// The labels the toolbar can show: words and symbols fall back to symbols alone where the window
/// is too narrow for them, instead of cutting buttons off.
fn fitting_labels(ui: &Ui, facts: &ToolbarFacts) -> ButtonLabels {
    let chosen = labels::current();
    if chosen != ButtonLabels::TextAndSymbols {
        return chosen;
    }
    // Every button as it would be drawn with words and symbols, measured, not estimated: an
    // estimate fell back to symbols in windows with room for both.
    let mut buttons = vec![
        (icons::HELP, texts::HELP_WORD.get()),
        (icons::SETTINGS, texts::SETTINGS.get()),
        (icons::HISTORY, texts::HISTORY.get()),
        (icons::COMPACT, texts::COMPACT.get()),
    ];
    if facts.dimmed {
        buttons.push((icons::DIM, texts::DIM.get()));
    }
    if !facts.compact {
        buttons.extend([
            (icons::EDIT, texts::CUSTOMIZE_WORD.get()),
            (icons::SEARCH, texts::SCAN.get()),
            (icons::ADD, texts::ADD_ADDRESS.get()),
            (icons::GROUPS, texts::GROUPS.get()),
        ]);
    }
    let spacing = ui.spacing();
    let padding = 2.0 * spacing.button_padding.x;
    let widths: f32 = buttons
        .iter()
        .map(|(symbol, word)| galley_width(ui, shown(ui, chosen, *symbol, word).0) + padding)
        .sum();
    let response_time = facts.average_response_time.map_or(0.0, |_| {
        galley_width(ui, format!("{} 999 ms", icons::RESPONSE_TIME).into())
    });
    let count = text_width(ui, &texts::speaker_count(facts.speaker_count));
    // One gap after every widget, the separators, and the gap between the two sides.
    let gaps = spacing.item_spacing.x * (buttons.len() as f32 + 3.0);
    let needed = widths + response_time + count + gaps + 2.0 * SEPARATOR_ROOM;
    match needed <= ui.available_width() {
        true => chosen,
        false => ButtonLabels::Symbols,
    }
}

fn galley_width(ui: &Ui, text: WidgetText) -> f32 {
    text.into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Button,
    )
    .size()
    .x
}

/// "Züge anpassen" / "Fertig" as a drawn pen, not a word: the narrowest window has no room for
/// one more labelled button, and the fonts have no pen glyph.
fn edit_button(ui: &mut Ui, editing: bool, labels: ButtonLabels) -> bool {
    let name = match editing {
        true => texts::DONE.get(),
        false => texts::CUSTOMIZE_STRIPS.get(),
    };
    if labels != ButtonLabels::Text {
        let word = match editing {
            true => texts::DONE.get(),
            false => texts::CUSTOMIZE_WORD.get(),
        };
        let (label, hidden) = shown(ui, labels, icons::EDIT, word);
        let edit = ui.add(Button::new(label).selected(editing));
        let edit = labels::named(edit, name, false, Role::Button, Some(editing));
        return match hidden {
            true => edit.on_hover_text(name),
            false => edit,
        }
        .clicked();
    }
    let side = ui.spacing().interact_size.y;
    let edit = ui.add(Button::new("").min_size(vec2(side, side)).selected(editing));
    let color = ui
        .style()
        .interact_selectable(&edit, editing)
        .fg_stroke
        .color;
    paint_pen(ui.painter(), edit.rect.center(), color);
    edit.widget_info(|| WidgetInfo::selected(Role::Button, true, editing, name));
    edit.on_hover_text(name).clicked()
}

/// A pen from its tip at the lower left to its end at the upper right.
fn paint_pen(painter: &Painter, center: Pos2, color: Color32) {
    let along = vec2(1.0, -1.0).normalized();
    let across = vec2(1.0, 1.0).normalized() * (PEN_WIDTH / 2.0);
    let tip = center - along * (PEN_LENGTH / 2.0);
    let end = center + along * (PEN_LENGTH / 2.0);
    let shaft = tip + along * PEN_TIP_LENGTH;
    let body = vec![shaft + across, end + across, end - across, shaft - across];
    painter.add(Shape::convex_polygon(body, color, Stroke::NONE));
    let point = vec![tip, shaft + across, shaft - across];
    painter.add(Shape::convex_polygon(point, color, Stroke::NONE));
}
