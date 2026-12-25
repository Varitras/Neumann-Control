//! The second design: chosen in the settings, with the same speakers, gestures and layouts as the
//! classic one.

use crate::support::*;
use egui_kittest::kittest::Queryable;
use neumann_control_app::texts;
use neumann_control_core::settings::{self, Design, WindowPosition, SETTINGS_FILE};
use neumann_control_core::simulator::SimulatedModel;

/// The other design's strips are wider or narrower: with the old size kept, the window would cut
/// them off or stand half empty.
#[test]
fn another_design_is_saved_and_the_window_fitted_anew_where_it_stands() {
    let (_simulator, directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::SETTINGS.get()).click();
    harness.run_steps(3);
    harness.get_by_label(texts::DESIGN_PLAIN.get()).click();
    harness.run_steps(6);
    let stored = settings::load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(stored.desk.design, Design::Plain);
    assert_eq!(stored.window, None, "the size of the other design");
    let place = WindowPosition {
        x: SAVED_WINDOW.x,
        y: SAVED_WINDOW.y,
    };
    assert_eq!(stored.window_place, Some(place));
}
