use super::*;
use crate::lang::t;
use std::{fs, io, path::PathBuf, sync::OnceLock};
static SLOT: OnceLock<u64> = OnceLock::new();
pub fn slot() -> u64 {
    *SLOT.get_or_init(|| {
        std::env::args()
            .skip_while(|s| s != "--account")
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or_default()
    })
}
fn root() -> io::Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?)
            .join("Glasem"),
    )
}
fn location(base: PathBuf, id: u64) -> PathBuf {
    if id == 0 {
        base
    } else {
        base.join("accounts").join(id.to_string())
    }
}
pub fn dir() -> io::Result<PathBuf> {
    let d = location(root()?, slot());
    fs::create_dir_all(&d)?;
    Ok(d)
}
pub fn title(id: u64) -> String {
    if id == 0 {
        "Glasem".into()
    } else {
        format!("Glasem · #{}", id.saturating_add(1))
    }
}
fn focus(pid: u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn visit(
        hwnd: windows_sys::Win32::Foundation::HWND,
        param: isize,
    ) -> i32 {
        unsafe {
            let mut p = 0;
            GetWindowThreadProcessId(hwnd, &mut p);
            if p == param as u32
                && IsWindowVisible(hwnd) != 0
                && GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as i32 == 0
            {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
                return 0;
            }
            1
        }
    }
    unsafe {
        EnumWindows(Some(visit), pid as isize);
    }
}
pub fn lock() -> io::Result<Option<fs::File>> {
    let path = dir()?.join("running.lock");
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)?;
    if let Err(e) = file.try_lock() {
        if matches!(e, fs::TryLockError::WouldBlock) {
            if let Ok(pid) = fs::read_to_string(path.with_extension("pid"))
                .unwrap_or_default()
                .trim()
                .parse()
            {
                focus(pid);
            }
            return Ok(None);
        }
        return Err(e.into());
    }
    fs::write(path.with_extension("pid"), std::process::id().to_string())?;
    Ok(Some(file))
}
pub fn open(id: Option<u64>) -> io::Result<()> {
    let base = root()?;
    let id = if let Some(id) = id {
        id
    } else {
        fs::create_dir_all(base.join("accounts"))?;
        let mut n = 1;
        loop {
            match fs::create_dir(location(base.clone(), n)) {
                Ok(()) => break n,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e),
            }
        }
    };
    std::process::Command::new(std::env::current_exe()?)
        .arg("--account")
        .arg(id.to_string())
        .spawn()?;
    Ok(())
}
pub fn label(name: &str) {
    if let Ok(path) = storage::path("label.bin")
        && read(&path).as_deref() != Some(name)
        && let Ok(bytes) = storage::dpapi(name.as_bytes().to_vec(), true)
    {
        let _ = fs::write(path, bytes);
    }
}
fn read(p: &std::path::Path) -> Option<String> {
    String::from_utf8(storage::dpapi(fs::read(p).ok()?, false).ok()?).ok()
}
pub fn panel(ui: &mut Ui, error: &mut String, private: bool) {
    let mut list = vec![0];
    if let Ok(base) = root()
        && let Ok(items) = fs::read_dir(base.join("accounts"))
    {
        for item in items.flatten() {
            if let Ok(n) = item.file_name().to_string_lossy().parse::<u64>()
                && n > 0
                && item.path().is_dir()
            {
                list.push(n);
            }
        }
    }
    list.sort_unstable();
    ui.weak(t(
        "Each account opens in its own window. Keep it open for notifications.",
        "У каждого аккаунта своё окно. Оставьте его открытым для уведомлений.",
    ));
    if message_menu::row(ui, "plus", t("Add account", "Добавить аккаунт")).clicked()
        && let Err(e) = open(None)
    {
        *error = e.to_string();
    }
    ui.separator();
    for n in list {
        let active = n == slot();
        let path = location(root().unwrap_or_default(), n);
        let name = (!private)
            .then(|| read(&path.join("label.bin")))
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| title(n));
        if active {
            ui.strong(name);
            ui.weak(t("Current account", "Текущий аккаунт"));
        } else if message_menu::row(ui, "user", &name).clicked()
            && let Err(e) = open(Some(n))
        {
            *error = e.to_string();
        }
    }
}
#[test]
fn separate_profiles() {
    let base = PathBuf::from("a");
    let dirs = (0..=60)
        .map(|id| location(base.clone(), id))
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(dirs.len(), 61);
    assert!(dirs.contains(&base));
}
