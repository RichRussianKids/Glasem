//! Opt-in native updates. Only consume the named executable from a
//! stable GitHub asset whose size and digest match the release API.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Cursor, Read, Write},
    sync::mpsc,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const REPO: &str = "RichRussianKids/Glasem";
fn version(value: &str) -> Option<[u32; 3]> {
    let mut parts = value.split('.');
    let result = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(result)
}
fn unpack(data: Vec<u8>, digest: &str) -> Result<Vec<u8>> {
    use std::fmt::Write as _;
    let mut hash = String::from("sha256:");
    for byte in Sha256::digest(&data) {
        write!(hash, "{byte:02x}")?;
    }
    if hash != digest {
        return Err("digest mismatch".into());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(data))?;
    let file = archive.by_name("Glasem/Glasem.exe")?;
    let mut exe = Vec::new();
    file.take(32 << 20).read_to_end(&mut exe)?;
    if exe.len() >= 32 << 20 || !exe.starts_with(b"MZ") {
        return Err("unexpected file".into());
    }
    Ok(exe)
}
fn fetch(current: &str) -> Result<Option<Vec<u8>>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(180)))
        .https_only(true)
        .build()
        .into();
    let release: Value = agent
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .header("User-Agent", "Glasem-updater")
        .call()?
        .body_mut()
        .read_json()?;
    let tag = release["tag_name"].as_str().ok_or("tag")?;
    let v = tag.strip_prefix('v').ok_or("prefix")?;
    let remote = version(v).ok_or("version")?;
    let installed = version(current.split('-').next().unwrap_or(current)).ok_or("current")?;
    if remote < installed || (remote == installed && !current.contains('-')) {
        return Ok(None);
    }
    let name = format!("Glasem-Rust-{v}-win64.zip");
    let asset = release["assets"]
        .as_array()
        .ok_or("assets")?
        .iter()
        .find(|a| a["name"] == name)
        .ok_or("zip")?;
    let digest = asset["digest"].as_str().ok_or("digest")?;
    let data = agent
        .get(format!(
            "https://github.com/{REPO}/releases/download/{tag}/{name}"
        ))
        .call()?
        .body_mut()
        .with_config()
        .limit(160 << 20)
        .read_to_vec()?;
    if asset["size"].as_u64() != Some(data.len() as u64) {
        return Err("size".into());
    }
    Ok(Some(unpack(data, digest)?))
}
#[derive(Default)]
pub struct Updater {
    pending: Option<mpsc::Receiver<std::result::Result<Option<Vec<u8>>, ()>>>,
    ready: Option<Vec<u8>>,
    pub status: &'static str,
    enabled: bool,
}
impl Updater {
    pub fn tick(&mut self, ctx: &eframe::egui::Context, enabled: bool) {
        if !enabled {
            *self = Self::default();
            return;
        }
        if !self.enabled {
            self.enabled = true;
            self.status = crate::lang::t("Checking GitHub…", "Проверяю GitHub…");
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(fetch(env!("CARGO_PKG_VERSION")).map_err(|_| ()));
                repaint.request_repaint();
            });
        }
        if let Some(rx) = &self.pending
            && let Ok(result) = rx.try_recv()
        {
            self.pending = None;
            self.status = match result {
                Ok(Some(bytes)) => {
                    self.ready = Some(bytes);
                    crate::lang::t(
                        "Update will install on exit.",
                        "Обновление установится при выходе.",
                    )
                }
                Ok(None) => crate::lang::t(
                    "No new stable Rust releases.",
                    "Новых стабильных версий Rust нет.",
                ),
                Err(()) => crate::lang::t(
                    "Check failed. Toggle off and on to retry.",
                    "Ошибка проверки. Выключите и включите ещё раз.",
                ),
            };
        }
    }
    pub fn install(&mut self) -> io::Result<()> {
        if let Some(bytes) = self.ready.take() {
            replace(&std::env::current_exe()?, &bytes)?;
        }
        Ok(())
    }
}
fn replace(target: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    let dir = target.parent().ok_or_else(|| {
        io::Error::other(crate::lang::t(
            "Application folder missing",
            "Нет папки приложения",
        ))
    })?;
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    let backup = target.with_extension("exe.previous");
    std::fs::rename(target, &backup)?;
    if let Err(err) = staged.persist_noclobber(target) {
        std::fs::rename(backup, target)?;
        return Err(err.error);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn release_rules() {
        assert!(super::version("0.10.0") > super::version("0.9.9"));
        assert_eq!(super::version("1.0.1-beta"), None);
        assert!(super::unpack(vec![1, 2], "sha256:bad").is_err());
    }
    #[test]
    fn swap_in_temp_dir() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.exe");
        std::fs::write(&path, b"old").unwrap();
        super::replace(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(
            std::fs::read(path.with_extension("exe.previous")).unwrap(),
            b"old"
        );
    }
    #[test]
    #[ignore = "downloads the latest official Glasem package without executing it"]
    fn check_live_package() {
        super::fetch(env!("CARGO_PKG_VERSION")).unwrap();
    }
}
