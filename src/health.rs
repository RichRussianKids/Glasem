//! Local, deliberately small diagnostics. Never serialize panic payloads, account
//! identifiers, arbitrary source paths, messages or the user's configuration.
use super::*;
use crate::lang::t;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
static DISPLAY_LOST: AtomicBool = AtomicBool::new(false);
static SUBMIT_ERRORS: AtomicU32 = AtomicU32::new(0);
static MOD_PRESENT: OnceLock<bool> = OnceLock::new();
const FILE: &str = "last-panic.json";
#[derive(serde::Serialize, serde::Deserialize)]
struct Report {
    version: String,
    source: String,
    line: u32,
    utc: i64,
}
fn filename(value: &str) -> String {
    let base = value.rsplit(['/', '\\']).next().unwrap_or("");
    if base.ends_with(".rs")
        && base.len() <= 64
        && base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        base.to_owned()
    } else {
        "unknown".to_owned()
    }
}
pub fn install() {
    if cfg!(feature = "preview") || std::env::args().any(|a| a == "--demo") {
        return;
    }
    let Ok(path) = storage::path(FILE) else {
        return;
    };
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let (source, line) = info.location().map_or_else(
            || ("unknown".to_string(), 0),
            |l| (filename(l.file()), l.line()),
        );
        let report = Report {
            version: env!("CARGO_PKG_VERSION").into(),
            source,
            line,
            utc: chrono::Utc::now().timestamp(),
        };
        if let Ok(data) = serde_json::to_vec(&report) {
            let _ = std::fs::write(&path, data);
        }
        previous(info);
    }));
}
pub fn display_changed() {
    DISPLAY_LOST.store(true, Ordering::Release);
}
pub fn take_change() -> bool {
    DISPLAY_LOST.swap(false, Ordering::AcqRel)
}
pub fn submit_failed() {
    SUBMIT_ERRORS.fetch_add(1, Ordering::Relaxed);
}
fn has_translucent_windows() -> bool {
    *MOD_PRESENT.get_or_init(|| {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
            System::Diagnostics::ToolHelp::*,
        };
        // Only check modules loaded by this process. No process enumeration or writes.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, std::process::id());
            if snap == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut entry: MODULEENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
            let mut valid = Module32FirstW(snap, &mut entry) != 0;
            let mut found = false;
            while valid {
                let n = entry
                    .szModule
                    .iter()
                    .position(|v| *v == 0)
                    .unwrap_or(entry.szModule.len());
                let name = String::from_utf16_lossy(&entry.szModule[..n]).to_ascii_lowercase();
                if name.starts_with("translucent-windows_") && name.ends_with(".dll") {
                    found = true;
                    break;
                }
                valid = Module32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
            found
        }
    })
}
fn last() -> Option<Report> {
    let path = storage::path(FILE).ok()?;
    if std::fs::metadata(&path).ok()?.len() > 512 {
        return None;
    }
    let report: Report = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (report.version.len() < 48
        && report
            .version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)))
    .then_some(report)
}
pub fn status(ui: &mut Ui, p: &Settings, fallback: bool, active: bool) {
    if has_translucent_windows() && !p.wallpaper {
        ui.colored_label(
            Color32::from_rgb(248, 191, 104),
            t(
                "Translucent Windows is loaded in Glasem.",
                "В Glasem загружен мод Translucent Windows.",
            ),
        );
        ui.small(t("If the glass turns black, exclude this executable in Windhawk → Translucent Windows and restart Glasem.","При чёрном фоне добавьте путь к программе в исключения Windhawk → Translucent Windows и перезапустите Glasem."));
        if ui
            .button(t("Copy app path", "Копировать путь к программе"))
            .clicked()
            && let Ok(path) = std::env::current_exe()
        {
            ui.ctx().copy_text(path.to_string_lossy().to_string());
        }
    }
    ui.collapsing(t("Diagnostics","Диагностика"),|ui|{
 let mode=if p.wallpaper{"Wallpaper"}else if !p.frost{"Off"}else if !active{"Unavailable"}else if fallback{"Acrylic"}else{"Air"};
 let mut report=format!("Glasem {} · {} · {} px\nTint {}% · Shading {}%\nTranslucent Windows: {} · ULW errors: {}",env!("CARGO_PKG_VERSION"),mode,p.blur,p.tint,p.opacity,has_translucent_windows(),SUBMIT_ERRORS.load(Ordering::Relaxed));
 if let Some(log)=last(){report.push_str(&format!("\nLast Rust panic · {} · {}:{} · {}",log.version,filename(&log.source),log.line,log.utc));}
 ui.monospace(&report);
 ui.weak(t("No chat or account data. Nothing is sent automatically.","Без данных аккаунта и переписки. Автоматической отправки нет."));
 if ui.button(t("Copy diagnostics","Копировать диагностику")).clicked(){ui.ctx().copy_text(report);}
 });
}
#[test]
fn omits_paths() {
    assert_eq!(filename(r"C:\Users\someone\src\main.rs"), "main.rs");
    assert_eq!(filename("/example file/private report"), "unknown");
}
