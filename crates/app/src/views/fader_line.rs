//! The faders of the desk on one line, as on a mixing desk, so levels compare at a glance: every
//! strip notes how far down its fader starts, and the next frame moves all of them down to the
//! lowest. A strip with fewer controls above its fader (group, master) gets the room above it; a
//! speaker's strip whose fader was moved up leaves the line and stands where it was put.

use eframe::egui::{Id, Ui};

const LINE_ID: &str = "fader_line";

#[derive(Clone, Copy, Default)]
struct Line {
    pass: u64,
    /// The lowest fader start of the pass being drawn, below its strip's top.
    lowest_now: f32,
    /// The lowest of the pass before, which the faders line up to.
    lowest_before: f32,
}

/// Call right before a strip draws its fader; `strip_top` is where the strip's content starts. A
/// strip that does not `join` the line neither moves nor moves the others.
pub fn align(ui: &mut Ui, strip_top: f32, join: bool) {
    if !join {
        return;
    }
    let natural = ui.cursor().top() - strip_top;
    let pass = ui.ctx().cumulative_pass_nr();
    let id = Id::unique(LINE_ID);
    let target = ui.ctx().data_mut(|data| {
        let line = data.get_temp_mut_or_default::<Line>(id);
        if line.pass != pass {
            line.lowest_before = line.lowest_now;
            line.lowest_now = 0.0;
            line.pass = pass;
        }
        line.lowest_now = line.lowest_now.max(natural);
        line.lowest_before
    });
    if target > natural {
        ui.add_space(target - natural);
    }
}
