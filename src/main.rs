#![windows_subsystem = "windows"]
//! A custom core owns the entire UI and session. The legacy Web entry point
//! remains available for development builds without a pinned native core.
mod edges;
mod glass;
mod settings;
mod updater;
mod wallpaper;
mod web;
use std::os::windows::{
    ffi::OsStringExt,
    io::{FromRawHandle, OwnedHandle},
};

use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

const NATIVE: Option<&str> = option_env!("GLASEM_NATIVE_SHA256");
const ENGINE: &str = if NATIVE.is_some() {
    "core/GlasemCore.exe"
} else {
    "core/AyuGram.exe"
};
const CORE_SHA: &str = "4a16692e919616b4e122685291b9b4bfa74eb5f0b3bf9b8df4920b0cfb45b2a1";

fn verify(path: &Path, expected: &str) -> io::Result<()> {
    let mut hash = Sha256::new();
    let mut file = fs::File::open(path)?;
    use std::{fmt::Write, io::Read};
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let mut digest = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(digest, "{byte:02x}").unwrap();
    }
    if digest != expected {
        return Err(io::Error::other(
            "Файл ядра отличается от проверенного выпуска 7.2.9. Распакуйте пакет Glasem целиком в новую папку.",
        ));
    }
    Ok(())
}

fn profile(base: PathBuf) -> PathBuf {
    base.join("Glasem").join("Desktop")
}

fn resume_engine(pid: u32, client: &Path) -> io::Result<OwnedHandle> {
    use windows_sys::Win32::System::Threading::*;
    // Only the already-running engine next to this verified host may be resumed.
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut path = vec![0u16; 32768];
    let mut size = path.len() as u32;
    use std::os::windows::io::AsRawHandle;
    if unsafe {
        QueryFullProcessImageNameW(handle.as_raw_handle(), 0, path.as_mut_ptr(), &mut size)
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(&path[..size as usize]));
    if path.canonicalize()? != client.canonicalize()? {
        return Err(io::Error::other("Запущено другое ядро."));
    }
    Ok(handle)
}
fn ayu_link(name: &str) -> Option<&'static str> {
    match name {
        "ayu-ghost" => Some("tg://ayusettings?s=ghostModeToggle"),
        "ayu-deleted" => Some("tg://ayusettings?s=saveDeletedMessages"),
        "ayu-edits" => Some("tg://ayusettings?s=saveMessagesHistory"),
        "ayu-settings" => Some("tg://ayusettings"),
        _ => None,
    }
}
fn run() -> io::Result<()> {
    if let Some(expected) = NATIVE {
        return start_native(expected);
    }
    let link = env::args().skip(1).find_map(|s| ayu_link(&s));
    let ayu = env::current_exe()?
        .file_stem()
        .is_some_and(|s| s.eq_ignore_ascii_case("Glasem-Ayu"))
        || env::args().any(|a| a == "--ayu" || a.starts_with("--resume="));
    if !ayu {
        return web::run();
    }
    if link.is_none() && settings::show_running() {
        return Ok(());
    }
    let exe = env::current_exe()?;
    let root = exe.parent().unwrap();
    let client = root.join(ENGINE);
    if !client.is_file() {
        return Err(io::Error::other(
            "Распакуйте архив целиком. Рядом с Glasem.exe должна быть папка core.",
        ));
    }
    verify(&client, NATIVE.unwrap_or(CORE_SHA))?;
    let dir = profile(
        env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("Недоступен LOCALAPPDATA"))?
            .into(),
    );
    fs::create_dir_all(&dir)?;
    let prefs = dir.parent().unwrap().join("appearance.txt");
    let alpha = fs::read_to_string(&prefs)
        .ok()
        .and_then(|v| v.trim().parse::<u8>().ok())
        .filter(|v| glass::LEVELS.contains(v))
        .unwrap_or(glass::LEVELS[1]);
    let resume = env::args().find_map(|s| {
        s.strip_prefix("--resume=")
            .and_then(|v| v.parse::<u32>().ok())
    });
    let child = if let Some(pid) = resume {
        resume_engine(pid, &client)?
    } else {
        let mut cmd = Command::new(&client);
        cmd.current_dir(client.parent().unwrap())
            .arg("-workdir")
            .arg(&dir)
            .arg("-noupdate");
        if let Some(url) = link {
            cmd.args(["--", url]);
        }
        cmd.spawn()?.into()
    };
    glass::run(child, &prefs, alpha, resume.is_some())
}
fn native_command(root: &Path, base: PathBuf, digest: &str) -> io::Result<Command> {
    let client = root.join("core/GlasemCore.exe");
    verify(&client, digest)?;
    let dir = profile(base);
    fs::create_dir_all(&dir)?;
    let mut command = Command::new(&client);
    command
        .current_dir(client.parent().unwrap())
        .arg("-workdir")
        .arg(dir)
        .arg("-noupdate");
    Ok(command)
}

fn start_native(expected: &str) -> io::Result<()> {
    let exe = env::current_exe()?;
    let base =
        env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("Недоступен LOCALAPPDATA"))?;
    // The Qt app owns single-instance IPC, the tray and display settings.
    native_command(exe.parent().unwrap(), base.into(), expected)?.spawn()?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        glass::error(&e.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unified_launch_uses_only_the_pinned_core_and_desktop_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join("core")).unwrap();
        let file = root.join("core/GlasemCore.exe");
        fs::write(&file, b"fixture").unwrap();
        let digest = Sha256::digest(b"fixture")
            .iter()
            .fold(String::new(), |mut s, byte| {
                use std::fmt::Write;
                write!(s, "{byte:02x}").unwrap();
                s
            });
        let command = native_command(root, root.into(), &digest).unwrap();
        assert_eq!(command.get_program(), file.as_os_str());
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args.len(), 3);
        assert_eq!(args[0], "-workdir");
        assert_eq!(args[1], root.join("Glasem/Desktop"));
        assert_eq!(args[2], "-noupdate");
        assert!(!root.join("Glasem/Web").exists());
        fs::write(&file, b"other").unwrap();
        assert!(native_command(root, root.into(), &digest).is_err());
    }
    #[test]
    fn ayu_shortcuts_match_native_controls() {
        let source =
            include_str!("../desktop/Telegram/SourceFiles/ayu/ui/settings/settings_ayu.cpp");
        for key in ["ayu-ghost", "ayu-deleted", "ayu-edits"] {
            let id = ayu_link(key)
                .unwrap()
                .strip_prefix("tg://ayusettings?s=")
                .unwrap();
            assert!(source.contains(&format!("ayu/{id}\"")));
        }
        assert_eq!(ayu_link("ayu-settings"), Some("tg://ayusettings"));
        assert!(ayu_link("https://example.org").is_none());
    }
    #[test]
    fn profile_does_not_reuse_either_client() {
        let base = PathBuf::from("C:/AppData/Local");
        assert_eq!(profile(base.clone()), base.join("Glasem/Desktop"));
        assert_ne!(profile(base.clone()), base.join("AyuGram"));
    }
    #[test]
    fn rejects_mismatched_engine() {
        assert!(verify(Path::new("Cargo.toml"), CORE_SHA).is_err());
    }
    #[test]
    fn full_client_starts_with_qr() {
        let controller =
            include_str!("../desktop/Telegram/SourceFiles/window/window_controller.cpp");
        assert!(controller.contains("Intro::EnterPoint::Qr"));
        let qr = include_str!("../desktop/Telegram/SourceFiles/intro/intro_qr.cpp");
        for symbol in [
            "MTPauth_ExportLoginToken",
            "MTPauth_ImportLoginToken",
            "MTPDupdateLoginToken",
            "_refreshTimer",
        ] {
            assert!(qr.contains(symbol));
        }
    }
}
