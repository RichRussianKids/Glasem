use crate::glass::{LEVELS, wide};
use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{BST_CHECKED, BST_UNCHECKED},
            HiDpi::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const CLASS: *const u16 = w!("Glasem.Settings.1");
const TRAY: u32 = WM_APP + 9;
pub const OPEN: u32 = WM_APP + 10;
pub const SELECT: u32 = WM_APP + 11;
pub const READD: u32 = WM_APP + 12;
const FIRST: usize = 101;
const DONE: usize = 150;
const LABELS: [&str; 5] = [
    "Сильная     40 %",
    "Выразительная     24 %",
    "Сбалансированная     14 %",
    "Лёгкая     6 %",
    "Выключена",
];
pub const fn callback() -> u32 {
    TRAY
}

fn tray_action(event: LPARAM) -> bool {
    matches!(
        event as u32 & 0xffff,
        WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU | WM_LBUTTONDBLCLK | 0x400 | 0x401
    )
}

// Shell callbacks may arrive as sent messages, bypassing the outer PeekMessage loop.
// Forward work to the owning UI thread without borrowing its Surface reentrantly.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            TRAY if tray_action(lp) => {
                PostMessageW(hwnd, OPEN, 0, 0);
                0
            }
            WM_COMMAND if (wp >> 16) == BN_CLICKED as usize => {
                let id = wp & 0xffff;
                if (FIRST..FIRST + LEVELS.len()).contains(&id) {
                    PostMessageW(hwnd, SELECT, id - FIRST, 0);
                } else if matches!(id, DONE | 2) {
                    ShowWindow(hwnd, SW_HIDE);
                }
                0
            }
            WM_CLOSE => {
                ShowWindow(hwnd, SW_HIDE);
                0
            }
            _ => {
                static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
                if msg >= 0xc000
                    && msg == *TASKBAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")))
                {
                    PostMessageW(hwnd, READD, 0, 0);
                    return 0;
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
    }
}

pub fn show_running() -> bool {
    // SAFETY: only a fixed display request is sent. No data crosses processes.
    unsafe {
        let hwnd = FindWindowW(CLASS, null());
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 {
            AllowSetForegroundWindow(pid);
        }
        PostMessageW(hwnd, OPEN, 0, 0) != 0
    }
}

pub struct Panel {
    pub hwnd: HWND,
    fonts: [HFONT; 2],
}
impl Panel {
    pub fn new() -> io::Result<Self> {
        // SAFETY: all controls and fonts live on the main UI thread until Drop.
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(procedure),
                lpszClassName: CLASS,
                hIcon: LoadIconW(instance, 1usize as _),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(io::Error::last_os_error());
            }
            let dpi = GetDpiForSystem();
            let px = |n: i32| n * dpi as i32 / 96;
            let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
            let mut r = RECT {
                left: 0,
                top: 0,
                right: px(365),
                bottom: px(333),
            };
            AdjustWindowRectExForDpi(&mut r, style, 0, 0, dpi);
            let width = r.right - r.left;
            let height = r.bottom - r.top;
            let hwnd = CreateWindowExW(
                0,
                CLASS,
                w!("Glasem  ·  Оформление"),
                style,
                (GetSystemMetrics(SM_CXSCREEN) - width) / 2,
                (GetSystemMetrics(SM_CYSCREEN) - height) / 2,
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
            let font = |size, weight| {
                CreateFontW(
                    -px(size),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    w!("Segoe UI"),
                )
            };
            let panel = Self {
                hwnd,
                fonts: [font(15, 400), font(21, 600)],
            };
            let add = |class,
                       title: &str,
                       id: usize,
                       style: u32,
                       rect: [i32; 4],
                       big: bool|
             -> io::Result<()> {
                let [x, y, w, h] = rect.map(px);
                let child = CreateWindowExW(
                    0,
                    class,
                    wide(title).as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    x,
                    y,
                    w,
                    h,
                    hwnd,
                    id as HMENU,
                    instance,
                    null(),
                );
                if child.is_null() {
                    return Err(io::Error::last_os_error());
                }
                SendMessageW(child, WM_SETFONT, panel.fonts[big as usize] as usize, 1);
                Ok(())
            };
            add(
                w!("STATIC"),
                "Прозрачность окна",
                10,
                0,
                [22, 17, 320, 31],
                true,
            )?;
            add(
                w!("STATIC"),
                "Изменения применяются сразу.",
                11,
                0,
                [23, 52, 320, 24],
                false,
            )?;
            for (i, title) in LABELS.iter().enumerate() {
                add(
                    w!("BUTTON"),
                    title,
                    FIRST + i,
                    BS_AUTORADIOBUTTON as u32 | WS_TABSTOP | if i == 0 { WS_GROUP } else { 0 },
                    [24, 84 + i as i32 * 36, 314, 30],
                    false,
                )?;
            }
            add(
                w!("BUTTON"),
                "Готово",
                DONE,
                WS_TABSTOP | WS_GROUP | BS_DEFPUSHBUTTON as u32,
                [230, 279, 111, 34],
                false,
            )?;
            Ok(panel)
        }
    }
    pub fn update(&self, alpha: u8, supported: bool) {
        unsafe {
            for (i, &v) in LEVELS.iter().enumerate() {
                let item = GetDlgItem(self.hwnd, (FIRST + i) as i32);
                SendMessageW(
                    item,
                    BM_SETCHECK,
                    if v == alpha {
                        BST_CHECKED
                    } else {
                        BST_UNCHECKED
                    } as usize,
                    0,
                );
                EnableWindow(item, supported as i32);
            }
            if !supported {
                SetDlgItemTextW(self.hwnd, 11, w!("Windows не поддерживает Acrylic."));
            }
        }
    }
    pub fn show(&self, alpha: u8, supported: bool) {
        self.update(alpha, supported);
        unsafe {
            ShowWindow(self.hwnd, SW_RESTORE);
            SetForegroundWindow(self.hwnd);
            let i = LEVELS.iter().position(|v| *v == alpha).unwrap_or_default();
            SetFocus(GetDlgItem(self.hwnd, (FIRST + i) as i32));
        }
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            for f in self.fonts {
                DeleteObject(f);
            }
        }
    }
}

#[test]
fn shell_clicks() {
    assert!(tray_action(WM_LBUTTONUP as isize));
    assert!(tray_action(WM_RBUTTONUP as isize));
    assert!(!tray_action(WM_MOUSEMOVE as isize));
}

#[test]
fn shell_delivery_and_controls_reach_ui_loop() {
    let p = Panel::new().unwrap();
    unsafe {
        let mut m = MSG::default();
        for click in [WM_LBUTTONUP, WM_RBUTTONUP] {
            SendMessageW(p.hwnd, TRAY, 1, click as isize);
            assert_ne!(PeekMessageW(&mut m, p.hwnd, OPEN, OPEN, PM_REMOVE), 0);
        }
        let first = GetDlgItem(p.hwnd, FIRST as i32);
        SendMessageW(first, BM_CLICK, 0, 0);
        assert_ne!(PeekMessageW(&mut m, p.hwnd, SELECT, SELECT, PM_REMOVE), 0);
        assert_eq!(m.wParam, 0);
        p.update(LEVELS[0], true);
        assert_eq!(SendMessageW(first, BM_GETCHECK, 0, 0), BST_CHECKED as isize);
    }
}
