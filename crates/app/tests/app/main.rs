//! All window tests in one binary: each test binary linked the whole egui/wgpu stack anew,
//! which was most of a mutation run's build time.

mod support;

mod clips;
mod compact;
mod design;
mod details;
mod eq;
mod glyphs;
mod groups;
mod help;
mod history;
mod labels;
mod menu_entry;
mod shortcuts;
mod signal_path;
#[cfg(windows)]
mod software_render_picture;
mod source_guards;
mod speakers;
mod state_history;
mod strip_layout;
mod system_audio;
mod views;
mod write_gestures;
mod write_messages;
