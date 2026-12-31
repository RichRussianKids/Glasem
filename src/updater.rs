//! Opt-in Windows updates. Manual checks read metadata only. For installation,
//! trust only the named, digest-checked Rust package from our GitHub repository.
use crate::lang::t;
use eframe::egui::{Context, Ui};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Cursor, Read, Write},
    sync::mpsc,
    time::Duration,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const REPO: &str = "RichRussianKids/Glasem";
const MAX_ZIP: u64 = 160 << 20;
const MAX_EXE: u64 = 128 << 20;
const CURRENT: &str = env!("CARGO_PKG_VERSION");
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug, Clone, Copy)]
enum Track {
    Beta(u32),
    Stable,
}
fn version(value: &str) -> Option<([u32; 3], Track)> {
    fn number(s: &str) -> Option<u32> {
        if s.len() > 1 && s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    }
    let (base, track) = match value.split_once("-beta.") {
        Some((base, n)) => (base, Track::Beta(number(n)?)),
        None => (value, Track::Stable),
    };
    let mut parts = base.split('.');
    let digits = [
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    ];
    parts.next().is_none().then_some((digits, track))
}
#[derive(Clone, Debug)]
struct Asset {
    tag: String,
    name: String,
    digest: String,
    size: u64,
}
fn find(releases: &[Value], current: &str, betas: bool) -> Option<Asset> {
    let installed = version(current)?;
    releases
        .iter()
        .filter_map(|release| {
            if release.get("draft")?.as_bool()? {
                return None;
            }
            let tag = release["tag_name"].as_str()?;
            let v = tag.strip_prefix('v')?;
            let remote = version(v)?;
            if remote <= installed {
                return None;
            }
            let prerelease = release.get("prerelease")?.as_bool()?;
            if prerelease != matches!(remote.1, Track::Beta(_)) || !betas && prerelease {
                return None;
            }
            let name = format!("Glasem-Rust-{v}-win64.zip");
            let asset = release["assets"]
                .as_array()?
                .iter()
                .find(|a| a["name"].as_str() == Some(&name) && a["state"] == "uploaded")?;
            let size = asset["size"].as_u64()?;
            let digest = asset["digest"].as_str()?;
            let hex = digest.strip_prefix("sha256:")?;
            if hex.len() != 64
                || !hex.bytes().all(|b| b.is_ascii_hexdigit())
                || !(1..=MAX_ZIP).contains(&size)
            {
                return None;
            }
            Some((
                remote,
                Asset {
                    tag: tag.to_owned(),
                    name,
                    digest: digest.to_ascii_lowercase(),
                    size,
                },
            ))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(_, a)| a)
}
fn windows_x64(data: &[u8]) -> bool {
    if data.len() < 64 || !data.starts_with(b"MZ") {
        return false;
    }
    let offset = u32::from_le_bytes(data[60..64].try_into().unwrap()) as usize;
    offset >= 64
        && data
            .get(offset..)
            .is_some_and(|pe| pe.starts_with(b"PE\0\0\x64\x86") && pe.get(24..26) == Some(&[11, 2]))
}
fn unpack(data: Vec<u8>, digest: &str) -> Result<Vec<u8>> {
    use std::fmt::Write as _;
    if data.len() as u64 > MAX_ZIP {
        return Err("archive too large".into());
    }
    let mut hash = String::from("sha256:");
    for byte in Sha256::digest(&data) {
        write!(hash, "{byte:02x}")?;
    }
    if hash != digest {
        return Err("digest mismatch".into());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(data))?;
    let file = archive.by_name("Glasem/Glasem.exe")?;
    let length = file.size();
    if !(64..=MAX_EXE).contains(&length) || !file.is_file() {
        return Err("unexpected file size".into());
    }
    let mut exe = Vec::with_capacity(length as usize);
    file.take(length + 1).read_to_end(&mut exe)?;
    if exe.len() as u64 != length || !windows_x64(&exe) {
        return Err("unexpected executable".into());
    }
    Ok(exe)
}
enum Check {
    Current,
    Found(Asset, Option<Vec<u8>>),
}
fn fetch(current: &str, betas: bool, install: bool) -> Result<Check> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(180)))
        .https_only(true)
        .build()
        .into();
    let tail = if betas { "?per_page=30" } else { "/latest" };
    let response = agent
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases{tail}"
        ))
        .header("User-Agent", "Glasem-updater")
        .call();
    let release: Value = match response {
        Ok(mut r) => r.body_mut().with_config().limit(5 << 20).read_json()?,
        Err(ureq::Error::StatusCode(404)) if !betas => return Ok(Check::Current),
        Err(e) => return Err(e.into()),
    };
    let releases = if betas {
        release.as_array().ok_or("releases")?.as_slice()
    } else {
        std::slice::from_ref(&release)
    };
    let Some(asset) = find(releases, current, betas) else {
        return Ok(Check::Current);
    };
    if !install {
        return Ok(Check::Found(asset, None));
    }
    let data = agent
        .get(format!(
            "https://github.com/{REPO}/releases/download/{}/{}",
            asset.tag, asset.name
        ))
        .header("User-Agent", "Glasem-updater")
        .call()?
        .body_mut()
        .with_config()
        .limit(asset.size)
        .read_to_vec()?;
    if data.len() as u64 != asset.size {
        return Err("size".into());
    }
    let exe = unpack(data, &asset.digest)?;
    Ok(Check::Found(asset, Some(exe)))
}
#[derive(Default)]
pub struct Updater {
    pending: Option<mpsc::Receiver<std::result::Result<Check, ()>>>,
    ready: Option<Check>,
    failed: bool,
    mode: Option<(bool, bool)>,
}
impl Updater {
    fn start(&mut self, ctx: &Context, auto: bool, betas: bool) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.mode = Some((auto, betas));
        self.ready = None;
        self.failed = false;
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch(CURRENT, betas, auto).map_err(|_| ()));
            repaint.request_repaint();
        });
    }
    pub fn tick(&mut self, ctx: &Context, auto: bool, betas: bool) {
        if self.mode != Some((auto, betas)) {
            *self = Self {
                mode: Some((auto, betas)),
                ..Default::default()
            };
            if auto {
                self.start(ctx, auto, betas);
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(response)) => {
                    self.pending = None;
                    self.ready = Some(response);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                _ => {
                    self.pending = None;
                    self.failed = true;
                }
            }
        }
    }
    pub fn panel(&mut self, ui: &mut Ui, auto: &mut bool, betas: &mut bool) -> bool {
        let mut changed = ui
            .checkbox(
                auto,
                t("Update Glasem automatically", "Автообновление Glasem"),
            )
            .changed();
        changed |= ui
            .checkbox(betas, t("Include beta releases", "Включая бета-версии"))
            .changed();
        ui.small(if *auto {
            t(
                "Check GitHub at startup. Verified updates install on exit.",
                "Проверять GitHub при запуске. Устанавливать проверенные обновления при выходе.",
            )
        } else {
            t(
                "A manual check only looks up available releases.",
                "Ручная проверка только показывает доступные версии.",
            )
        });
        if changed {
            *self = Default::default();
            ui.ctx().request_repaint();
        }
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("Checking GitHub…", "Проверяю GitHub…"));
            });
        } else {
            if self.failed {
                ui.label(t(
                    "Could not check or verify the update.",
                    "Не удалось проверить обновление.",
                ));
            }
            match self.ready.as_ref() {
                None => {}
                Some(Check::Current) => {
                    ui.label(t("No newer builds found.", "Новых сборок нет."));
                }
                Some(Check::Found(a, exe)) => {
                    ui.hyperlink_to(
                        format!("Glasem {} · {:.1} MB", a.tag, a.size as f64 / 1048576.),
                        format!("https://github.com/{REPO}/releases/tag/{}", a.tag),
                    );
                    if exe.is_some() {
                        ui.label(t(
                            "Ready to install on exit. Turn off automatic updates to cancel.",
                            "Готово к установке при выходе. Для отмены отключите автообновление.",
                        ));
                    }
                }
            }
            if !matches!(self.ready, Some(Check::Found(_, Some(_))))
                && ui.button(t("Check now", "Проверить сейчас")).clicked()
            {
                self.start(ui.ctx(), *auto, *betas);
            }
        }
        changed
    }
    pub fn install(&mut self, betas: bool) -> io::Result<()> {
        if self.mode == Some((true, betas))
            && let Some(Check::Found(_, Some(bytes))) = self.ready.take()
        {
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
    fn channel_rules_and_numeric_order() {
        use super::*;
        let make = |version: &str| serde_json::json!({"tag_name":format!("v{version}"),"draft":false,"prerelease":version.contains('-'),"assets":[{"name":format!("Glasem-Rust-{version}-win64.zip"),"state":"uploaded","size":70,"digest":format!("sha256:{}","ab".repeat(32))}]});
        let mut hidden = make("0.6.1-beta.21");
        hidden["draft"] = true.into();
        let mut corrupt = make("0.6.1-beta.22");
        corrupt["assets"][0]["digest"] = "bad".into();
        let mut old = make("999.0.0");
        old["assets"][0]["name"] = "Glasem-Web.zip".into();
        let releases = [
            make("0.6.0-beta.10"),
            make("0.6.0-beta.9"),
            make("0.5.0"),
            hidden,
            corrupt,
            old,
        ];
        assert!(find(&releases, "0.6.0-beta.8", false).is_none());
        assert_eq!(
            find(&releases, "0.6.0-beta.8", true).unwrap().tag,
            "v0.6.0-beta.10"
        );
        assert!(find(&releases, "0.6.0-beta.10", true).is_none());
        assert!(find(&releases, "0.6.0", true).is_none());
        assert_eq!(
            find(&[make("0.6.0")], "0.6.0-beta.20", false).unwrap().tag,
            "v0.6.0"
        );
        for bad in [
            "0.6.0-b.2",
            "01.6.0",
            "0.6.0-beta.+9",
            "../0.6.0",
            "0.7.0-beta.2/other",
        ] {
            assert!(version(bad).is_none());
        }
    }
    #[test]
    fn update_requires_a_win64_pe() {
        let mut data = [0u8; 124];
        data[..2].copy_from_slice(b"MZ");
        data[60] = 68;
        data[68..74].copy_from_slice(b"PE\0\0\x64\x86");
        data[92..94].copy_from_slice(&[11, 2]);
        assert!(super::windows_x64(&data));
        for n in 0..94 {
            assert!(!super::windows_x64(&data[..n]));
        }
        data[72] = 0;
        assert!(!super::windows_x64(&data));
    }
    #[test]
    #[ignore = "explicit local package check, read-only"]
    fn verify_local_release() {
        let zip = std::env::var("GLASEM_TEST_ZIP").unwrap();
        let hash = std::env::var("GLASEM_TEST_DIGEST").unwrap();
        let data = std::fs::read(zip).unwrap();
        let exe = super::unpack(data, &hash).unwrap();
        assert!(super::windows_x64(&exe));
        println!("Valid Win64 executable, {} bytes", exe.len());
    }
    #[test]
    #[ignore = "checks public release metadata without executing a package"]
    fn check_live_package() {
        super::fetch(env!("CARGO_PKG_VERSION"), true, false).unwrap();
    }
}
