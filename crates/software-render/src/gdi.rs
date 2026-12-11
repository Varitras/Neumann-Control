use std::ffi::c_void;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    GetClipBox, GetDC, ReleaseDC, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HDC, SRCCOPY,
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::delivery::ClipBox;
use crate::raster::PixelRect;

const BITS_PER_PIXEL: u16 = 32;

/// The window's device context, released when dropped.
pub struct WindowContext {
    window: *mut c_void,
    context: HDC,
}

impl WindowContext {
    pub fn of(window: &winit::window::Window) -> Option<Self> {
        let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        let window = handle.hwnd.get() as *mut c_void;
        // SAFETY: `window` is the live window winit hands out; a null result is checked.
        let context = unsafe { GetDC(window) };
        (!context.is_null()).then_some(Self { window, context })
    }

    pub fn clip_box(&self) -> ClipBox {
        // SAFETY: an all-zero RECT is valid, and the context is open until `drop`.
        let mut rect: RECT = unsafe { core::mem::zeroed() };
        unsafe { GetClipBox(self.context, &mut rect) };
        ClipBox {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }

    /// Copies `rect` of `pixels` (rows of `width` pixels, 0x00RRGGBB) into the window.
    pub fn draw(&self, pixels: &[u32], width: usize, rect: PixelRect) -> bool {
        let rows = rect.bottom - rect.top;
        let columns = rect.right - rect.left;
        if rows == 0 || columns == 0 {
            return true;
        }
        let band = &pixels[rect.top * width..rect.bottom * width];
        // SAFETY: an all-zero header is valid before its fields are set.
        let mut info: BITMAPINFO = unsafe { core::mem::zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Negative: the rows run top-down, as in `pixels`.
            biHeight: -(rows as i32),
            biPlanes: 1,
            biBitCount: BITS_PER_PIXEL,
            biCompression: BI_RGB,
            ..info.bmiHeader
        };
        // SAFETY: the header describes `band` exactly (`rows` rows of `width` 32-bit pixels), and
        // the source rectangle lies inside it.
        let lines = unsafe {
            StretchDIBits(
                self.context,
                rect.left as i32,
                rect.top as i32,
                columns as i32,
                rows as i32,
                rect.left as i32,
                0,
                columns as i32,
                rows as i32,
                band.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            )
        };
        lines != 0
    }
}

impl Drop for WindowContext {
    fn drop(&mut self) {
        // SAFETY: the context came from `GetDC` for this window and is released once.
        unsafe { ReleaseDC(self.window, self.context) };
    }
}
