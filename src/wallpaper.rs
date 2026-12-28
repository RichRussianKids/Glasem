//! Render a local, blurred desktop background in the parent window. Never
//! expose the wallpaper file, its path or its pixels to the web document.
use image::{RgbImage, imageops};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

fn desktop() -> Option<RgbImage> {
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

pub struct Wallpaper {
    original: RgbImage,
    small: RgbImage,
    pixels: Vec<u8>,
    info: BITMAPINFO,
}
impl Wallpaper {
    pub fn load(radius: u32) -> Self {
        let photo = desktop().unwrap_or_else(|| {
            RgbImage::from_fn(400, 250, |x, y| {
                let t = (1. - y as f32 / 250.) * (0.62 + 0.38 * x as f32 / 400.);
                image::Rgb([
                    (17. + 112. * t) as _,
                    (31. + 117. * t) as _,
                    (32. + 136. * t) as _,
                ])
            })
        });
        let scale = 640. / photo.width().max(photo.height()) as f32;
        let small = imageops::thumbnail(
            &photo,
            ((photo.width() as f32 * scale) as u32).max(1),
            ((photo.height() as f32 * scale) as u32).max(1),
        );
        let mut result = Self {
            original: photo,
            small,
            pixels: Vec::new(),
            info: BITMAPINFO::default(),
        };
        result.set_radius(radius);
        result
    }
    pub fn set_radius(&mut self, radius: u32) {
        let blurred;
        let source = if radius == 0 {
            &self.original
        } else {
            blurred = imageops::fast_blur(&self.small, radius.min(48) as f32 * 0.4);
            &blurred
        };
        let (w, h) = source.dimensions();
        self.pixels = source
            .pixels()
            .flat_map(|p| [p[2], p[1], p[0], 255])
            .collect();
        self.info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
    }
    fn placement(&self, hwnd: HWND) -> [i32; 4] {
        unsafe {
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            );
            let area = monitor.rcMonitor;
            let mut origin = POINT::default();
            ClientToScreen(hwnd, &mut origin);
            let w = self.info.bmiHeader.biWidth;
            let h = -self.info.bmiHeader.biHeight;
            let scale = ((area.right - area.left) as f64 / w as f64)
                .max((area.bottom - area.top) as f64 / h as f64);
            let dw = (scale * w as f64).ceil() as i32;
            let dh = (scale * h as f64).ceil() as i32;
            [
                (area.left + area.right - dw) / 2 - origin.x,
                (area.top + area.bottom - dh) / 2 - origin.y,
                dw.max(1),
                dh.max(1),
            ]
        }
    }
    pub fn edge_sampler(&self, hwnd: HWND, tint: u32) -> impl Fn(i32, i32) -> [u8; 3] + '_ {
        let [left, top, dw, dh] = self.placement(hwnd);
        let width = self.info.bmiHeader.biWidth;
        let height = -self.info.bmiHeader.biHeight;
        let [strength, red, green, blue] = tint.to_be_bytes();
        move |x, y| {
            let col = ((x - left) * width / dw).clamp(0, width - 1);
            let row = ((y - top) * height / dh).clamp(0, height - 1);
            let index = ((row * width + col) * 4) as usize;
            let blend = |i: usize, base: u32, color: u8| {
                let bg = (self.pixels[index + i] as u32 * 76 + base * 24) / 100;
                let weight = strength.min(80) as u32;
                ((bg * (100 - weight) + (color as u32) * weight) / 100) as u8
            };
            [blend(2, 5, red), blend(1, 9, green), blend(0, 13, blue)]
        }
    }
    pub fn draw(&self, hwnd: HWND, dc: HDC) {
        let [left, top, dw, dh] = self.placement(hwnd);
        let w = self.info.bmiHeader.biWidth;
        let h = -self.info.bmiHeader.biHeight;
        unsafe {
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, std::ptr::null_mut());
            StretchDIBits(
                dc,
                left,
                top,
                dw,
                dh,
                0,
                0,
                w,
                h,
                self.pixels.as_ptr().cast(),
                &self.info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}
