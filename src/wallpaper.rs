use image::{RgbImage, imageops};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn desktop() -> Option<RgbImage> {
    if cfg!(feature = "preview") {
        return None;
    }
    let mut path = [0u16; 1024];
    if unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as _,
            path.as_mut_ptr().cast(),
            0,
        )
    } == 0
    {
        return None;
    }
    let path = PathBuf::from(OsString::from_wide(
        &path[..path.iter().position(|v| *v == 0)?],
    ));
    if path.to_string_lossy().starts_with(r"\\") {
        return None;
    }
    let mut file = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    file.limits(limits);
    let source = file.decode().ok()?;
    Some(if source.width().max(source.height()) > 3840 {
        source.thumbnail(3840, 3840).into_rgb8()
    } else {
        source.into_rgb8()
    })
}

use super::{Settings, tint};
use eframe::egui::*;

#[derive(Default)]
pub struct Glass {
    source: Option<RgbImage>,
    original: Option<TextureHandle>,
    filtered: Option<(u8, TextureHandle)>,
    load: Option<std::sync::mpsc::Receiver<RgbImage>>,
}
fn texture(ctx: &Context, img: &RgbImage) -> TextureHandle {
    ctx.load_texture(
        "wallpaper",
        ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw()),
        TextureOptions::LINEAR,
    )
}
impl Glass {
    pub fn background(&mut self, ctx: &Context, s: &Settings, acrylic: bool) {
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(LayerId::background());
        let use_paper = s.wallpaper || !acrylic;
        if use_paper && self.load.is_none() && self.original.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            self.load = Some(rx);
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                let image = desktop().unwrap_or_else(|| {
                    RgbImage::from_fn(720, 440, |x, y| {
                        let t = (1. - y as f32 / 440.) * (0.6 + 0.4 * x as f32 / 720.);
                        image::Rgb([
                            (13. + 85. * t) as u8,
                            (26. + 112. * t) as u8,
                            (45. + 139. * t) as u8,
                        ])
                    })
                });
                let _ = tx.send(image);
                repaint.request_repaint();
            });
        }
        if let Some(rx) = &self.load
            && let Ok(img) = rx.try_recv()
        {
            self.original = Some(texture(ctx, &img));
            let w = img.width();
            let h = img.height();
            let scale = 540. / w.max(h) as f32;
            self.source = Some(imageops::thumbnail(
                &img,
                (w as f32 * scale).max(1.) as u32,
                (h as f32 * scale).max(1.) as u32,
            ));
            self.load = None;
        }
        if use_paper && let Some(orig) = &self.original {
            draw(&p, screen, orig, 0);
            if s.frost
                && s.blur > 0
                && self.filtered.as_ref().is_none_or(|(r, _)| *r != s.blur)
                && let Some(source) = &self.source
            {
                self.filtered = Some((
                    s.blur,
                    texture(ctx, &imageops::fast_blur(source, s.blur as f32 * 0.34)),
                ));
            }
            p.rect_filled(screen, 0, tint(5, 12, 24, 46));
        } else {
            p.rect_filled(screen, 0, tint(8, 15, 28, if acrylic { 50 } else { 255 }));
        }
    }
    pub fn panel(&self, p: &Painter, r: Rect, s: &Settings, acrylic: bool) {
        let radius = s.curve.min(40);
        if (s.wallpaper || !acrylic)
            && s.frost
            && s.blur > 0
            && let Some((_, img)) = &self.filtered
        {
            draw(p, r, img, radius);
        }
        p.rect_filled(
            r,
            radius,
            tint(8, 15, 26, (s.opacity.min(100) as f32 * 2.55) as u8),
        );
        let [red, g, b] = s.color;
        p.rect_filled(
            r,
            radius,
            tint(red, g, b, (s.tint.min(80) as f32 * 2.55) as u8),
        );
        p.rect_stroke(
            r,
            radius,
            Stroke::new(0.8_f32, Color32::from_white_alpha(26)),
            StrokeKind::Inside,
        );
    }
}
fn draw(p: &Painter, r: Rect, img: &TextureHandle, radius: u8) {
    let screen = p.ctx().content_rect();
    let size = img.size_vec2();
    let scale = (screen.width() / size.x).max(screen.height() / size.y);
    let bounds = Rect::from_center_size(screen.center(), size * scale);
    let uv = |point: Pos2| ((point - bounds.min) / bounds.size()).to_pos2();
    p.add(
        epaint::RectShape::filled(r, radius, Color32::WHITE)
            .with_texture(img.id(), Rect::from_min_max(uv(r.min), uv(r.max))),
    );
}
