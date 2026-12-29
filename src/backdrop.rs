use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::HWND,
    System::LibraryLoader::{GetModuleHandleA, GetProcAddress},
};

#[derive(Default, PartialEq)]
pub enum Legacy {
    #[default]
    Off,
    Live,
    System,
    Unavailable,
}
impl Legacy {
    pub fn sync(&mut self, frame: &eframe::Frame, on: bool) -> bool {
        if on && *self == Self::Off {
            *self = if accent(frame, true) {
                Self::Live
            } else if window_vibrancy::apply_acrylic(frame, Some((8, 12, 23, 12))).is_ok() {
                Self::System
            } else {
                Self::Unavailable
            };
        } else if !on && *self != Self::Off {
            match self {
                Self::Live => {
                    accent(frame, false);
                }
                Self::System => {
                    let _ = window_vibrancy::clear_acrylic(frame);
                }
                _ => {}
            }
            *self = Self::Off;
        }
        matches!(self, Self::Live | Self::System)
    }
}
// The Windows 11 transient system backdrop can turn opaque when unfocused.
// Request compositor acrylic with minimal tint and let egui tint the panels.
fn accent(frame: &eframe::Frame, enabled: bool) -> bool {
    let Ok(handle) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return false;
    };
    raw_accent(win.hwnd.get() as HWND, enabled)
}
pub fn raw_accent(hwnd: HWND, enabled: bool) -> bool {
    #[repr(C)]
    struct Attribute {
        kind: u32,
        data: *mut [u32; 4],
        size: usize,
    }
    type Set = unsafe extern "system" fn(HWND, *mut Attribute) -> i32;
    let mut policy = [if enabled { 4 } else { 0 }, 0, 0x01000000, 0];
    let mut attr = Attribute {
        kind: 19,
        data: &mut policy,
        size: std::mem::size_of_val(&policy),
    };
    // SAFETY: user32 is loaded for this window. Lookup is optional, the ABI
    // uses a pointer to ACCENT_POLICY and neither pointer outlives the call.
    unsafe {
        let dll = GetModuleHandleA(c"user32.dll".as_ptr().cast());
        if dll.is_null() {
            return false;
        }
        let Some(proc) = GetProcAddress(dll, c"SetWindowCompositionAttribute".as_ptr().cast())
        else {
            return false;
        };
        let set: Set = std::mem::transmute(proc);
        set(hwnd, &mut attr) != 0
    }
}

#[derive(Default)]
pub struct Effect {
    air: Option<crate::air::Air>,
    failed: bool,
    compat: bool,
    legacy: Legacy,
}
impl Effect {
    pub fn set_compat(&mut self, enabled: bool) -> bool {
        let changed = self.compat != enabled;
        self.compat = enabled;
        changed
    }
    pub fn restore(&mut self, frame: &eframe::Frame, rebuild: bool) {
        if rebuild || self.failed {
            self.legacy.sync(frame, false);
            self.air = None;
            self.failed = false;
        } else if let Some(air) = &mut self.air {
            air.invalidate();
        }
    }
    pub fn update(
        &mut self,
        frame: &eframe::Frame,
        panels: &[eframe::egui::Rect],
        radius: u8,
        corner: f32,
        scale: f32,
    ) -> bool {
        if !self.failed && !self.compat {
            let res = (|| -> windows::core::Result<()> {
                if self.air.is_none() {
                    accent(frame, false);
                    self.air = Some(crate::air::Air::new(frame)?);
                }
                self.air
                    .as_mut()
                    .unwrap()
                    .render(panels, radius, corner, scale)
            })();
            match res {
                Ok(()) => return radius > 0,
                Err(e) => {
                    eprintln!("Air: {e:?}");
                    self.failed = true;
                    self.air = None;
                }
            }
        }
        self.legacy.sync(frame, radius > 0)
    }
    pub fn fallback(&self) -> bool {
        self.failed || self.compat
    }
}
