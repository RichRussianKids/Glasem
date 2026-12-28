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
    Some(file.decode().ok()?.thumbnail(560, 560).into_rgb8())
}

pub struct Wallpaper {
    pixels: Vec<u8>,
    info: BITMAPINFO,
}
impl Wallpaper {
    pub fn load() -> Self {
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
        let (w, h) = photo.dimensions();
        let blurred = imageops::fast_blur(&photo, w.max(h) as f32 / 64.);
        let pixels = blurred
            .pixels()
            .flat_map(|p| [p[2], p[1], p[0], 255])
            .collect();
        let info = BITMAPINFO {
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
        Self { pixels, info }
    }
    pub fn draw(&self, hwnd: HWND, dc: HDC) {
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
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, std::ptr::null_mut());
            StretchDIBits(
                dc,
                (area.left + area.right - dw) / 2 - origin.x,
                (area.top + area.bottom - dh) / 2 - origin.y,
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
