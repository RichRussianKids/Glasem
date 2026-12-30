use eframe::egui::Rect;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::Effects::*,
    System::DispatcherQueueController,
    UI::Composition::{Desktop::DesktopWindowTarget, *},
    Win32::{
        Foundation::HWND,
        Graphics::Dwm::*,
        System::WinRT::{Composition::ICompositorDesktopInterop, Graphics::Direct2D::*, *},
    },
    core::*,
};
use windows_numerics::{Vector2, Vector3};
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Blur {
    source: CompositionEffectSourceParameter,
    radius: f32,
}
impl IGraphicsEffectSource_Impl for Blur_Impl {}
impl IGraphicsEffect_Impl for Blur_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok("Blur".into())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectD2D1Interop_Impl for Blur_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(GUID::from_u128(0x1feb6d69_2fe6_4ac9_8c58_1d7f93e7a6a5))
    }
    fn GetNamedPropertyMapping(
        &self,
        _: &PCWSTR,
        _: *mut u32,
        _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        Err(Error::from_hresult(HRESULT(0x80070057u32 as i32)))
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, i: u32) -> Result<IPropertyValue> {
        match i {
            0 => PropertyValue::CreateSingle(self.radius)?,
            1 | 2 => PropertyValue::CreateUInt32(1)?,
            _ => return Err(Error::from_hresult(HRESULT(0x80070057u32 as i32))),
        }
        .cast()
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
    fn GetSource(&self, i: u32) -> Result<IGraphicsEffectSource> {
        if i != 0 {
            return Err(Error::from_hresult(HRESULT(0x80070057u32 as i32)));
        }
        self.source.cast()
    }
}
pub struct Air {
    layer: Layer,
    refresh: bool,
    root: ContainerVisual,
    _target: DesktopWindowTarget,
    c: Compositor,
    _queue: Option<DispatcherQueueController>,
    brush: Option<CompositionEffectBrush>,
    last: Vec<Rect>,
    radius: u8,
    corner: f32,
    scale: f32,
}
impl Air {
    pub fn new(frame: &eframe::Frame) -> Result<Self> {
        let Ok(handle) = frame.window_handle() else {
            return Err(Error::from_thread());
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return Err(Error::from_thread());
        };
        let layer = Layer::new(win.hwnd.get() as _, true)?;
        let hwnd = HWND(layer.back);
        let on = 1i32;
        // SAFETY: this is the current UI thread and the window lives as long as the frame.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(17),
                std::ptr::from_ref(&on).cast(),
                4,
            )?;
        }
        let queue = if windows::System::DispatcherQueue::GetForCurrentThread().is_ok() {
            None
        } else {
            Some(unsafe {
                CreateDispatcherQueueController(DispatcherQueueOptions {
                    dwSize: std::mem::size_of::<DispatcherQueueOptions>() as _,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_STA,
                })?
            })
        };
        let c = Compositor::new()?;
        let desktop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { desktop.CreateDesktopWindowTarget(hwnd, false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        Ok(Self {
            layer,
            refresh: true,
            root,
            _target: target,
            c,
            _queue: queue,
            brush: None,
            last: vec![],
            radius: 0,
            corner: 0.,
            scale: 0.,
        })
    }
    pub fn render(&mut self, rects: &[Rect], radius: u8, corner: f32, scale: f32) -> Result<()> {
        let shown = self.layer.sync(radius > 0);
        if shown {
            self.brush = None;
            self.last.clear();
            self.refresh = true;
        }
        if std::mem::take(&mut self.refresh) {
            let handle = self.layer.front;
            {
                let none = 1i32;
                unsafe {
                    let _ = DwmSetWindowAttribute(
                        HWND(handle),
                        DWMWINDOWATTRIBUTE(38),
                        std::ptr::from_ref(&none).cast(),
                        4,
                    );
                }
                crate::backdrop::raw_accent(handle, false);
            }
            // Clearing the window-wide system backdrop can also unset the host brush.
            let on = 1i32;
            unsafe {
                DwmSetWindowAttribute(
                    HWND(self.layer.back),
                    DWMWINDOWATTRIBUTE(17),
                    std::ptr::from_ref(&on).cast(),
                    4,
                )?;
            }
        }
        if self.last == rects
            && self.radius == radius
            && self.corner == corner
            && self.scale == scale
        {
            return Ok(());
        }
        if radius > 0 && !rects.is_empty() && !clip(self.layer.back, &regions(rects, corner, scale))
        {
            return Err(Error::from_thread());
        }
        let children = self.root.Children()?;
        children.RemoveAll()?;
        if radius > 0 {
            if self.brush.is_none() || self.radius != radius {
                let name = HSTRING::from("desktop");
                let effect: IGraphicsEffect = Blur {
                    source: CompositionEffectSourceParameter::Create(&name)?,
                    radius: radius as f32,
                }
                .into();
                let brush = self.c.CreateEffectFactory(&effect)?.CreateBrush()?;
                brush.SetSourceParameter(&name, &self.c.CreateHostBackdropBrush()?)?;
                self.brush = Some(brush);
            }
            let brush = self.brush.as_ref().unwrap();
            for r in rects.iter().filter(|r| r.is_positive()) {
                let sprite = self.c.CreateSpriteVisual()?;
                let size = Vector2 {
                    X: r.width() * scale,
                    Y: r.height() * scale,
                };
                sprite.SetSize(size)?;
                sprite.SetOffset(Vector3 {
                    X: r.left() * scale,
                    Y: r.top() * scale,
                    Z: 0.,
                })?;
                let shape = self.c.CreateRoundedRectangleGeometry()?;
                shape.SetSize(size)?;
                let cr = (corner * scale).min(size.X.min(size.Y) * 0.5);
                shape.SetCornerRadius(Vector2 { X: cr, Y: cr })?;
                sprite.SetClip(&self.c.CreateGeometricClipWithGeometry(&shape)?)?;
                sprite.SetBrush(brush)?;
                children.InsertAtTop(&sprite)?;
            }
        }
        self.last = rects.to_vec();
        self.radius = radius;
        self.scale = scale;
        self.corner = corner;
        Ok(())
    }
    pub fn invalidate(&mut self) {
        self.brush = None;
        self.refresh = true;
        self.last.clear();
    }
}

use windows_sys::Win32::UI::WindowsAndMessaging as wm;
type Handle = windows_sys::Win32::Foundation::HWND;
struct Layer {
    front: Handle,
    back: Handle,
}
impl Layer {
    fn new(front: Handle, composition: bool) -> Result<Self> {
        let null = std::ptr::null_mut();
        let name = windows_sys::core::w!("Glasem.Air.Surface");
        let instance = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null())
        };
        // A system STATIC control paints an opaque client area during activation.
        // Leave the entire surface to the desktop compositor.
        let class = wm::WNDCLASSW {
            lpfnWndProc: Some(wm::DefWindowProcW),
            hInstance: instance,
            lpszClassName: name,
            ..Default::default()
        };
        unsafe {
            wm::RegisterClassW(&class);
        }
        // A no-redirection surface hosts only the compositor tree, behind the GL client.
        let back = unsafe {
            wm::CreateWindowExW(
                wm::WS_EX_TRANSPARENT
                    | if composition {
                        wm::WS_EX_NOREDIRECTIONBITMAP
                    } else {
                        0
                    }
                    | wm::WS_EX_TOOLWINDOW
                    | wm::WS_EX_NOACTIVATE,
                name,
                std::ptr::null(),
                wm::WS_POPUP | wm::WS_DISABLED,
                0,
                0,
                1,
                1,
                null,
                null,
                instance,
                null,
            )
        };
        if back.is_null() {
            return Err(Error::from_thread());
        }
        unsafe {
            if SetWindowSubclass(front, track, 1, back as usize) == 0 {
                wm::DestroyWindow(back);
                return Err(Error::from_thread());
            }
        }
        Ok(Self { front, back })
    }
    fn sync(&self, show: bool) -> bool {
        unsafe {
            let mut r = Default::default();
            let mut b = Default::default();
            if !show
                || wm::IsIconic(self.front) != 0
                || wm::IsWindowVisible(self.front) == 0
                || wm::GetWindowRect(self.front, &mut r) == 0
            {
                if wm::IsWindowVisible(self.back) != 0 {
                    wm::ShowWindow(self.back, wm::SW_HIDE);
                }
                return false;
            }
            let hidden = wm::IsWindowVisible(self.back) == 0;
            wm::GetWindowRect(self.back, &mut b);
            if b.left != r.left
                || b.top != r.top
                || b.right != r.right
                || b.bottom != r.bottom
                || wm::GetWindow(self.front, wm::GW_HWNDNEXT) != self.back
                || wm::IsWindowVisible(self.back) == 0
            {
                wm::SetWindowPos(
                    self.back,
                    self.front,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    wm::SWP_NOACTIVATE | wm::SWP_SHOWWINDOW | wm::SWP_NOOWNERZORDER,
                );
            }
            hidden
        }
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            RemoveWindowSubclass(self.front, track, 1);
            wm::DestroyWindow(self.back);
        }
    }
}

type Handler = unsafe extern "system" fn(Handle, u32, usize, isize, usize, usize) -> isize;
#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(h: Handle, handler: Handler, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(h: Handle, handler: Handler, id: usize) -> i32;
    fn DefSubclassProc(h: Handle, msg: u32, w: usize, l: isize) -> isize;
}
// Never store Rust references in the window. Both handles belong to this UI thread.
unsafe extern "system" fn track(
    h: Handle,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    data: usize,
) -> isize {
    unsafe {
        let back = data as Handle;
        if matches!(
            msg,
            wm::WM_WINDOWPOSCHANGED | wm::WM_SHOWWINDOW | wm::WM_DESTROY
        ) && wm::IsWindowVisible(back) != 0
        {
            if wm::IsIconic(h) != 0 || wm::IsWindowVisible(h) == 0 || msg == wm::WM_DESTROY {
                wm::ShowWindow(back, wm::SW_HIDE);
            } else {
                let mut r = Default::default();
                if wm::GetWindowRect(h, &mut r) != 0 {
                    wm::SetWindowPos(
                        back,
                        h,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        wm::SWP_NOACTIVATE | wm::SWP_NOOWNERZORDER | wm::SWP_NOSENDCHANGING,
                    );
                }
            }
        }
        DefSubclassProc(h, msg, w, l)
    }
}
#[derive(Default)]
pub struct Acrylic {
    layer: Option<Layer>,
    regions: Vec<[i32; 5]>,
}
impl Acrylic {
    pub fn update(
        &mut self,
        frame: &eframe::Frame,
        panels: &[Rect],
        corner: f32,
        scale: f32,
    ) -> bool {
        let Ok(handle) = frame.window_handle() else {
            return false;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return false;
        };
        let front = win.hwnd.get() as Handle;
        if self.layer.is_none() {
            crate::backdrop::raw_accent(front, false);
            self.layer = Layer::new(front, false).ok();
            self.regions.clear();
        }
        let Some(layer) = self.layer.as_ref() else {
            return false;
        };
        let regions = regions(panels, corner, scale);
        if regions.is_empty() {
            layer.sync(false);
            return false;
        }
        if regions != self.regions {
            if !clip(layer.back, &regions) || !crate::backdrop::raw_accent(layer.back, true) {
                layer.sync(false);
                self.regions.clear();
                return false;
            }
            self.regions = regions;
        }
        layer.sync(true);
        true
    }
}
fn regions(panels: &[Rect], corner: f32, scale: f32) -> Vec<[i32; 5]> {
    panels
        .iter()
        .filter(|r| r.is_positive())
        .map(|r| {
            [
                r.left(),
                r.top(),
                r.right(),
                r.bottom(),
                2. * corner.min(r.width() / 2.).min(r.height() / 2.),
            ]
            .map(|v| (v * scale).round() as i32)
        })
        .collect()
}
fn clip(hwnd: Handle, regions: &[[i32; 5]]) -> bool {
    use windows_sys::Win32::Graphics::Gdi::*;
    // Only the auxiliary blur window is clipped. Windows owns the combined
    // region after SetWindowRgn succeeds. The foreground stays antialiased.
    unsafe {
        let union = CreateRectRgn(0, 0, 0, 0);
        if union.is_null() {
            return false;
        }
        for &[x, y, r, b, d] in regions {
            let part = if d < 2 {
                CreateRectRgn(x, y, r, b)
            } else {
                CreateRoundRectRgn(x, y, r + 1, b + 1, d, d)
            };
            if part.is_null() {
                DeleteObject(union);
                return false;
            }
            let ok = CombineRgn(union, union, part, RGN_OR) != 0;
            DeleteObject(part);
            if !ok {
                DeleteObject(union);
                return false;
            }
        }
        if SetWindowRgn(hwnd, union, 1) == 0 {
            DeleteObject(union);
            return false;
        }
        true
    }
}
#[test]
fn compact_gaps() {
    let rects = [
        Rect::from_min_max(eframe::egui::pos2(5., 40.), eframe::egui::pos2(70., 540.)),
        Rect::from_min_max(eframe::egui::pos2(85., 40.), eframe::egui::pos2(800., 540.)),
        Rect::from_min_max(eframe::egui::pos2(5., 555.), eframe::egui::pos2(800., 595.)),
    ];
    let list = regions(&rects, 30., 1.5);
    assert_eq!(list.len(), 3);
    for (px, py) in [(150, 30), (115, 250), (350, 820)] {
        assert!(
            list.iter()
                .all(|&[l, t, r, b, _]| px < l || px >= r || py < t || py >= b)
        );
    }
    assert_eq!(list[2][4], 60);
}
