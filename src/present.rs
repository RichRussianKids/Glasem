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
            let submit = || {
                UpdateLayeredWindow(
                    hwnd,
                    null_mut(),
                    null(),
                    &size,
                    self.dc,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                )
            };
            if submit() == 0 {
                // A constant-alpha override prevents per-pixel updates until the style is reset.
                SetWindowLongW(hwnd, GWL_EXSTYLE, style & !(WS_EX_LAYERED as i32));
                SetWindowLongW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
                if submit() == 0 {
                    crate::backdrop::raw_accent(hwnd, true);
                }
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
    let repaint = ctx.clone();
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
            repaint.request_repaint_after(std::time::Duration::from_millis(32));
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

pub fn popup(ui: &mut Ui, prefs: ([u8; 3], u8, u8), content: impl FnOnce(&mut Ui)) {
    let slot = ui.painter().add(Shape::Noop);
    let [r, g, b] = prefs.0;
    let frame = Frame::NONE
        .inner_margin(8)
        .corner_radius(16)
        .fill(crate::tint(r, g, b, prefs.1))
        .stroke(Stroke::new(1_f32, crate::white(22)));
    let out = frame.show(ui, |ui| {
        ui.set_width(246.);
        ui.spacing_mut().item_spacing.y = 2.;
        ui.spacing_mut().interact_size.y = 34.;
        ui.style_mut()
            .text_styles
            .insert(TextStyle::Button, crate::font(15., false));
        ui.visuals_mut().widgets.hovered.corner_radius = CornerRadius::same(9);
        ui.visuals_mut().widgets.hovered.weak_bg_fill = crate::white(22);
        ui.spacing_mut().button_padding = vec2(10., 7.);
        ui.style_mut().visuals.button_frame = false;
        ui.with_layout(Layout::top_down_justified(Align::LEFT), content);
    });
    let rect = out.response.rect;
    let radius = prefs.2.min(32);
    if radius == 0 {
        return;
    }
    let cb = eframe::egui_glow::CallbackFn::new(move |info, painter| {
        let vp = info.viewport_in_pixels();
        let (x, y, w, h) = (vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px);
        if w < 4 || h < 4 || w as i64 * h as i64 > 2_000_000 {
            return;
        }
        let gl = painter.gl();
        // Only sample the already painted area of this client, before the popup text is drawn.
        unsafe {
            let mut raw = vec![0u8; (w * h * 4) as usize];
            gl.read_pixels(
                x,
                y,
                w,
                h,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut raw)),
            );
            let Some(img) = image::RgbaImage::from_raw(w as u32, h as u32, raw) else {
                return;
            };
            let mut blurred =
                image::imageops::fast_blur(&img, radius as f32 * info.pixels_per_point);
            let edge = (16. * info.pixels_per_point).min(w.min(h) as f32 / 2.);
            for j in 0..edge.ceil() as u32 {
                for i in 0..edge.ceil() as u32 {
                    let alpha = (edge - (edge - j as f32 - 0.5).hypot(edge - i as f32 - 0.5) + 0.5)
                        .clamp(0., 1.);
                    for xx in [i, w as u32 - 1 - i] {
                        for yy in [j, h as u32 - 1 - j] {
                            let src = img.get_pixel(xx, yy);
                            let dst = blurred.get_pixel_mut(xx, yy);
                            for k in 0..4 {
                                dst[k] =
                                    (src[k] as f32 * (1. - alpha) + dst[k] as f32 * alpha) as u8;
                            }
                        }
                    }
                }
            }
            let old = gl.get_parameter_framebuffer(glow::READ_FRAMEBUFFER_BINDING);
            let binding = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
            let Ok(tex) = gl.create_texture() else { return };
            let Ok(fb) = gl.create_framebuffer() else {
                gl.delete_texture(tex);
                return;
            };
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                w,
                h,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(blurred.as_raw())),
            );
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fb));
            gl.framebuffer_texture_2d(
                glow::READ_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(tex),
                0,
            );
            if gl.check_framebuffer_status(glow::READ_FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE {
                gl.blit_framebuffer(
                    0,
                    0,
                    w,
                    h,
                    x,
                    y,
                    x + w,
                    y + h,
                    glow::COLOR_BUFFER_BIT,
                    glow::NEAREST,
                );
            }
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, old);
            gl.bind_texture(glow::TEXTURE_2D, binding);
            gl.delete_framebuffer(fb);
            gl.delete_texture(tex);
        }
    });
    ui.painter().set(
        slot,
        PaintCallback {
            rect,
            callback: Arc::new(cb),
        },
    );
}
