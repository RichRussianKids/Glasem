//! Win32 regions have binary coverage. Keep solid pixels in the WebView
//! window and composite fractional edge pixels on a click-through layer.
use std::cell::Cell;
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::w,
};
thread_local! {static LAYER:Cell<HWND>=const{Cell::new(null_mut())};}

pub fn follow(hwnd: HWND) {
    let layer = LAYER.get();
    if layer.is_null() {
        return;
    }
    unsafe {
        let mut pos = POINT::default();
        ClientToScreen(hwnd, &mut pos);
        SetWindowPos(
            layer,
            null_mut(),
            pos.x,
            pos.y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn coverage(r: i32, x: i32, y: i32) -> u32 {
    // Integrate the segment of the circle inside this pixel. Near a tangent
    // the centre-distance approximation leaves a visible stair step.
    let (a, b) = (r - x, r - y);
    if a * a + b * b <= r * r {
        return 255;
    }
    if (a - 1) * (a - 1) + (b - 1) * (b - 1) >= r * r {
        return 0;
    }
    let mut area = 0.;
    for i in 0..16 {
        let dy = b as f64 - (i as f64 + 0.5) / 16.;
        let extent = ((r * r) as f64 - dy * dy).max(0.).sqrt();
        area += (extent + 1. - a as f64).clamp(0., 1.);
    }
    (area * 255. / 16.).round() as u32
}
pub fn apply(
    hwnd: HWND,
    width: i32,
    height: i32,
    panes: &[[i32; 4]],
    radius: i32,
    sample: impl Fn(i32, i32) -> [u8; 3],
) {
    unsafe {
        let mut layer = LAYER.get();
        if layer.is_null() {
            layer = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                hwnd,
                null_mut(),
                null_mut(),
                null(),
            );
            LAYER.set(layer);
        }
        let mut pos = POINT::default();
        ClientToScreen(hwnd, &mut pos);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(dc);
            return;
        }
        let old = SelectObject(dc, dib);
        let pixels =
            std::slice::from_raw_parts_mut(bits.cast::<u32>(), width as usize * height as usize);
        pixels.fill(0);
        let region = CreateRectRgn(0, 0, 0, 0);
        let span = CreateRectRgn(0, 0, 0, 0);
        let add = |a, b, c, d| {
            SetRectRgn(span, a, b, c, d);
            CombineRgn(region, region, span, RGN_OR);
        };
        for &[left, top, right, bottom] in panes {
            let r = radius
                .min((right - left) / 2)
                .min((bottom - top) / 2)
                .max(0);
            add(left, top + r, right, bottom - r);
            for y in 0..r {
                let mut start = r;
                for x in 0..r {
                    let alpha = coverage(r, x, y);
                    if alpha == 255 {
                        start = x;
                        break;
                    }
                    if alpha == 0 {
                        continue;
                    }
                    for row in [top + y, bottom - y - 1] {
                        for col in [left + x, right - x - 1] {
                            if let Some(pixel) = pixels.get_mut((row * width + col) as usize) {
                                let [r, g, b] = sample(col, row);
                                let channel = |c: u8| (alpha * c as u32 + 127) / 255;
                                *pixel = (alpha << 24)
                                    | (channel(r) << 16)
                                    | (channel(g) << 8)
                                    | channel(b);
                            }
                        }
                    }
                }
                add(left + start, top + y, right - start, top + y + 1);
                add(left + start, bottom - y - 1, right - start, bottom - y);
            }
        }
        DeleteObject(span);
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        if !layer.is_null() {
            let ok = UpdateLayeredWindow(
                layer,
                null_mut(),
                &pos,
                &SIZE {
                    cx: width,
                    cy: height,
                },
                dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            );
            ShowWindow(
                layer,
                if ok != 0 && radius > 0 {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_HIDE
                },
            );
        }
        SelectObject(dc, old);
        DeleteObject(dib);
        DeleteDC(dc);
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn edges_have_fractional_coverage() {
        for radius in 3..=40 {
            let curve: Vec<_> = (0..radius).map(|x| super::coverage(radius, x, 0)).collect();
            assert!(curve.iter().any(|a| (1..255).contains(a)));
            assert!(curve.windows(2).all(|p| p[0] <= p[1]));
        }
    }
}
