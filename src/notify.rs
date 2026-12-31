use super::*;
use crate::lang::t;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicI64, Ordering};
use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::*};
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    pub enabled: bool,
    private: bool,
    groups: bool,
    channels: bool,
    sound: bool,
    preview: bool,
    quiet: bool,
    quiet_from: u16,
    quiet_to: u16,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            enabled: true,
            private: true,
            groups: true,
            channels: true,
            sound: true,
            preview: false,
            quiet: false,
            quiet_from: 22 * 60,
            quiet_to: 8 * 60,
        }
    }
}
impl Options {
    fn quiet_at(&self, minute: u16) -> bool {
        if !self.quiet {
            return false;
        }
        let (a, b) = (self.quiet_from, self.quiet_to);
        if a < b {
            (a..b).contains(&minute)
        } else if a > b {
            minute >= a || minute < b
        } else {
            false
        }
    }
    fn hours(&mut self, ui: &mut Ui, save: &mut bool) {
        *save |= ui
            .checkbox(
                &mut self.quiet,
                t("Quiet hours on this PC", "Тихие часы на этом ПК"),
            )
            .changed();
        if self.quiet {
            for (name, at) in [
                (t("From", "С"), &mut self.quiet_from),
                (t("To", "До"), &mut self.quiet_to),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(54., 24.), Label::new(name));
                    let (mut hour, mut minute) = ((*at / 60).min(23), *at % 60);
                    fn edit(value: &mut u16, max: u16) -> DragValue<'_> {
                        DragValue::new(value)
                            .range(0..=max)
                            .custom_formatter(|n, _| format!("{n:02.0}"))
                    }
                    *save |= ui.add(edit(&mut hour, 23)).changed();
                    ui.label(":");
                    *save |= ui.add(edit(&mut minute, 59)).changed();
                    *at = hour * 60 + minute;
                });
            }
            ui.weak(if self.quiet_from == self.quiet_to {
                t(
                    "Choose different times to enable",
                    "Укажите разное время начала и окончания",
                )
            } else {
                t(
                    "No banners or sounds during these local hours. Calls are unaffected.",
                    "Без баннеров и звука по местному времени. Звонки остаются включёнными.",
                )
            });
        }
    }
    fn allows(&self, c: &Chat, m: &Bubble, focused: bool) -> bool {
        use chrono::Timelike;
        let now = chrono::Local::now();
        self.enabled
            && !self.quiet_at((now.hour() * 60 + now.minute()) as u16)
            && !c.muted_at(now.timestamp())
            && !c.own_dialog
            && !m.own
            && !focused
            && !m.deleted
            && if c.channel {
                self.channels
            } else if c.group {
                self.groups
            } else {
                self.private
            }
    }
    pub fn panel(&mut self, ui: &mut Ui, save: &mut bool) {
        *save |= ui
            .checkbox(
                &mut self.enabled,
                t("Desktop notifications", "Уведомления на рабочем столе"),
            )
            .changed();
        ui.add_enabled_ui(self.enabled, |ui| {
            for (item, name) in [
                (&mut self.private, t("Private chats", "Личные чаты")),
                (&mut self.groups, t("Groups", "Группы")),
                (&mut self.channels, t("Channels", "Каналы")),
                (&mut self.sound, t("Sound", "Звук")),
                (&mut self.preview, t("Message preview", "Текст сообщения")),
            ] {
                *save |= ui.checkbox(item, name).changed();
            }
            self.hours(ui, save);
        });
        ui.weak(t("Right-click a chat to mute or unmute it. Windows controls banner delivery and sound.","Нажмите ПКМ на чат для отключения или включения звука. Показ баннеров и звук зависят от настроек Windows."));
    }
}
const CALLBACK: u32 = WM_APP + 0x3f3;
static OPEN: AtomicI64 = AtomicI64::new(0);
static CHAT: AtomicI64 = AtomicI64::new(0);
pub fn clicked() -> i64 {
    OPEN.swap(0, Ordering::Relaxed)
}
pub fn handle(msg: u32, l: isize) {
    if msg == CALLBACK && (l as u32 == NIN_BALLOONUSERCLICK || l as u32 == WM_LBUTTONUP) {
        OPEN.store(CHAT.load(Ordering::Relaxed), Ordering::Relaxed);
    }
}
fn wide<const N: usize>(s: &str) -> [u16; N] {
    let mut buf = [0; N];
    let mut len = 0;
    for ch in s.chars().filter(|c| !c.is_control()) {
        if len + ch.len_utf16() >= N {
            break;
        }
        len += ch.encode_utf16(&mut buf[len..]).len();
    }
    buf
}
#[derive(Default)]
pub struct Tray {
    hwnd: isize,
    added: bool,
    queue: Option<(i64, String, String, bool)>,
    seen: std::collections::VecDeque<(i64, i64, bool)>,
}
impl Tray {
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd as _,
            uID: 17,
            ..Default::default()
        }
    }
    fn remove(&mut self) {
        if self.added {
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &self.data());
            }
            self.added = false;
        }
    }
    pub fn tick(&mut self, frame: &eframe::Frame, enabled: bool) {
        if !enabled {
            self.queue = None;
            self.remove();
            return;
        }
        let Some((id, title, body, sound)) = self.queue.take() else {
            return;
        };
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return;
        };
        self.hwnd = win.hwnd.get();
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        d.uCallbackMessage = CALLBACK;
        d.szTip = wide(&accounts::title(accounts::slot()));
        unsafe {
            d.hIcon = SendMessageW(d.hWnd, WM_GETICON, ICON_SMALL as _, 0) as _;
            if d.hIcon.is_null() {
                d.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
            }
            if !self.added || Shell_NotifyIconW(NIM_MODIFY, &d) == 0 {
                self.added = Shell_NotifyIconW(NIM_ADD, &d) != 0;
            }
            d.uFlags = NIF_INFO | NIF_REALTIME;
            d.szInfoTitle = wide(&title);
            d.szInfo = wide(&body);
            d.dwInfoFlags = NIIF_NONE | if sound { 0 } else { NIIF_NOSOUND };
            CHAT.store(id, Ordering::Relaxed);
            Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
    }
}
impl Glasem {
    pub fn incoming(&mut self, ctx: &Context, id: i64, m: &Bubble, silent: bool) {
        let active = self.thread_visible(ctx, id);
        let Some(c) = self.account.chats.iter_mut().find(|c| c.id == id) else {
            self.next_sync = Instant::now();
            return;
        };
        let tray = &mut self.account.tray;
        let key = (id, m.album.unwrap_or(i64::from(m.id)), m.album.is_some());
        if tray.seen.contains(&key) {
            return;
        }
        tray.seen.push_back(key);
        if tray.seen.len() > 256 {
            tray.seen.pop_front();
        }
        c.preview = links::preview(&m.text, &m.entities);
        c.time = m.time.clone();
        c.own = m.own;
        c.last_id = m.id;
        if !m.own && (!active || self.prefs.ghost_for(id)) {
            c.unread = c.unread.saturating_add(1);
        }
        let opts = &self.prefs.notifications;
        if !opts.allows(c, m, active)
            || filtered(self.pattern.as_ref(), self.prefs.reversed, m.own, &m.text)
        {
            return;
        }
        let title = if self.prefs.streamer {
            accounts::title(accounts::slot())
        } else {
            c.name.clone()
        };
        let body = if opts.preview && !self.prefs.streamer && id != 777000 && !c.preview.is_empty()
        {
            snippet(&c.preview, 160)
        } else {
            t("New message", "Новое сообщение").into()
        };
        tray.queue = Some((id, title, body, opts.sound && !silent));
    }
}
#[test]
fn respects_mutes_and_surrogate_pairs() {
    let mut o = Options::default();
    let mut c = Chat::default();
    let m = Bubble::default();
    assert!(o.allows(&c, &m, false));
    assert!(!o.allows(&c, &m, true));
    c.mute_until = i32::MAX;
    assert!(!o.allows(&c, &m, false));
    c.mute_until = 0;
    c.channel = true;
    o.channels = false;
    assert!(!o.allows(&c, &m, false));
    assert_eq!(wide::<3>("X😀"), [88, 0, 0]);
}

#[test]
fn nighttime_and_temporary_mutes_expire_at_exact_boundary() {
    let mut options = Options {
        quiet: true,
        ..Default::default()
    };
    assert!(options.quiet_at(22 * 60));
    assert!(options.quiet_at(0));
    assert!(!options.quiet_at(8 * 60));
    options.quiet_from = 60;
    options.quiet_to = 120;
    assert!(options.quiet_at(119));
    assert!(!options.quiet_at(120));
    options.quiet_from = 120;
    assert!(!options.quiet_at(120));
    let chat = Chat {
        mute_until: 900,
        ..Default::default()
    };
    assert!(chat.muted_at(899));
    assert!(!chat.muted_at(900));
}
