//! The words, symbols or both on the buttons of the strips and the toolbar, as chosen in the
//! settings. A symbol alone keeps its word for screen readers and in the tooltip.

use std::cell::Cell;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, Atoms, Color32, FontId, IntoAtoms, Response, RichText, Role, Ui, WidgetInfo, WidgetText,
};
use neumann_control_core::settings::ButtonLabels;

/// Tabler draws on a thin stroke inside padding: beside a word the symbol is set a little larger
/// than the text, alone larger still.
const SYMBOL_BESIDE_TEXT: f32 = 1.2;
const SYMBOL_ALONE: f32 = 1.35;
const SYMBOL_GAP: f32 = 5.0;

thread_local! {
    /// Like the language: read on the UI thread only, per thread for parallel UI tests.
    static LABELS: Cell<ButtonLabels> = const { Cell::new(ButtonLabels::TextAndSymbols) };
}

/// The labels every button of this thread gets from now on.
pub fn set(labels: ButtonLabels) {
    LABELS.with(|current| current.set(labels));
}

pub fn current() -> ButtonLabels {
    LABELS.with(Cell::get)
}

/// What a button shows for `symbol` and `word` at text size `size`, in `color` (`None`: the
/// button's own), and whether the word has to go into a tooltip.
pub fn shown(symbol: char, word: &str, size: f32, color: Option<Color32>) -> (WidgetText, bool) {
    shown_as(current(), symbol, word, size, color)
}

/// Like `shown`, for `labels` instead of the chosen ones (the toolbar falls back to symbols where
/// it is too narrow).
pub fn shown_in(
    labels: ButtonLabels,
    symbol: char,
    word: &str,
    size: f32,
    color: Option<Color32>,
) -> (WidgetText, bool) {
    shown_as(labels, symbol, word, size, color)
}

fn shown_as(
    labels: ButtonLabels,
    symbol: char,
    word: &str,
    size: f32,
    color: Option<Color32>,
) -> (WidgetText, bool) {
    // A plain colour lets the button pick its own text colour (enabled, hovered, selected).
    let format = |size: f32| TextFormat {
        font_id: FontId::proportional(size),
        color: color.unwrap_or(Color32::PLACEHOLDER),
        valign: Align::Center,
        ..Default::default()
    };
    match labels {
        ButtonLabels::Text => (WidgetText::from(word), false),
        ButtonLabels::TextAndSymbols => {
            let mut job = LayoutJob::default();
            job.append(&symbol.to_string(), 0.0, format(size * SYMBOL_BESIDE_TEXT));
            job.append(word, SYMBOL_GAP, format(size));
            (WidgetText::LayoutJob(job.into()), false)
        }
        ButtonLabels::Symbols => {
            let mut job = LayoutJob::default();
            job.append(&symbol.to_string(), 0.0, format(size * SYMBOL_ALONE));
            (WidgetText::LayoutJob(job.into()), true)
        }
    }
}

/// The symbol above its word, for a button too narrow for both side by side: beside it, a long
/// word broke in its middle ("Eingang|s-Interface").
pub fn stacked(symbol: char, word: &str, size: f32) -> WidgetText {
    let format = |size: f32| TextFormat {
        font_id: FontId::proportional(size),
        color: Color32::PLACEHOLDER,
        valign: Align::Center,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.append(
        &format!("{symbol}\n"),
        0.0,
        format(size * SYMBOL_BESIDE_TEXT),
    );
    job.append(word, 0.0, format(size));
    WidgetText::LayoutJob(job.into())
}

/// The symbol beside `word` broken after its first `at` ("Eingangs-" over "Interface"), both
/// lines beside the symbol: for a button too narrow for the word on one line.
pub fn beside_broken<'a>(symbol: char, word: &str, at: char, size: f32) -> Atoms<'a> {
    let broken = word.replacen(at, &format!("{at}\n"), 1);
    let symbol = RichText::new(symbol.to_string()).size(size * SYMBOL_BESIDE_TEXT);
    (symbol, RichText::new(broken).size(size)).into_atoms()
}

/// Names a button that shows a symbol by its word, for screen readers, and in the tooltip when
/// the word is not on it.
pub fn named(
    response: Response,
    word: &str,
    word_hidden: bool,
    role: Role,
    selected: Option<bool>,
) -> Response {
    let enabled = response.enabled();
    response.widget_info(|| match selected {
        Some(selected) => WidgetInfo::selected(role, enabled, selected, word),
        None => WidgetInfo::labeled(role, enabled, word),
    });
    match word_hidden {
        true => response.on_hover_text(word),
        false => response,
    }
}

/// A plain button with `word` and its `symbol` as chosen, named by the word.
pub fn button(ui: &mut Ui, symbol: char, word: &str) -> Response {
    let (shown, hidden) = shown(symbol, word, body_size(ui), None);
    let response = ui.button(shown);
    named(response, word, hidden, Role::Button, None)
}

/// The body text size of `ui`, for symbols set beside it.
pub fn body_size(ui: &Ui) -> f32 {
    eframe::egui::TextStyle::Button.resolve(ui.style()).size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_choice_shows_word_symbol_or_both() {
        let text = |labels| match shown_as(labels, '\u{F1C3}', "Stumm", 12.0, None) {
            (WidgetText::Text(text), hidden) => (text, hidden),
            (WidgetText::LayoutJob(job), hidden) => (job.text.clone(), hidden),
            (other, hidden) => (other.text().to_owned(), hidden),
        };
        assert_eq!(text(ButtonLabels::Text), ("Stumm".to_owned(), false));
        assert_eq!(
            text(ButtonLabels::TextAndSymbols),
            ("\u{F1C3}Stumm".to_owned(), false)
        );
        assert_eq!(text(ButtonLabels::Symbols), ("\u{F1C3}".to_owned(), true));
    }
}
