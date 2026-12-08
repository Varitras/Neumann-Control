//! The app's one-line text field.

use eframe::egui::{Align2, TextBuffer, TextEdit};

/// egui's one-line field with its text centred in the frame: egui puts the text at the top of its
/// frame, which in 0.37 was as high as a button and sat the text and the cursor above the middle.
pub fn text_field(text: &mut dyn TextBuffer) -> TextEdit<'_> {
    TextEdit::singleline(text).align(Align2::LEFT_CENTER)
}
