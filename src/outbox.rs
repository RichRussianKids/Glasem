//! Thumbnail strip for the local photo draft. Decode off the UI thread, retain
//! only the selected chat's previews, and discard stale results on change.
use super::*;
use crate::lang::t;
use anyhow::{Result, ensure};
use grammers_client::tl;
use std::{
    io::Read,
    path::PathBuf,
    sync::{Arc, mpsc},
};

const MAX_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone)]
enum Source {
    Path(PathBuf),
    Pasted(Arc<Vec<u8>>),
}
impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Path(a), Self::Path(b)) => a == b,
            (Self::Pasted(a), Self::Pasted(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}
impl Source {
    fn read(&self) -> Result<ColorImage> {
        let mut bytes = Vec::new();
        let data = match self {
            Self::Path(p) => {
                let f = std::fs::File::open(p)?;
                ensure!(f.metadata()?.len() <= MAX_BYTES, "File too large");
                f.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
                bytes.as_slice()
            }
            Self::Pasted(v) => v.as_slice(),
        };
        ensure!(data.len() <= MAX_BYTES as usize, "Image too large");
        let mut reader =
            image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(10000);
        limits.max_image_height = Some(10000);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let img = reader.decode()?.thumbnail(148, 148).into_rgba8();
        Ok(ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            &img,
        ))
    }
}
#[derive(Default)]
pub struct Strip {
    sources: Vec<Source>,
    icons: Vec<Option<TextureHandle>>,
    rx: Option<mpsc::Receiver<(usize, Option<ColorImage>)>>,
}
impl Strip {
    #[cfg(feature = "preview")]
    pub fn example(&mut self, ctx: &Context, d: &mut Draft) {
        if !self.icons.is_empty() {
            return;
        }
        for (i, color) in [
            [184, 100, 47],
            [51, 90, 116],
            [67, 125, 124],
            [118, 83, 147],
        ]
        .into_iter()
        .enumerate()
        {
            let p = PathBuf::from(format!("sample-{i}.png"));
            self.sources.push(Source::Path(p.clone()));
            d.photos.push(p);
            self.icons.push(Some(ctx.load_texture(
                "sample",
                ColorImage::filled([80, 60], Color32::from_rgb(color[0], color[1], color[2])),
                TextureOptions::LINEAR,
            )));
        }
        d.spoiler = true;
    }
    fn update(&mut self, ctx: &Context, d: &Draft) {
        let sources: Vec<_> = d
            .photos
            .iter()
            .cloned()
            .map(Source::Path)
            .chain(d.pasted.iter().cloned().map(Source::Pasted))
            .collect();
        if self.sources != sources {
            let (tx, rx) = mpsc::channel();
            let ui = ctx.clone();
            self.sources = sources.clone();
            self.icons = vec![None; sources.len()];
            self.rx = Some(rx);
            std::thread::spawn(move || {
                for (i, s) in sources.iter().enumerate() {
                    if tx.send((i, s.read().ok())).is_err() {
                        break;
                    }
                    ui.request_repaint();
                }
            });
        }
        if let Some(rx) = &self.rx {
            while let Ok((i, result)) = rx.try_recv() {
                if let Some(slot) = self.icons.get_mut(i) {
                    *slot = result
                        .map(|img| ctx.load_texture("local-preview", img, TextureOptions::LINEAR));
                }
            }
        }
    }
    pub fn draw(&mut self, ui: &mut Ui, d: &mut Draft, hidden: bool) {
        if (d.photos.is_empty() && d.pasted.is_none()) || hidden {
            if !self.sources.is_empty() {
                *self = Default::default();
            }
            return;
        }
        self.update(ui.ctx(), d);
        let mut remove = None;
        let mut mov = None;
        ScrollArea::horizontal()
            .id_salt("before-send")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, img) in self.icons.iter().enumerate() {
                        let (r, hit) = ui.allocate_exact_size(Vec2::splat(75.), Sense::hover());
                        attachments::tile(ui, r, img.as_ref(), CornerRadius::same(11));
                        let p = ui.painter();
                        let at = r.left_top() + vec2(13., 13.);
                        p.circle_filled(at, 10., Color32::from_black_alpha(180));
                        label(
                            p,
                            at,
                            Align2::CENTER_CENTER,
                            (i + 1).to_string(),
                            12.,
                            true,
                            INK,
                        );
                        let button = |at: Pos2, name: &str, tip: &str| {
                            let target = Rect::from_center_size(at, Vec2::splat(24.));
                            let b = ui
                                .interact(target, hit.id.with(name), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(tip);
                            p.circle_filled(
                                at,
                                11.,
                                Color32::from_black_alpha(if b.hovered() { 229 } else { 168 }),
                            );
                            glyph(p, at, name, INK);
                            b.clicked()
                        };
                        if button(
                            r.right_top() + vec2(-13., 13.),
                            "close",
                            t("Remove", "Убрать"),
                        ) {
                            remove = Some(i);
                        }
                        if i > 0
                            && button(
                                r.left_bottom() + vec2(13., -13.),
                                "left",
                                t("Move left", "Сдвинуть влево"),
                            )
                        {
                            mov = Some((i, i - 1));
                        }
                        if i + 1 < self.icons.len()
                            && button(
                                r.right_bottom() - vec2(13., 13.),
                                "right",
                                t("Move right", "Сдвинуть вправо"),
                            )
                        {
                            mov = Some((i, i + 1));
                        }
                    }
                });
            });
        if let Some(i) = remove {
            if d.photos.len() > 1 {
                d.photos.remove(i);
            } else {
                d.detach();
                return;
            }
        } else if let Some((a, b)) = mov {
            d.photos.swap(a, b);
            self.sources.swap(a, b);
            self.icons.swap(a, b);
            // A pending thumbnail still carries its old index. Start a fresh
            // batch only if all images had not finished when the user moved it.
            if self.icons.iter().any(Option::is_none) {
                self.sources.clear();
                self.rx = None;
            }
        }
        ui.checkbox(
            &mut d.spoiler,
            t("Hide photos behind a spoiler", "Скрыть фото под спойлером"),
        );
    }
}
pub fn drop_files(d: &mut Draft, paths: Vec<PathBuf>) -> Result<()> {
    ensure!(
        (1..=10).contains(&paths.len()),
        t("Choose up to 10 photos", "Выберите до 10 фото")
    );
    ensure!(
        paths.iter().all(|v| v.is_file()),
        t("Drop files only", "Перетащите только файлы")
    );
    let photos = paths.iter().all(|p| {
        p.extension()
            .and_then(|v| v.to_str())
            .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "jpeg" | "jpg" | "png"))
    });
    if paths.len() == 1 && !photos && !d.has_attachment() {
        d.file = paths.into_iter().next();
        return Ok(());
    }
    ensure!(
        photos
            && d.photos.len() + paths.len() <= 10
            && (!d.photos.is_empty() || !d.has_attachment()),
        t(
            "Attach up to ten JPG or PNG photos together. Other files need an empty attachment slot.",
            "Объединить можно до 10 JPG или PNG. Для другого файла сначала уберите вложение."
        )
    );
    d.photos.extend(paths);
    Ok(())
}
pub fn photo(file: tl::enums::InputFile, spoiler: bool) -> tl::types::InputMediaUploadedPhoto {
    tl::types::InputMediaUploadedPhoto {
        file,
        spoiler,
        stickers: None,
        ttl_seconds: None,
        live_photo: false,
        video: None,
    }
}

pub fn concealed(media: Option<&grammers_client::media::Media>) -> bool {
    use grammers_client::media::Media;
    match media {
        Some(Media::Photo(v)) => v.is_spoiler(),
        Some(Media::Document(v)) => v.is_spoiler(),
        _ => false,
    }
}
/// Uploaded Telegram media is converted to a reference for sendMultiMedia.
/// Conversion resets the flag. Never silently send a spoiler as plain media.
pub fn album_photo(
    mut media: tl::enums::InputMedia,
    spoiler: bool,
) -> Result<tl::enums::InputMedia> {
    let tl::enums::InputMedia::Photo(ref mut p) = media else {
        anyhow::bail!(t("Could not prepare photo", "Не удалось подготовить фото"));
    };
    p.spoiler = spoiler;
    Ok(media)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spoiler_flag_survives_the_album_reference() {
        let sample = tl::types::InputMediaPhoto {
            spoiler: false,
            id: tl::enums::InputPhoto::Empty,
            live_photo: false,
            ttl_seconds: None,
            video: None,
        };
        for value in [true, false] {
            let result = album_photo(sample.clone().into(), value).unwrap();
            assert!(matches!(result,tl::enums::InputMedia::Photo(p) if p.spoiler==value));
        }
        assert!(album_photo(tl::enums::InputMedia::Empty, true).is_err());
    }
    #[test]
    fn dropping_pictures_keeps_the_whole_album() {
        let folder = tempfile::tempdir().unwrap();
        let mut photos = vec![];
        for name in ["1.PNG", "2.png", "3.png"] {
            let p = folder.path().join(name);
            image::RgbImage::new(200, 100)
                .save_with_format(&p, image::ImageFormat::Png)
                .unwrap();
            photos.push(p);
        }
        assert_eq!(
            Source::Path(photos[0].clone()).read().unwrap().size,
            [148, 74]
        );
        let mut d = Draft::default();
        drop_files(&mut d, photos.clone()).unwrap();
        assert_eq!(d.photos, photos);
        assert!(drop_files(&mut d, vec![photos[0].clone(); 8]).is_err());
        assert_eq!(d.photos, photos);
        d.spoiler = true;
        d.detach();
        assert!(!d.spoiler && !d.has_attachment());
        let ordinary = folder.path().join("note.txt");
        std::fs::write(&ordinary, "sample").unwrap();
        assert!(drop_files(&mut d, vec![ordinary.clone(), photos[1].clone()]).is_err());
        assert!(!d.has_attachment());
        drop_files(&mut d, vec![ordinary.clone()]).unwrap();
        assert_eq!(d.file, Some(ordinary));
    }
}
