//! The colour of a strip, chosen in a group's settings and the device panel: its default, none,
//! or one of the user's own.

use eframe::egui::{Color32, Ui};
use neumann_control_core::settings::ColorChoice;

use crate::texts;
use crate::ui_kit::color_wheel::{picker_for, swatch};
use crate::ui_kit::eq_palette::{hex, parse_hex};

/// `key` names what is coloured where (a speaker's panel, the groups window's group), so the
/// groups window and a device panel each keep their own picker; it does not follow the layout,
/// which changes while speakers connect and closed the picker. `default_label` names what the
/// default is ("Standard", "Wie die Gruppe"); `start` is the colour an own choice starts from.
/// True when the user changed `choice`.
pub(super) fn edit(
    ui: &mut Ui,
    key: &str,
    default_label: &str,
    choice: &mut ColorChoice,
    start: Color32,
) -> bool {
    let before = choice.clone();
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
            swatch(ui, key, texts::STRIP_COLOR.get(), color);
        }
    });
    if let ColorChoice::Own(text) = choice {
        let color = parse_hex(text).unwrap_or(start);
        if let Some(chosen) = picker_for(ui, key, color) {
            *text = hex(chosen);
        }
    }
    *choice != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    /// The colour choice and whether something now stands around the row.
    type Scene = (ColorChoice, bool);

    /// The open colour wheel stays open while the window around it changes (a speaker connecting
    /// added rows above it): its key followed the layout, so the wheel closed or a typed code
    /// went to a field that was no longer there.
    #[test]
    fn the_open_wheel_stays_open_when_the_window_around_it_changes() {
        let start = Color32::from_rgb(55, 138, 221);
        let own = ColorChoice::Own(hex(start));
        let mut harness = Harness::new_ui_state(
            |ui, (choice, wrapped): &mut Scene| {
                let row = |ui: &mut Ui, choice: &mut ColorChoice| {
                    edit(ui, "strip", texts::COLOR_DEFAULT.get(), choice, start);
                };
                match wrapped {
                    true => {
                        ui.label("connected");
                        ui.scope(|ui| row(ui, choice));
                    }
                    false => row(ui, choice),
                }
            },
            (own, false),
        );
        harness.run();
        harness
            .get_by_role_and_label(Role::ColorWell, texts::STRIP_COLOR.get())
            .click();
        harness.run();
        harness.get_by_label(texts::HEX_CODE.get());
        harness.state_mut().1 = true;
        harness.run();
        assert!(
            harness.query_by_label(texts::HEX_CODE.get()).is_some(),
            "the wheel closed"
        );
    }
}
