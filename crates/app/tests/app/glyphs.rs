//! Every UI text can be drawn with the bundled fonts.

use crate::support::SIMULATED_SERIAL;
use eframe::egui::{self, FontFamily, FontId};
use neumann_control_app::texts;
use neumann_control_app::ui_kit::{fonts, icons};
use neumann_control_core::address::AddressError;
use neumann_control_core::catalog::{Catalog, ValueError};
use neumann_control_core::mask::mask_serial;
use neumann_control_core::settings::Language;
use neumann_control_core::ssc::wire::DeviceError;

/// Every string literal in texts.rs, so a new text is covered without being listed here.
fn literals_of_texts_module() -> Vec<String> {
    let source = include_str!("../../src/texts.rs");
    let mut literals = Vec::new();
    let mut rest = source;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let end = after.find('"').expect("closed literal");
        literals.push(after[..end].to_owned());
        rest = &after[end + 1..];
    }
    literals
}

#[test]
fn all_ui_texts_have_glyphs() {
    let context = egui::Context::default();
    fonts::install(&context);
    context
        .run_ui(egui::RawInput::default(), |_| {})
        .textures_delta
        .clear();
    let catalog = Catalog::embedded();
    let mut texts_to_check = literals_of_texts_module();
    for language in Language::ALL {
        texts::set_language(language);
        texts_to_check.extend(formatted_texts());
        for entry in &catalog.entries {
            texts_to_check.push(entry.group.title(language).to_owned());
            texts_to_check.push(entry.label(language).to_owned());
            texts_to_check.extend(entry.unit.clone());
            // Drawn too: the names of a list's entries and the choices of a select.
            texts_to_check.extend(entry.element_labels(language).iter().cloned());
            texts_to_check.extend(entry.options.iter().cloned());
        }
        for container in &catalog.eq {
            texts_to_check.push(container.label(language).to_owned());
        }
    }
    let families = [FontFamily::Proportional, fonts::semibold(12.0).family];
    for family in families {
        let font = FontId::new(12.0, family.clone());
        for text in &texts_to_check {
            let covered = context.fonts_mut(|fonts| fonts.has_glyphs(&font, text));
            assert!(covered, "{text:?} in {family:?}");
        }
    }
    assert!(texts_to_check
        .iter()
        .any(|text| text == texts::NO_SPEAKERS.get()));
}

/// Every button symbol is in the embedded subset (rebuilt from the list in `icons.rs`).
#[test]
fn every_symbol_has_its_glyph() {
    let subset = include_bytes!("../../assets/fonts/TablerIcons-subset.ttf");
    let context = egui::Context::default();
    let mut definitions = egui::FontDefinitions::empty();
    definitions.font_data.insert(
        "subset".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(subset)),
    );
    definitions
        .families
        .insert(FontFamily::Proportional, vec!["subset".to_owned()]);
    context.set_fonts(definitions);
    context
        .run_ui(egui::RawInput::default(), |_| {})
        .textures_delta
        .clear();
    let font = FontId::proportional(14.0);
    for symbol in icons::ALL {
        let covered = context.fonts_mut(|fonts| fonts.has_glyphs(&font, &symbol.to_string()));
        assert!(covered, "U+{:04X}", u32::from(symbol));
    }
}

/// The texts made by formatting, in the current language.
fn formatted_texts() -> Vec<String> {
    let mut texts_to_check = vec![
        texts::speaker_count(12),
        texts::port(45),
        texts::readout(-12.5, "dB SPL"),
        texts::status_line("1_7_3", &mask_serial(SIMULATED_SERIAL)),
        texts::serial_mismatch(&mask_serial(SIMULATED_SERIAL)),
        texts::describe_rejection(DeviceError::READ_ONLY),
        texts::describe_rejection(DeviceError::NOT_ACCEPTABLE),
        texts::describe_rejection(500),
    ];
    for error in [
        AddressError::Ipv4NotSupported,
        AddressError::MissingScope,
        AddressError::ScopeNotNumeric,
        AddressError::Invalid,
    ] {
        texts_to_check.push(texts::describe_address_error(&error));
    }
    for error in [
        ValueError::OutOfRange { min: 0.0, max: 1.0 },
        ValueError::NotAnOption,
        ValueError::NotAStep,
        ValueError::TooLong(52),
        ValueError::NotPrintableAscii,
        ValueError::WrongType,
    ] {
        texts_to_check.push(texts::describe_value_error(&error));
    }
    texts_to_check
}
