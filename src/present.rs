use eframe::{
    egui::*,
    glow::{self, HasContext},
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::Arc,
};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: i32,
    height: i32,
}
impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: all objects belong to this UI thread. Deselect before deletion.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
impl Surface {
    fn new(width: i32, height: i32) -> Option<Self> {
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // Positive height gives the same bottom-up row order as glReadPixels.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &header, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }
    fn present(&mut self, hwnd: HWND, gl: &glow::Context) {
        let size = SIZE {
            cx: self.width,
            cy: self.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            BlendFlags: 0,
        };
        // SAFETY: the tightly packed 32-bit bitmap is selected into this private DC.
        // Read only the client framebuffer, never other windows or the screen.
        unsafe {
            GdiFlush();
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
            gl.pixel_store_i32(glow::PACK_ROW_LENGTH, 0);
            gl.pixel_store_i32(glow::PACK_SKIP_ROWS, 0);
            gl.pixel_store_i32(glow::PACK_SKIP_PIXELS, 0);
            let bytes =
                std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize);
            gl.read_pixels(
                0,
                0,
                self.width,
                self.height,
                glow::BGRA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(bytes)),
            );
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            if style & WS_EX_LAYERED as i32 == 0 {
                SetWindowLongW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
            }
            if UpdateLayeredWindow(
                hwnd,
                null_mut(),
                null(),
                &size,
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                SetWindowLongW(hwnd, GWL_EXSTYLE, style & !(WS_EX_LAYERED as i32));
            }
        }
    }
}
thread_local! {static SURFACE:RefCell<Option<Surface>>=const{RefCell::new(None)};}
pub fn schedule(ctx: &Context, frame: &eframe::Frame, rect: Rect) {
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let window = win.hwnd.get();
    let cb = eframe::egui_glow::CallbackFn::new(move |info, painter| {
        let [w, h] = info.screen_size_px.map(|s| s as i32);
        let hwnd = window as HWND;
        if w <= 0
            || h <= 0
            || i64::from(w) * i64::from(h) > 33_554_432
            || unsafe { IsIconic(hwnd) } != 0
        {
            return;
        }
        let mut current = RECT::default();
        // Never roll back an interactive resize with a stale frame.
        if unsafe { GetClientRect(hwnd, &mut current) } == 0
            || current.right != w
            || current.bottom != h
        {
            return;
        }
        SURFACE.with_borrow_mut(|slot| {
            if slot.as_ref().is_none_or(|s| s.width != w || s.height != h) {
                *slot = Surface::new(w, h);
            }
            if let Some(s) = slot {
                s.present(hwnd, painter.gl());
            }
        });
    });
    ctx.layer_painter(LayerId::new(Order::Debug, Id::new("present")))
        .add(PaintCallback {
            rect,
            callback: Arc::new(cb),
        });
}
