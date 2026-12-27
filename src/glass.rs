use std::{
    io,
    os::windows::io::{AsRawHandle, OwnedHandle},
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::MARGINS, HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

use crate::settings;
pub const LEVELS: [u8; 5] = [153, 195, 219, 239, 255];

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn error(s: &str) {
    // SAFETY: strings are nul terminated for the duration of MessageBoxW.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            w!("Glasem"),
            MB_OK | MB_ICONERROR,
        );
    }
}

struct Search {
    pid: u32,
    found: HWND,
}
fn owned(hwnd: HWND, pid: u32) -> bool {
    let mut actual = 0;
    // SAFETY: the OS validates the handle and writes a single DWORD.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut actual);
    }
    actual == pid
}
unsafe extern "system" fn find(hwnd: HWND, ptr: LPARAM) -> i32 {
    // SAFETY: EnumWindows runs synchronously with a live Search pointer.
    let s = unsafe { &mut *(ptr as *mut Search) };
    if !owned(hwnd, s.pid) {
        return 1;
    }
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut r = RECT::default();
        if IsWindowVisible(hwnd) != 0
            && ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) == 0
            && GetWindowTextLengthW(hwnd) > 0
            && GetClientRect(hwnd, &mut r) != 0
            && r.right >= 340
            && r.bottom >= 380
        {
            s.found = hwnd;
            return 0;
        }
    }
    1
}
fn locate(pid: u32) -> HWND {
    let mut s = Search {
        pid,
        found: null_mut(),
    };
    // SAFETY: the callback borrows s only during this call.
    unsafe {
        EnumWindows(Some(find), (&mut s as *mut Search) as isize);
    }
    s.found
}

fn attr(hwnd: HWND, key: i32, value: i32) -> bool {
    // SAFETY: only DWORD DWM attributes are passed by this module.
    unsafe { DwmSetWindowAttribute(hwnd, key as u32, (&value as *const i32).cast(), 4) >= 0 }
}

struct Surface {
    pid: u32,
    client: HWND,
    plate: HWND,
    tray: NOTIFYICONDATAW,
    active: bool,
    supported: bool,
    alpha: u8,
    bounds: [i32; 4],
}

impl Surface {
    fn new(pid: u32, alpha: u8, owner: HWND) -> io::Result<Self> {
        // SAFETY: all window operations stay on the creating thread.
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: w!("Glasem.Acrylic"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(io::Error::last_os_error());
            }
            let plate = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP,
                class.lpszClassName,
                w!("Glasem"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if plate.is_null() {
                return Err(io::Error::last_os_error());
            }
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            attr(plate, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
            attr(plate, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            let supported = DwmExtendFrameIntoClientArea(plate, &margins) >= 0
                && attr(plate, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW);
            let mut tray = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: owner,
                uID: 1,
                uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
                uCallbackMessage: settings::callback(),
                hIcon: LoadIconW(instance, 1usize as _),
                ..Default::default()
            };
            let tip = wide("Glasem  ·  Прозрачность окна");
            tray.szTip[..tip.len()].copy_from_slice(&tip);
            Ok(Self {
                pid,
                client: null_mut(),
                plate,
                tray,
                active: false,
                supported,
                alpha,
                bounds: [0; 4],
            })
        }
    }

    fn remove(&mut self) {
        // Only undo the layer we added to our own child window.
        unsafe {
            if self.active && owned(self.client, self.pid) {
                SetLayeredWindowAttributes(self.client, 0, 255, LWA_ALPHA);
                let ex = GetWindowLongW(self.client, GWL_EXSTYLE);
                SetWindowLongW(self.client, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as i32));
            }
            if self.active {
                ShowWindow(self.plate, SW_HIDE);
            }
        }
        self.active = false;
        self.bounds = [0; 4];
    }

    fn tick(&mut self) {
        if !owned(self.client, self.pid) {
            self.remove();
            self.client = locate(self.pid);
            if self.client.is_null() {
                return;
            }
        }
        let h = self.client;
        // SAFETY: only the verified child's main window is styled. Nothing
        // is installed inside its process or Qt event loop.
        unsafe {
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(
                h,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                4,
            );
            if !self.supported
                || self.alpha == 255
                || IsIconic(h) != 0
                || IsWindowVisible(h) == 0
                || cloaked != 0
            {
                self.remove();
                return;
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(
                h,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut r as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            ) < 0
            {
                self.remove();
                return;
            }
            let next = [r.left, r.top, r.right - r.left, r.bottom - r.top];
            if next[2] <= 0 || next[3] <= 0 {
                self.remove();
                return;
            }
            if !self.active {
                let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                // Do not change windows which already own a per-pixel layer.
                if ex & WS_EX_LAYERED != 0 {
                    return;
                }
                SetWindowLongW(h, GWL_EXSTYLE, (ex | WS_EX_LAYERED) as i32);
                if SetLayeredWindowAttributes(h, 0, self.alpha, LWA_ALPHA) == 0 {
                    SetWindowLongW(h, GWL_EXSTYLE, ex as i32);
                    return;
                }
                self.active = true;
            }
            if next != self.bounds || GetWindow(h, GW_HWNDNEXT) != self.plate {
                if SetWindowPos(
                    self.plate,
                    h,
                    next[0],
                    next[1],
                    next[2],
                    next[3],
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                ) == 0
                {
                    self.remove();
                    return;
                }
                self.bounds = next;
            }
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        self.remove();
        // SAFETY: plate and tray belong to this UI thread.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.tray);
            DestroyWindow(self.plate);
        }
    }
}

pub fn run(child: OwnedHandle, prefs: &Path, alpha: u8, resume: bool) -> io::Result<()> {
    // SAFETY: this is the initial UI setup on the main thread.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    use windows_sys::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
    let pid = unsafe { GetProcessId(child.as_raw_handle()) };
    if pid == 0 {
        return Err(io::Error::last_os_error());
    }
    let panel = settings::Panel::new()?;
    let mut s = Surface::new(pid, alpha, panel.hwnd)?;
    if resume {
        s.client = locate(pid);
        if owned(s.client, pid) {
            let mut previous = 0;
            let mut flags = 0;
            // Recover only our old uniform alpha layer during a host upgrade.
            if unsafe {
                GetLayeredWindowAttributes(s.client, null_mut(), &mut previous, &mut flags)
            } != 0
                && flags == LWA_ALPHA
                && LEVELS.contains(&previous)
            {
                s.active = true;
                s.remove();
            }
        }
    }
    if std::env::args().any(|a| a == "--settings") {
        panel.show(alpha, s.supported);
    }
    let mut notified = false;
    let mut first = true;
    let start = Instant::now();
    let check = std::env::args().any(|a| a == "--check-window");
    // A standard thread message pump also handles tray clicks when hidden.
    // The timer is slower while minimized to avoid busy waiting.
    unsafe {
        let mut msg = MSG::default();
        while WaitForSingleObject(child.as_raw_handle(), 0) == WAIT_TIMEOUT {
            s.tick();
            if !notified && !s.client.is_null() {
                notified = Shell_NotifyIconW(NIM_ADD, &s.tray) != 0;
            }
            if check && first && (s.active || start.elapsed() > Duration::from_secs(30)) {
                first = false;
                // Deliberately omit titles, paths, account details and QR data.
                let _ = std::fs::write(
                    prefs.with_file_name("window-check.txt"),
                    format!(
                        "window={} acrylic={} layer={} tray={}\n",
                        !s.client.is_null(),
                        s.supported,
                        s.active,
                        notified
                    ),
                );
            }
            let delay = if s.active { 32 } else { 300 };
            MsgWaitForMultipleObjectsEx(0, null(), delay, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                if msg.hwnd == panel.hwnd {
                    match msg.message {
                        settings::READD => {
                            notified = false;
                            continue;
                        }
                        settings::OPEN => {
                            panel.show(s.alpha, s.supported);
                            continue;
                        }
                        settings::SELECT => {
                            if let Some(&alpha) = LEVELS.get(msg.wParam) {
                                if alpha != s.alpha {
                                    s.alpha = alpha;
                                    if s.active
                                        && owned(s.client, s.pid)
                                        && alpha != 255
                                        && SetLayeredWindowAttributes(s.client, 0, alpha, LWA_ALPHA)
                                            == 0
                                    {
                                        s.remove();
                                    }
                                    s.tick();
                                    if std::fs::write(prefs, alpha.to_string()).is_err() {
                                        error("Не удалось сохранить выбор прозрачности.");
                                    }
                                }
                                panel.update(s.alpha, s.supported);
                            }
                            continue;
                        }
                        _ => {}
                    }
                }
                if IsWindowVisible(panel.hwnd) == 0 || IsDialogMessageW(panel.hwnd, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn opacity_presets() {
    assert_eq!(LEVELS[4], 255);
    assert!(LEVELS.is_sorted());
    assert!(LEVELS[0] >= 150);
}
