#![windows_subsystem = "windows"]
//! Glasem owns visual presentation only. The official Qt client owns all
//! Telegram authentication, network access, updates and account storage.
mod glass;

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

fn run() -> io::Result<()> {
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
    let mut child = Command::new(&client)
        .current_dir(client.parent().unwrap())
        .arg("-workdir")
        .arg(&dir)
        .arg("-noupdate")
        .spawn()?;
    glass::run(&mut child, &prefs, alpha)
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
