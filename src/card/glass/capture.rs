//! Copies the part of the desktop behind the card, so the glass has something
//! to bend. The card hides itself from the copy (`WDA_EXCLUDEFROMCAPTURE`),
//! otherwise it would refract its own image.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};

/// Hides (or shows again) the window in screenshots, recordings and screen shares.
pub fn exclude_from_capture(hwnd: HWND, on: bool) -> bool {
    unsafe { SetWindowDisplayAffinity(hwnd, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }).is_ok() }
}

/// Reuses one DIB section for every copy.
pub struct Grabber {
    mem: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Default for Grabber {
    fn default() -> Self {
        Grabber { mem: HDC::default(), bmp: HBITMAP::default(), old: HGDIOBJ::default(), bits: std::ptr::null_mut(), w: 0, h: 0 }
    }
}

impl Grabber {
    fn free(&mut self) {
        unsafe {
            if !self.mem.is_invalid() {
                SelectObject(self.mem, self.old);
                let _ = DeleteDC(self.mem);
            }
            if !self.bmp.is_invalid() {
                let _ = DeleteObject(self.bmp.into());
            }
        }
        // Field by field: assigning a whole new value would run `Drop` again.
        self.mem = HDC::default();
        self.bmp = HBITMAP::default();
        self.old = HGDIOBJ::default();
        self.bits = std::ptr::null_mut();
        (self.w, self.h) = (0, 0);
    }

    fn resize(&mut self, screen: HDC, w: i32, h: i32) -> bool {
        if (w, h) == (self.w, self.h) && !self.bits.is_null() {
            return true;
        }
        self.free();
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let Ok(bmp) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return false };
            let mem = CreateCompatibleDC(Some(screen));
            if mem.is_invalid() || bits.is_null() {
                let _ = DeleteObject(bmp.into());
                return false;
            }
            self.old = SelectObject(mem, bmp.into());
            self.mem = mem;
            self.bmp = bmp;
        }
        self.bits = bits as *mut u8;
        (self.w, self.h) = (w, h);
        true
    }

    /// The screen rectangle (physical pixels) as top-down BGRA; the alpha is junk.
    pub fn grab(&mut self, x: i32, y: i32, w: i32, h: i32) -> Option<&[u8]> {
        if w <= 0 || h <= 0 || w > 8192 || h > 8192 {
            return None;
        }
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return None;
            }
            let ok = self.resize(screen, w, h) && BitBlt(self.mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT).is_ok();
            ReleaseDC(None, screen);
            let _ = GdiFlush();
            ok.then(|| std::slice::from_raw_parts(self.bits, (w * h * 4) as usize))
        }
    }
}

impl Drop for Grabber {
    fn drop(&mut self) {
        self.free();
    }
}

/// The window's client area on screen, physical pixels: x, y, width, height.
pub fn client_rect(hwnd: HWND) -> Option<[i32; 4]> {
    let mut r = RECT::default();
    let mut origin = POINT::default();
    unsafe {
        GetClientRect(hwnd, &mut r).ok()?;
        ClientToScreen(hwnd, &mut origin).ok().ok()?;
    }
    Some([origin.x, origin.y, r.right - r.left, r.bottom - r.top])
}
