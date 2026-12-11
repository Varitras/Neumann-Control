//! Draws egui's tessellated output on the CPU and shows it with GDI, for Windows machines without
//! a graphics card (servers used over Remote Desktop, many virtual machines). There wgpu falls back
//! to Windows' software driver, which took about half a second per frame for the desk with moving
//! meters and kept most of the processor busy; here only the tiles that changed are drawn.

mod delivery;
mod draw;
#[cfg(windows)]
mod gdi;
mod raster;

use std::collections::HashMap;
use std::hash::Hash;
use std::time::Duration;

use epaint::textures::TexturesDelta;
use epaint::ClippedPrimitive;

pub use delivery::{ClipBox, Delivery};
pub use raster::{PixelRect, Raster, Textures};

/// Overrides the choice of renderer: `cpu` or `gpu`.
pub const RENDERER_VARIABLE: &str = "NEUMANN_CONTROL_RENDERER";
const FORCE_CPU: &str = "cpu";
const FORCE_GPU: &str = "gpu";
/// How soon a picture that did not reach the window (a disconnected session) is sent again.
const RETRY_AFTER: Duration = Duration::from_secs(1);

/// Whether to draw on the CPU instead of on the adapter wgpu picked. Only on Windows: GDI is how
/// the picture reaches the window, and elsewhere the system's own software driver stays.
pub fn wanted(adapter_is_software: bool) -> bool {
    cfg!(windows)
        && choose(
            adapter_is_software,
            std::env::var(RENDERER_VARIABLE).ok().as_deref(),
        )
}

fn choose(adapter_is_software: bool, setting: Option<&str>) -> bool {
    match setting {
        Some(FORCE_CPU) => true,
        Some(FORCE_GPU) => false,
        _ => adapter_is_software,
    }
}

/// What the caller has to ask the window for after a frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Repaint {
    Nothing,
    Now,
    After(Duration),
}

/// The pictures of all windows, `Window` naming each (egui's viewport id), with the textures they
/// share.
pub struct SoftwareRenderer<Window> {
    textures: Textures,
    windows: HashMap<Window, WindowPicture>,
}

impl<Window> Default for SoftwareRenderer<Window> {
    fn default() -> Self {
        Self {
            textures: Textures::default(),
            windows: HashMap::new(),
        }
    }
}

impl<Window: Hash + Eq> SoftwareRenderer<Window> {
    /// Windows may have dropped the window's content (a restore from the taskbar arrives as a
    /// resize), so the whole picture goes out with its next frame.
    pub fn content_may_be_lost(&mut self, window: Window) {
        self.windows.entry(window).or_default().delivery.forget();
    }

    /// Keeps the pictures of the windows `open` says are still there.
    pub fn retain(&mut self, open: impl Fn(&Window) -> bool) {
        self.windows.retain(|window, _| open(window));
    }

    #[expect(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        key: Window,
        window: &winit::window::Window,
        size: (u32, u32),
        pixels_per_point: f32,
        clear_color: [f32; 4],
        primitives: &[ClippedPrimitive],
        textures_delta: &mut TexturesDelta,
    ) -> Repaint {
        self.textures.update(textures_delta);
        let picture = self.windows.entry(key).or_default();
        let frame = Frame {
            size,
            pixels_per_point,
            clear_color,
            primitives,
        };
        let repaint = picture.paint(&self.textures, window, frame);
        self.textures.free(textures_delta);
        // Applied: the caller hands the same delta again until it is empty.
        textures_delta.clear();
        repaint
    }
}

struct Frame<'a> {
    size: (u32, u32),
    pixels_per_point: f32,
    clear_color: [f32; 4],
    primitives: &'a [ClippedPrimitive],
}

#[derive(Default)]
struct WindowPicture {
    raster: Raster,
    delivery: Delivery,
    hidden: bool,
}

impl WindowPicture {
    fn paint(
        &mut self,
        textures: &Textures,
        window: &winit::window::Window,
        frame: Frame<'_>,
    ) -> Repaint {
        // GDI drops what a window not yet shown is sent (eframe paints its first frame hidden).
        if window.is_visible() == Some(false) {
            self.delivery.forget();
            let first_hidden_frame = !self.hidden;
            self.hidden = true;
            return if first_hidden_frame {
                Repaint::Now
            } else {
                Repaint::Nothing
            };
        }
        self.hidden = false;
        let clear = frame
            .clear_color
            .map(|channel| (channel * 255.0).round() as u8);
        let (width, height) = frame.size;
        let changed = self.raster.paint(
            textures,
            width as usize,
            height as usize,
            frame.pixels_per_point,
            [clear[0], clear[1], clear[2]],
            frame.primitives,
        );
        if self.show(window, changed) {
            Repaint::Nothing
        } else {
            self.delivery.forget();
            Repaint::After(RETRY_AFTER)
        }
    }

    #[cfg(windows)]
    fn show(&mut self, window: &winit::window::Window, changed: Vec<PixelRect>) -> bool {
        let Some(context) = gdi::WindowContext::of(window) else {
            return false;
        };
        let whole = self.raster.whole();
        let rects = self.delivery.rects(changed, context.clip_box(), whole);
        rects
            .iter()
            .all(|rect| context.draw(self.raster.pixels(), whole.right, *rect))
    }

    #[cfg(not(windows))]
    fn show(&mut self, _window: &winit::window::Window, _changed: Vec<PixelRect>) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_software_adapter_gets_the_cpu_renderer_unless_told_otherwise() {
        assert!(choose(true, None));
        assert!(!choose(false, None));
        assert!(choose(false, Some(FORCE_CPU)));
        assert!(!choose(true, Some(FORCE_GPU)));
        assert!(choose(true, Some("something else")));
    }

    #[test]
    fn only_windows_draws_on_the_cpu() {
        assert_eq!(
            wanted(true),
            cfg!(windows) && std::env::var_os(RENDERER_VARIABLE).is_none()
        );
    }
}
