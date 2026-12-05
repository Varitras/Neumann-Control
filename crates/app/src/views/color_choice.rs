//! The colour of a strip, chosen in a group's settings and the device panel: its default, none,
//! or one of the user's own.

use eframe::egui::{Color32, Ui};
use neumann_control_core::settings::ColorChoice;

use crate::texts;
use crate::ui_kit::color_wheel::{picker_for, swatch};
use crate::ui_kit::eq_palette::{hex, parse_hex};

/// `default_label` names what the default is ("Standard", "Wie die Gruppe"); `start` is the
/// colour an own choice starts from. True when the user changed `choice`.
pub(super) fn edit(
    ui: &mut Ui,
    default_label: &str,
    choice: &mut ColorChoice,
    start: Color32,
) -> bool {
    let before = choice.clone();
    // The groups window and a device panel can be open at once, each with its own picker.
    let key = format!("strip:{:?}", ui.scope_id());
    // Next to the groups list the row has less room than the narrowest groups window gives.
    ui.horizontal_wrapped(|ui| {
        ui.label(texts::STRIP_COLOR);
        if ui.radio(choice.is_default(), default_label).clicked() {
            *choice = ColorChoice::Default;
        }
        if ui
            .radio(*choice == ColorChoice::Off, texts::COLOR_OFF)
            .clicked()
        {
            *choice = ColorChoice::Off;
        }
        let own = matches!(choice, ColorChoice::Own(_));
        if ui.radio(own, texts::COLOR_OWN).clicked() && !own {
            *choice = ColorChoice::Own(hex(start));
        }
        if let ColorChoice::Own(text) = choice {
            let color = parse_hex(text).unwrap_or(start);
            swatch(ui, &key, texts::STRIP_COLOR.get(), color);
        }
    });
    if let ColorChoice::Own(text) = choice {
        let color = parse_hex(text).unwrap_or(start);
        if let Some(chosen) = picker_for(ui, &key, color) {
            *text = hex(chosen);
        }
    }
    *choice != before
}
