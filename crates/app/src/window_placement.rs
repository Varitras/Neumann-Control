//! Where the window reopens at the start: the saved geometry, or for a window still fitted to its
//! content only its place, moved onto a monitor that is still there (an undocked laptop would
//! otherwise open it off screen). A switch between desk and compact mode restores the window
//! through egui instead (`restore_window`, `restore_place`). All geometry values are physical
//! pixels.

use neumann_control_core::settings::{Design, WindowGeometry, WindowPosition};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::Window;

/// The smallest window in points. The desk's toolbar needs room for its buttons on the left
/// beside the right side's, with the average response time and "Dim" (at 480 points they ran
/// over each other); the compact mode's toolbar has no buttons on the left.
pub const DESK_MIN_SIZE: [f32; 2] = [660.0, 360.0];
pub const COMPACT_MIN_SIZE: [f32; 2] = [480.0, 360.0];
/// The plain design's rows are lower: two speakers need no more.
pub const PLAIN_COMPACT_MIN_SIZE: [f32; 2] = [480.0, 200.0];

/// The smallest window in points of the desk or the compact mode.
pub fn min_size(compact: bool, design: Design) -> [f32; 2] {
    match (compact, design) {
        (true, Design::Classic) => COMPACT_MIN_SIZE,
        (true, Design::Plain) => PLAIN_COMPACT_MIN_SIZE,
        (false, _) => DESK_MIN_SIZE,
    }
}

/// The main window's least size in screen pixels.
pub fn least_size(compact: bool, design: Design, pixels_per_point: f32) -> (f32, f32) {
    let [width, height] = min_size(compact, design);
    (width * pixels_per_point, height * pixels_per_point)
}
/// The window size in points of a mode that never had a window of its own.
pub const DESK_WINDOW_SIZE: [f32; 2] = [900.0, 600.0];
pub const COMPACT_WINDOW_SIZE: [f32; 2] = [640.0, 360.0];

pub fn first_window_size(compact: bool) -> [f32; 2] {
    if compact {
        COMPACT_WINDOW_SIZE
    } else {
        DESK_WINDOW_SIZE
    }
}

/// The monitors there are now, in physical pixels.
pub fn monitor_areas(window: &Window) -> Vec<MonitorArea> {
    window
        .available_monitors()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            MonitorArea {
                x: position.x as f32,
                y: position.y as f32,
                width: size.width as f32,
                height: size.height as f32,
            }
        })
        .collect()
}

/// Puts the window where `saved` says, fitted onto the monitors there are now. Set in physical
/// pixels once the window exists: points need the scale, which is known only on a monitor.
pub fn place_window(window: &Window, saved: WindowGeometry, compact: bool, design: Design) {
    let scale = window.scale_factor() as f32;
    let geometry = fit_into(
        saved,
        &monitor_areas(window),
        least_size(compact, design, scale),
    );
    log::debug!("placing the window: saved {saved:?}, asked {geometry:?} at scale {scale}");
    window.set_outer_position(PhysicalPosition::new(geometry.x, geometry.y));
    // The size granted arrives as a resize event like any other.
    let _ = window.request_inner_size(PhysicalSize::new(geometry.width, geometry.height));
    // A new window is not maximized: under Wayland "not maximized" told anyway brought the
    // compositor's size back over the one just asked for.
    if geometry.maximized {
        window.set_maximized(true);
    }
}

/// Moves a window that is still fitted to its content to where it stood; its size stays the
/// fit's.
pub fn place_fitted_window(window: &Window, place: WindowPosition, compact: bool, design: Design) {
    let scale = window.scale_factor() as f32;
    let (width, height) = least_size(compact, design, scale);
    let saved = WindowGeometry {
        x: place.x,
        y: place.y,
        width,
        height,
        maximized: false,
    };
    let geometry = fit_into(saved, &monitor_areas(window), (width, height));
    log::debug!("placing the fitted window: saved {place:?}, asked {geometry:?}");
    window.set_outer_position(PhysicalPosition::new(geometry.x, geometry.y));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The saved geometry on the monitor holding its centre, else on the first monitor; shrunk to
/// that monitor but never below `min_size`. Without monitors (none could be listed) the saved
/// geometry is used as it is.
pub fn fit_into(
    saved: WindowGeometry,
    monitors: &[MonitorArea],
    min_size: (f32, f32),
) -> WindowGeometry {
    let Some(first) = monitors.first() else {
        return saved;
    };
    let centre_x = saved.x + saved.width / 2.0;
    let centre_y = saved.y + saved.height / 2.0;
    let monitor = monitors
        .iter()
        .find(|monitor| monitor.contains(centre_x, centre_y))
        .unwrap_or(first);
    let width = saved.width.min(monitor.width).max(min_size.0);
    let height = saved.height.min(monitor.height).max(min_size.1);
    WindowGeometry {
        x: clamp_start(saved.x, monitor.x, monitor.width, width),
        y: clamp_start(saved.y, monitor.y, monitor.height, height),
        width,
        height,
        maximized: saved.maximized,
    }
}

impl MonitorArea {
    fn contains(&self, x: f32, y: f32) -> bool {
        let inside_x = x >= self.x && x < self.x + self.width;
        let inside_y = y >= self.y && y < self.y + self.height;
        inside_x && inside_y
    }
}

/// Keeps the window inside the monitor along one axis; a window longer than the monitor
/// (the minimum size wins) starts at the monitor's edge.
fn clamp_start(start: f32, monitor_start: f32, monitor_length: f32, window_length: f32) -> f32 {
    let last_start = monitor_start + monitor_length - window_length;
    if last_start < monitor_start {
        return monitor_start;
    }
    start.clamp(monitor_start, last_start)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN_SIZE: (f32, f32) = (COMPACT_MIN_SIZE[0], COMPACT_MIN_SIZE[1]);
    const LAPTOP: MonitorArea = MonitorArea {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    const DOCKED: MonitorArea = MonitorArea {
        x: 1920.0,
        y: 0.0,
        width: 2560.0,
        height: 1440.0,
    };

    fn geometry(x: f32, y: f32, width: f32, height: f32) -> WindowGeometry {
        WindowGeometry {
            x,
            y,
            width,
            height,
            maximized: false,
        }
    }

    #[test]
    fn a_window_on_a_present_monitor_stays_where_it_was() {
        let saved = geometry(2100.0, 100.0, 900.0, 600.0);
        assert_eq!(fit_into(saved, &[LAPTOP, DOCKED], MIN_SIZE), saved);
    }

    #[test]
    fn a_window_on_a_monitor_that_is_gone_moves_onto_the_first_one() {
        let saved = geometry(2100.0, 100.0, 900.0, 600.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP], MIN_SIZE),
            geometry(1020.0, 100.0, 900.0, 600.0)
        );
    }

    #[test]
    fn a_window_hanging_over_the_edge_is_pulled_in() {
        let saved = geometry(-300.0, 900.0, 900.0, 600.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP], MIN_SIZE),
            geometry(0.0, 480.0, 900.0, 600.0)
        );
    }

    #[test]
    fn a_window_larger_than_its_monitor_shrinks_but_not_below_the_minimum() {
        let small = MonitorArea {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 800.0,
        };
        let saved = geometry(0.0, 0.0, 3000.0, 2000.0);
        assert_eq!(
            fit_into(saved, &[small], MIN_SIZE),
            geometry(0.0, 0.0, 480.0, 800.0)
        );
    }

    #[test]
    fn the_least_size_is_in_pixels_of_the_scale() {
        assert_eq!(least_size(false, Design::Classic, 1.5), (990.0, 540.0));
        assert_eq!(least_size(true, Design::Classic, 2.0), (960.0, 720.0));
        assert_eq!(least_size(true, Design::Plain, 2.0), (960.0, 400.0));
    }

    #[test]
    fn a_first_window_is_no_smaller_than_its_mode_allows() {
        for (compact, design) in [
            (false, Design::Classic),
            (true, Design::Classic),
            (false, Design::Plain),
            (true, Design::Plain),
        ] {
            let [width, height] = first_window_size(compact);
            let [least_width, least_height] = min_size(compact, design);
            let enough = width >= least_width && height >= least_height;
            assert!(enough, "{compact} {design:?}");
        }
    }

    /// The monitor is the one under the window's centre, not under its corner.
    #[test]
    fn the_monitor_is_chosen_by_the_window_centre() {
        // Corner on the laptop, centre on the docked monitor: pulled onto the docked one.
        let saved = geometry(1500.0, 100.0, 1000.0, 600.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP, DOCKED], MIN_SIZE),
            geometry(1920.0, 100.0, 1000.0, 600.0)
        );
        // Centre still on the laptop: kept there.
        let saved = geometry(1000.0, 100.0, 1000.0, 600.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP, DOCKED], MIN_SIZE),
            geometry(920.0, 100.0, 1000.0, 600.0)
        );
        let below = MonitorArea {
            x: 0.0,
            y: 1080.0,
            width: 1920.0,
            height: 1440.0,
        };
        let saved = geometry(100.0, 800.0, 900.0, 1000.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP, below], MIN_SIZE),
            geometry(100.0, 1080.0, 900.0, 1000.0)
        );
        let saved = geometry(100.0, 400.0, 900.0, 1000.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP, below], MIN_SIZE),
            geometry(100.0, 80.0, 900.0, 1000.0)
        );
    }

    /// A centre exactly on the border between two monitors belongs to the one starting there.
    #[test]
    fn a_centre_on_the_border_belongs_to_the_next_monitor() {
        let saved = geometry(1470.0, 100.0, 900.0, 600.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP, DOCKED], MIN_SIZE),
            geometry(1920.0, 100.0, 900.0, 600.0)
        );
        let below = MonitorArea {
            x: 0.0,
            y: 1080.0,
            width: 1920.0,
            height: 1440.0,
        };
        let saved = geometry(100.0, 780.0, 900.0, 600.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP, below], MIN_SIZE),
            geometry(100.0, 1080.0, 900.0, 600.0)
        );
    }

    /// Right of every monitor: the first one, not the last.
    #[test]
    fn a_centre_beyond_every_monitor_goes_to_the_first() {
        let saved = geometry(6000.0, 100.0, 900.0, 600.0);
        assert_eq!(
            fit_into(saved, &[LAPTOP, DOCKED], MIN_SIZE),
            geometry(1020.0, 100.0, 900.0, 600.0)
        );
    }

    #[test]
    fn without_monitors_the_saved_geometry_is_kept() {
        let saved = geometry(-5000.0, -5000.0, 900.0, 600.0);
        assert_eq!(fit_into(saved, &[], MIN_SIZE), saved);
    }
}
