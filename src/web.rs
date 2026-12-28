use crate::{glass::wide, wallpaper::Wallpaper};
use raw_window_handle::{HandleError, HasWindowHandle, Win32WindowHandle, WindowHandle};
use std::{
    cell::{Cell, RefCell},
    io,
    num::NonZeroIsize,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::*, Input::KeyboardAndMouse::ReleaseCapture, Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

#[cfg(not(feature = "layout-test"))]
const CLASS: *const u16 = w!("Glasem.Web.3");
#[cfg(feature = "layout-test")]
const CLASS: *const u16 = w!("Glasem.LayoutTest");
pub(super) const ACTION: u32 = WM_APP + 66;
const ZOOM: u32 = WM_APP + 67;
const BLUR: u32 = WM_APP + 68;
thread_local! {
    static WALL:RefCell<Option<Wallpaper>>=const{RefCell::new(None)};
    static CUT:Cell<usize>=const{Cell::new(0)};
    static SCALE: Cell<u32> = const{Cell::new(100)};
    static RADIUS: Cell<u32> = const{Cell::new(24)};
    static LAST:Cell<(i32,i32,usize,u32)>=const{Cell::new((0,0,0,0))};
}

struct Host(HWND);
impl HasWindowHandle for Host {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle =
            Win32WindowHandle::new(NonZeroIsize::new(self.0 as _).ok_or(HandleError::Unavailable)?);
        // WebView drops before we destroy the window on the UI thread.
        Ok(unsafe { WindowHandle::borrow_raw(handle.into()) })
    }
}
fn columns(width: f64) -> [f64; 4] {
    let rail = (width * 0.0574).clamp(72., 111.);
    let gap = (width * 0.0168).clamp(14., 33.);
    let list = (width * 0.2063).clamp(265., 399.);
    [rail, rail + gap, rail + gap + list, rail + gap * 2. + list]
}
fn shape(hwnd: HWND) {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        let dpi = GetDpiForWindow(hwnd).max(1) * SCALE.get();
        let s = dpi as f64 / 9600.;
        let w = r.right as f64 / s;
        let split = if w >= 925. { CUT.get() } else { 0 };
        let key = (r.right, r.bottom, split, dpi);
        if r.bottom <= 0 || r.right <= 0 || LAST.replace(key) == key {
            return;
        }
        let px = |v: f64| (v * s).round() as i32;
        let round = |x: i32, end: i32, d: f64| {
            CreateRoundRectRgn(x, 0, end + 1, r.bottom + 1, px(d), px(d))
        };
        let region = if split != 0 {
            let [a, b, c, d] = columns(w).map(px);
            let diameter = (w * 0.027).clamp(36., 54.);
            let big = (diameter * 1.55).min(82.);
            let end = r.right;
            let (first, second, third) = match split {
                7 => (
                    round(end - a, end, diameter),
                    round(end - c, end - b, diameter),
                    round(0, end - d, big),
                ),
                8 => (
                    round(0, c - b, diameter),
                    round(c - a, c, diameter),
                    round(d, end, big),
                ),
                9 => (round(0, c, diameter), round(d, end, big), null_mut()),
                _ => (
                    round(0, a, diameter),
                    round(b, c, diameter),
                    round(d, end, big),
                ),
            };
            for part in [second, third] {
                if part.is_null() {
                    continue;
                }
                CombineRgn(first, first, part, RGN_OR);
                DeleteObject(part);
            }
            first
        } else {
            round(0, r.right, 38.)
        };
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CLOSE => {
                PostQuitMessage(0);
                0
            }
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                WALL.with_borrow(|slot| {
                    if let Some(bg) = slot {
                        bg.draw(hwnd, dc)
                    }
                });
                EndPaint(hwnd, &ps);
                0
            }
            WM_SETTINGCHANGE if wp == SPI_SETDESKWALLPAPER as usize => {
                WALL.replace(Some(Wallpaper::load(RADIUS.get())));
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SIZE | WM_MOVE => {
                if msg == WM_SIZE {
                    shape(hwnd);
                }
                InvalidateRect(hwnd, null(), 0);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_GETMINMAXINFO => {
                let mm = &mut *(lp as *mut MINMAXINFO);
                let dpi = GetDpiForWindow(hwnd) as i32;
                mm.ptMinTrackSize = POINT {
                    x: 950 * dpi / 96,
                    y: 520 * dpi / 96,
                };
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as _,
                    ..Default::default()
                };
                if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info)
                    != 0
                {
                    let a = info.rcWork;
                    mm.ptMaxPosition = POINT {
                        x: a.left - info.rcMonitor.left,
                        y: a.top - info.rcMonitor.top,
                    };
                    mm.ptMaxSize = POINT {
                        x: a.right - a.left,
                        y: a.bottom - a.top,
                    };
                }
                0
            }
            BLUR => {
                if RADIUS.replace(wp as u32) != wp as u32 {
                    WALL.with_borrow_mut(|wall| {
                        if let Some(bg) = wall {
                            bg.set_radius(wp as u32)
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            ACTION => {
                match wp {
                    0 => PostQuitMessage(0),
                    1 => {
                        ShowWindow(hwnd, SW_MINIMIZE);
                    }
                    2 => {
                        ShowWindow(
                            hwnd,
                            if IsZoomed(hwnd) != 0 {
                                SW_RESTORE
                            } else {
                                SW_MAXIMIZE
                            },
                        );
                    }
                    3 | 4 => {
                        ReleaseCapture();
                        SendMessageW(
                            hwnd,
                            WM_SYSCOMMAND,
                            if wp == 3 {
                                SC_MOVE as usize + 2
                            } else {
                                SC_SIZE as usize + 8
                            },
                            0,
                        );
                    }
                    5..=9 => {
                        CUT.set(if wp == 6 { 0 } else { wp });
                        shape(hwnd);
                    }
                    _ => {}
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn setting(message: &str) -> Option<(u32, usize)> {
    let (key, value) = message.split_once(':')?;
    let n: usize = value.parse().ok()?;
    match (key, n) {
        ("zoom", 70..=130) => Some((ZOOM, n)),
        ("blur", 0..=48) => Some((BLUR, n)),
        _ => None,
    }
}

fn external(url: &str) {
    if (url.starts_with("https://") || url.starts_with("http://")) && !url.contains('\0') {
        unsafe {
            ShellExecuteW(
                null_mut(),
                w!("open"),
                wide(url).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
        }
    }
}
pub fn run() -> io::Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let other = FindWindowW(CLASS, null());
        if !other.is_null() {
            if IsIconic(other) != 0 {
                ShowWindow(other, SW_RESTORE);
            }
            SetForegroundWindow(other);
            return Ok(());
        }
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(instance, 1 as _),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut area = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let w = area.right - area.left;
        let h = area.bottom - area.top;
        let scale = GetDpiForSystem() as i32;
        let width = (w * 84 / 100).max(975 * scale / 96).min(w);
        let height = (width * 405 / 1000).max(595 * scale / 96).min(h);
        WALL.replace(Some(Wallpaper::load(RADIUS.get())));
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS,
            w!("Glasem"),
            WS_POPUP | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU,
            area.left + (w - width) / 2,
            area.top + (h - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        let host = Host(hwnd);
        let profile = PathBuf::from(
            std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("Нет LOCALAPPDATA"))?,
        )
        .join("Glasem")
        .join(if cfg!(feature = "layout-test") {
            "LayoutTest"
        } else {
            "Web"
        });
        std::fs::create_dir_all(&profile)?;
        let mut context = WebContext::new(Some(profile));
        let script = include_str!("layout.js")
            .replace("/*GLASEM_STYLE*/", include_str!("layout.css"))
            .replace("/*GLASEM_EFFECTS*/", include_str!("effects.css"))
            .replace("/*GLASEM_PREFS*/", include_str!("preferences.js"));
        #[cfg(feature = "layout-test")]
        let script = script.replace("false /*TEST_ONLY*/", "true");
        let builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_transparent(true)
            .with_hotkeys_zoom(false)
            .with_devtools(false)
            .with_initialization_script(script)
            .with_navigation_handler(|url| {
                if url.starts_with("https://web.telegram.org/")
                    || (cfg!(feature = "layout-test")
                        && (url == "about:blank" || url.starts_with("data:text/html")))
                {
                    true
                } else {
                    external(&url);
                    false
                }
            })
            .with_new_window_req_handler(|url, _| {
                external(&url);
                NewWindowResponse::Deny
            })
            .with_ipc_handler(move |req| {
                if req.uri().host() != Some("web.telegram.org") && !cfg!(feature = "layout-test") {
                    return;
                }
                if let Some((kind, value)) = setting(req.body()) {
                    PostMessageW(hwnd, kind, value, 0);
                    return;
                }
                let Some(command) = [
                    "close",
                    "min",
                    "max",
                    "drag",
                    "resize",
                    "panels",
                    "solid",
                    "mirror",
                    "middle",
                    "studio",
                    "update",
                    "cancel-update",
                ]
                .iter()
                .position(|v| *v == req.body()) else {
                    return;
                };
                PostMessageW(hwnd, ACTION, command, 0);
            });
        #[cfg(not(feature = "layout-test"))]
        let builder = builder.with_url("https://web.telegram.org/k/");
        #[cfg(feature = "layout-test")]
        let builder = builder.with_html(include_str!("../tests/layout.html"));
        let view = builder.build(&host).map_err(|e| {
            io::Error::other(format!(
                "Не удалось открыть Telegram Web. Проверьте Microsoft Edge WebView2 Runtime.\n{e}"
            ))
        })?;
        shape(hwnd);
        ShowWindow(hwnd, SW_SHOW);
        let _ = view.focus();
        let mut updater = crate::updater::Updater::default();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.hwnd == hwnd && msg.message == ACTION && msg.wParam >= 10 {
                updater.handle(hwnd, msg.wParam, &view);
                continue;
            }
            if msg.hwnd == hwnd && msg.message == ZOOM {
                if (70..=130).contains(&msg.wParam) && view.zoom(msg.wParam as f64 / 100.).is_ok() {
                    SCALE.set(msg.wParam as u32);
                    shape(hwnd);
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop(view);
        DestroyWindow(hwnd);
        if let Err(err) = updater.install() {
            crate::glass::error(&format!("Не удалось обновить Glasem. {err}"));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn limits_ui_settings() {
        assert_eq!(super::setting("zoom:90"), Some((super::ZOOM, 90)));
        assert_eq!(super::setting("blur:0"), Some((super::BLUR, 0)));
        for bad in [
            "zoom:0", "zoom:131", "blur:49", "blur:-1", "url:2", "blur:1:2",
        ] {
            assert_eq!(super::setting(bad), None);
        }
    }
    #[test]
    fn layout_matches_frame() {
        let points = super::columns(1934.);
        for (x, target) in points.into_iter().zip([111., 146., 545., 575.]) {
            assert!((x - target).abs() < 3.);
        }
        assert!(super::columns(925.)[3] < 375.);
    }
}
