use anyhow::{Result, ensure};
use eframe::egui::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

const FILES: [(&str, &str, &str); 2] = [
    (
        "apple-16.json",
        "emoji-datasource@16.0.0/emoji.json",
        "1d602e65be88772bf8cc368ce16b855d719eeddbafe128d471b80203f494d29f",
    ),
    (
        "apple-16.png",
        "emoji-datasource-apple@16.0.0/img/apple/sheets/32.png",
        "0fda48bbcbd5a819c89dc454c6e5f8c6878f5099468373a8f0c1c6799df488c1",
    ),
];
pub struct Sheet {
    pixels: image::RgbaImage,
    index: HashMap<String, (u32, u32)>,
}
impl Sheet {
    pub fn load(download: bool) -> Result<Self> {
        let mut files = Vec::new();
        for (name, url, hash) in FILES {
            let path = crate::storage::path(name)?;
            let data = if download {
                ureq::get(format!("https://cdn.jsdelivr.net/npm/{url}"))
                    .config()
                    .timeout_global(Some(std::time::Duration::from_secs(40)))
                    .build()
                    .call()?
                    .body_mut()
                    .with_config()
                    .limit(12 << 20)
                    .read_to_vec()?
            } else {
                ensure!(path.metadata()?.len() < 12 << 20, "size");
                std::fs::read(&path)?
            };
            use std::fmt::Write as _;
            let mut actual = String::new();
            for byte in Sha256::digest(&data) {
                write!(actual, "{byte:02x}")?;
            }
            ensure!(actual == hash, "digest");
            if download {
                std::fs::write(path, &data)?;
            }
            files.push(data);
        }
        let pixels =
            image::load_from_memory_with_format(&files[1], image::ImageFormat::Png)?.into_rgba8();
        let data: Vec<serde_json::Value> = serde_json::from_slice(&files[0])?;
        let mut index = HashMap::new();
        for base in &data {
            for e in std::iter::once(base).chain(
                base["skin_variations"]
                    .as_object()
                    .into_iter()
                    .flat_map(|m| m.values()),
            ) {
                if e["has_img_apple"] != true {
                    continue;
                }
                let name = e["unified"]
                    .as_str()
                    .unwrap()
                    .split('-')
                    .filter(|s| *s != "FE0F")
                    .collect::<Vec<_>>()
                    .join("-")
                    .to_lowercase();
                let x = e["sheet_x"].as_u64().unwrap() as u32 * 34 + 1;
                let y = e["sheet_y"].as_u64().unwrap() as u32 * 34 + 1;
                ensure!(
                    x + 32 <= pixels.width() && y + 32 <= pixels.height(),
                    "bounds"
                );
                index.insert(name, (x, y));
            }
        }
        ensure!(index.len() > 3000, "missing emoji");
        Ok(Self { pixels, index })
    }
    pub fn texture(&self, ctx: &Context, key: &str) -> Option<TextureHandle> {
        let &(x, y) = self.index.get(key)?;
        let img = image::imageops::crop_imm(&self.pixels, x, y, 32, 32).to_image();
        Some(ctx.load_texture(
            "Apple",
            ColorImage::from_rgba_unmultiplied([32, 32], &img),
            TextureOptions::LINEAR,
        ))
    }
}
#[derive(Default)]
pub struct Source {
    pub sheet: Option<Sheet>,
    task: Option<std::sync::mpsc::Receiver<Option<Sheet>>>,
    failed: bool,
    started: bool,
}
impl Source {
    fn start(&mut self, ctx: &Context, download: bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.task = Some(rx);
        self.started = true;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Sheet::load(download).ok());
            ctx.request_repaint();
        });
    }
    pub fn tick(&mut self, ctx: &Context) -> bool {
        if !self.started {
            self.start(ctx, false);
        }
        if let Some(rx) = &self.task
            && let Ok(result) = rx.try_recv()
        {
            self.task = None;
            self.sheet = result;
            return true;
        }
        false
    }
    pub fn settings(&mut self, ui: &mut Ui) {
        if self.sheet.is_some() {
            ui.label(crate::lang::t(
                "Emoji  ·  Apple Emoji 16",
                "Эмодзи  ·  Apple Emoji 16",
            ));
        } else if self.task.is_some() {
            ui.spinner();
        } else {
            if self.failed {
                ui.weak(crate::lang::t(
                    "Could not load pack",
                    "Не удалось загрузить набор",
                ));
            }
            if ui
                .button(crate::lang::t(
                    "Download Apple Emoji 16",
                    "Загрузить Apple Emoji 16",
                ))
                .on_hover_text(crate::lang::t(
                    "From emoji-datasource-apple via jsDelivr",
                    "Из emoji-datasource-apple через jsDelivr",
                ))
                .clicked()
            {
                self.failed = true;
                self.start(ui.ctx(), true);
            }
        }
    }
}
#[test]
#[ignore = "requires installed Apple sheet"]
fn apple_local() {
    let s = Sheet::load(false).unwrap();
    for k in ["1f600", "1f49a", "2764", "1f44d-1f3fd", "1f469-200d-1f4bb"] {
        assert!(s.index.contains_key(k), "{k}");
    }
}
