//! How the strip's switches look: its mutes as one bar at a fixed place under the level, the
//! other switches (identify, auto standby) and EQ as small round chips. Mute is the switch to hit
//! blind on a desk; the others are side matters and look like it.

use eframe::egui::{vec2, Button, CornerRadius, Response, Role, Stroke, Ui, Vec2, WidgetText};

use crate::ui_kit::labels;
use crate::ui_kit::theme::{Tokens, MUTED_TEXT};

/// Taller than the other buttons, so the bar reads as the strip's main switch.
const BAR_EXTRA_HEIGHT: f32 = 4.0;
/// The KH 750's "A" and "B" beside the wide "Mute".
const BAR_NARROW_WIDTH: f32 = 34.0;
pub(super) const BAR_GAP: f32 = 2.0;
pub(super) const CHIP_TEXT_SIZE: f32 = 11.0;
const CHIP_RADIUS: u8 = 9;
pub(super) const CHIP_GAP: Vec2 = Vec2::new(3.0, 4.0);

/// How a switch is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// A plain button, as in the compact rows.
    Plain,
    /// A small round chip.
    Chip,
    /// A segment of the mute bar, `width` wide.
    Bar(f32),
}

/// The widths of a mute bar's segments across `total`: the first takes what the narrow ones
/// leave.
pub fn bar_widths(total: f32, count: usize) -> Vec<f32> {
    let narrow = count.saturating_sub(1) as f32;
    let first = (total - narrow * (BAR_NARROW_WIDTH + BAR_GAP)).max(BAR_NARROW_WIDTH);
    std::iter::once(first)
        .chain(std::iter::repeat_n(
            BAR_NARROW_WIDTH,
            count.saturating_sub(1),
        ))
        .collect()
}

/// A switch in `look`: `shown` on it, `name` for screen readers (the bar shows "A" for
/// "Mute A") and in the tooltip when `shown` is a symbol alone. A mute that is on is red, any
/// other switch that is on is filled.
#[allow(clippy::too_many_arguments)]
pub fn button(
    ui: &mut Ui,
    shown: WidgetText,
    name: &str,
    word_hidden: bool,
    on: bool,
    mute: bool,
    enabled: bool,
    look: Look,
) -> Response {
    let tokens = Tokens::current(ui.ctx());
    let response = ui.add_enabled(enabled, styled(ui, shown, on, mute, look, &tokens));
    labels::named(response, name, word_hidden, Role::Button, Some(on))
}

/// EQ and other plain actions among the chips: a chip that is never on, with `symbol` and
/// `name` as the labels setting says.
pub fn chip_action(ui: &mut Ui, symbol: char, name: &str, enabled: bool) -> Response {
    let tokens = Tokens::current(ui.ctx());
    let (shown, hidden) = labels::shown(symbol, name, CHIP_TEXT_SIZE, None);
    let chip = styled(ui, shown, false, false, Look::Chip, &tokens);
    let response = ui.add_enabled(enabled, chip);
    labels::named(response, name, hidden, Role::Button, None)
}

fn styled(
    ui: &Ui,
    shown: WidgetText,
    on: bool,
    mute: bool,
    look: Look,
    tokens: &Tokens,
) -> Button<'static> {
    let text_color = match (on, mute) {
        (true, true) => Some(MUTED_TEXT),
        (true, false) => Some(tokens.accent_text),
        (false, _) => None,
    };
    let shown = match look {
        Look::Chip => sized(shown, CHIP_TEXT_SIZE),
        Look::Plain | Look::Bar(_) => shown,
    };
    let shown = match text_color {
        Some(color) => colored(shown, color),
        None => shown,
    };
    let fill = match (on, mute) {
        (true, true) => Some(tokens.muted),
        (true, false) => Some(tokens.accent),
        (false, _) => None,
    };
    let mut button = Button::new(shown);
    if let Some(fill) = fill {
        button = button.fill(fill);
    }
    match look {
        Look::Plain => button.selected(on && !mute),
        Look::Chip => {
            let button = button.corner_radius(CornerRadius::same(CHIP_RADIUS));
            if on {
                button
            } else {
                button
                    .fill(eframe::egui::Color32::TRANSPARENT)
                    .stroke(Stroke::new(1.0, tokens.border))
            }
        }
        Look::Bar(width) => {
            let height = ui.spacing().interact_size.y + BAR_EXTRA_HEIGHT;
            button.min_size(vec2(width, height))
        }
    }
}

fn sized(text: WidgetText, size: f32) -> WidgetText {
    match text {
        WidgetText::Text(text) => eframe::egui::RichText::new(text).size(size).into(),
        WidgetText::RichText(text) => (*text).clone().size(size).into(),
        other => other,
    }
}

fn colored(text: WidgetText, color: eframe::egui::Color32) -> WidgetText {
    match text {
        WidgetText::Text(text) => eframe::egui::RichText::new(text).color(color).into(),
        WidgetText::RichText(text) => (*text).clone().color(color).into(),
        WidgetText::LayoutJob(job) => {
            let mut job = (*job).clone();
            for section in &mut job.sections {
                section.format.color = color;
            }
            WidgetText::LayoutJob(job.into())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_mute_takes_what_the_narrow_ones_leave() {
        assert_eq!(bar_widths(120.0, 1), vec![120.0]);
        assert_eq!(bar_widths(120.0, 3), vec![120.0 - 2.0 * 36.0, 34.0, 34.0]);
    }
}
