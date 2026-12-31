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
            if SetWindowSubclass(hwnd, after_swap, 2, 0) == 0
                || PostMessageW(hwnd, SUBMIT, 0, 0) == 0
            {
                self.submit(hwnd);
            }
        }
    }
    unsafe fn submit(&self, hwnd: HWND) {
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

        unsafe {
            let mut client = RECT::default();
            if IsIconic(hwnd) != 0
                || GetClientRect(hwnd, &mut client) == 0
                || client.right != self.width
                || client.bottom != self.height
            {
                return;
            }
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
                    crate::health::submit_failed();
                    crate::backdrop::raw_accent(hwnd, false);
                }
            }
        }
    }
}
thread_local! {static SURFACE:RefCell<Option<Surface>>=const{RefCell::new(None)};}
const SUBMIT: u32 = WM_APP + 0x3f1;
type Handler = unsafe extern "system" fn(HWND, u32, usize, isize, usize, usize) -> isize;
#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(h: HWND, handler: Handler, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(h: HWND, handler: Handler, id: usize) -> i32;
    fn DefSubclassProc(h: HWND, msg: u32, w: usize, l: isize) -> isize;
}
// A driver buffer swap can overwrite the layered surface. Publish on the UI
// thread once GL has returned to the native message loop.
unsafe extern "system" fn after_swap(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    unsafe {
        crate::notify::handle(msg, l);
        if matches!(
            msg,
            WM_DISPLAYCHANGE | WM_DWMCOMPOSITIONCHANGED | WM_POWERBROADCAST
        ) {
            crate::health::display_changed();
        }
        if msg == SUBMIT {
            let _ = SURFACE.try_with(|s| {
                if let Ok(current) = s.try_borrow()
                    && let Some(bitmap) = current.as_ref()
                {
                    bitmap.submit(h);
                }
            });
            return 0;
        }
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(h, after_swap, 2);
        }
        DefSubclassProc(h, msg, w, l)
    }
}
thread_local! {static MASK:RefCell<(isize,Vec<[i32;5]>)>=const{RefCell::new((0,Vec::new()))};}
pub fn shape(
    ctx: &Context,
    frame: &eframe::Frame,
    panels: &[Rect],
    controls: Rect,
    player: Option<Rect>,
    corner: f32,
) {
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get();
    let scale = ctx.pixels_per_point();
    let mut mask = crate::air::regions(panels, corner, scale);
    if !mask.is_empty() {
        mask.extend(crate::air::regions(&[controls], 12., scale));
        if std::env::args().any(|a| a == "--demo") {
            mask.extend(crate::air::regions(
                &[Rect::from_center_size(pos2(47., 19.), vec2(72., 23.))],
                10.,
                scale,
            ));
        }
        if let Some(r) = player {
            mask.extend(crate::air::regions(&[r], 0., scale));
        }
        let overlays = overlay_rects(ctx, panels, corner);
        mask.extend(crate::air::regions(&overlays, 6., scale));
        mask.sort_unstable();
        mask.dedup();
    }
    let unchanged = MASK.with_borrow(|(prev, old)| *prev == hwnd && *old == mask);
    if unchanged {
        return;
    }
    let accepted = if mask.is_empty() {
        unsafe { SetWindowRgn(hwnd as HWND, null_mut(), 1) != 0 }
    } else {
        crate::air::clip(hwnd as HWND, &mask)
    };
    if accepted {
        MASK.with_borrow_mut(|m| *m = (hwnd, mask));
    }
}
pub fn reset(frame: &eframe::Frame) {
    if let Ok(handle) = frame.window_handle()
        && let RawWindowHandle::Win32(win) = handle.as_raw()
    {
        let h = win.hwnd.get() as HWND;
        SURFACE.with_borrow_mut(|s| *s = None);
        MASK.with_borrow_mut(|m| m.0 = 0);
        unsafe {
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            SetWindowLongW(h, GWL_EXSTYLE, style & !(WS_EX_LAYERED as i32));
            SetWindowLongW(h, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
        }
    }
}

// Keep alpha independent of the window pixel format negotiated by the driver.
struct Target {
    fb: glow::Framebuffer,
    rb: glow::Renderbuffer,
    size: [i32; 2],
}
thread_local! {static TARGET:RefCell<Option<Target>>=const{RefCell::new(None)};}
pub fn begin(ctx: &Context) {
    let cb = eframe::egui_glow::CallbackFn::new(|info, painter| {
        let gl = painter.gl();
        let size = info.screen_size_px.map(|v| v as i32);
        let [w, h] = size;
        if w < 1 || h < 1 || w as i64 * h as i64 > 33_554_432 {
            return;
        }
        TARGET.with_borrow_mut(|slot| unsafe {
            if slot.as_ref().is_some_and(|t| t.size != size)
                && let Some(t) = slot.take()
            {
                gl.delete_framebuffer(t.fb);
                gl.delete_renderbuffer(t.rb);
            }
            if slot.is_none() {
                let Ok(fb) = gl.create_framebuffer() else {
                    return;
                };
                let Ok(rb) = gl.create_renderbuffer() else {
                    gl.delete_framebuffer(fb);
                    return;
                };
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb));
                gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, w, h);
                gl.bind_renderbuffer(glow::RENDERBUFFER, None);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::RENDERBUFFER,
                    Some(rb),
                );
                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, painter.intermediate_fbo());
                    gl.delete_framebuffer(fb);
                    gl.delete_renderbuffer(rb);
                    return;
                }
                *slot = Some(Target { fb, rb, size });
            }
            if let Some(t) = slot {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.fb));
                gl.disable(glow::SCISSOR_TEST);
                gl.color_mask(true, true, true, true);
                gl.clear_color(0., 0., 0., 0.);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
        });
    });
    ctx.layer_painter(LayerId::background()).add(PaintCallback {
        rect: ctx.content_rect(),
        callback: Arc::new(cb),
    });
}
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
        let gl = painter.gl();
        let original = painter.intermediate_fbo();
        let bound =
            TARGET.with_borrow(|slot| slot.as_ref().filter(|t| t.size == [w, h]).map(|t| t.fb));
        if let Some(fb) = bound {
            unsafe {
                gl.disable(glow::SCISSOR_TEST);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fb));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, original);
                gl.blit_framebuffer(
                    0,
                    0,
                    w,
                    h,
                    0,
                    0,
                    w,
                    h,
                    glow::COLOR_BUFFER_BIT,
                    glow::NEAREST,
                );
                gl.bind_framebuffer(glow::FRAMEBUFFER, original);
            }
        }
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
                unsafe {
                    if let Some(fb) = bound {
                        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fb));
                    }
                    s.present(hwnd, gl);
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, original);
                }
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

fn overlay_rects(ctx: &Context, panels: &[Rect], corner: f32) -> Vec<Rect> {
    // Context access inside memory() would recursively lock egui when an overlay appears.
    let screen = ctx.content_rect();
    ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|layer| layer.order != Order::Background)
            .filter_map(|layer| m.area_rect(layer.id))
            .map(|r| r.expand(1.).intersect(screen))
            .filter(|r| {
                r.is_positive()
                    && !panels
                        .iter()
                        .any(|panel| panel.shrink(corner).contains_rect(*r))
            })
            .collect::<Vec<_>>()
    })
}
#[test]
fn popup_inside_gap_is_not_clipped_or_deadlocked() {
    let ctx = Context::default();
    for _ in 0..3 {
        let _ = ctx.run(Default::default(), |ctx| {
            Area::new(Id::new("popup-test"))
                .order(Order::Foreground)
                .fixed_pos(pos2(40., 40.))
                .show(ctx, |ui| {
                    ui.set_min_size(vec2(140., 100.));
                    ui.label("Test");
                });
        });
    }
    let rects = overlay_rects(
        &ctx,
        &[Rect::from_min_size(Pos2::ZERO, vec2(55., 800.))],
        10.,
    );
    assert!(rects.iter().any(|r| r.contains(pos2(80., 80.))));
}
