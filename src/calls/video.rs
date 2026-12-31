use crangram_voip::tgcalls::{BaselineH264Encoder, TgCallsSession, VideoAccessUnit, VideoRxCodec};
use eframe::egui::{ColorImage, TextureHandle, TextureOptions};
use rust_h264::decoder::{Decoder, Frame};
use std::sync::{
    Arc, Mutex,
    mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub(super) struct Screen {
    image: Arc<Mutex<Option<ColorImage>>>,
    pub camera: bool,
    pub failed: bool,
}
impl Screen {
    pub fn render(&self, ui: &mut eframe::egui::Ui, tex: &mut Option<TextureHandle>) {
        if let Some(img) = self.image.lock().unwrap().take() {
            if let Some(t) = tex {
                t.set(img, TextureOptions::LINEAR);
            } else {
                *tex = Some(ui.ctx().load_texture("remote", img, TextureOptions::LINEAR));
            }
        }
        if let Some(t) = tex.as_ref() {
            ui.add(
                eframe::egui::Image::new(t)
                    .max_width(274.)
                    .max_height(214.)
                    .corner_radius(12),
            );
        } else {
            ui.weak(crate::lang::t(
                "Waiting for H.264 video",
                "Ожидание видео H.264",
            ));
        }
        if self.failed {
            ui.colored_label(
                eframe::egui::Color32::LIGHT_RED,
                crate::lang::t(
                    "Check Windows camera access",
                    "Проверьте доступ к камере в Windows",
                ),
            );
        }
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}
pub(crate) fn rgb(f: &Frame, rotation: i32) -> Option<ColorImage> {
    let (w, h) = (f.width as usize, f.height as usize);
    if w == 0
        || h == 0
        || w > 2048
        || h > 2048
        || f.bit_depth != 8
        || f.y.len() != w * h
        || f.v.len() != w * h / 4
        || f.u.len() != w * h / 4
        || w % 2 + h % 2 != 0
    {
        return None;
    }
    let mut img = image::RgbImage::new(f.width, f.height);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let i = y as usize * w + x as usize;
        let j = y as usize / 2 * (w / 2) + x as usize / 2;
        let l = (f.y[i] as f32 - 16.) * 1.164;
        let u = f.u[j] as f32 - 128.;
        let v = f.v[j] as f32 - 128.;
        *p = image::Rgb([
            (l + 1.596 * v) as u8,
            (l - 0.392 * u - 0.813 * v) as u8,
            (l + 2.017 * u) as u8,
        ]);
    }
    let img = match rotation {
        90 => image::imageops::rotate90(&img),
        180 => image::imageops::rotate180(&img),
        270 => image::imageops::rotate270(&img),
        _ => img,
    };
    Some(ColorImage::from_rgb(
        [img.width() as usize, img.height() as usize],
        &img,
    ))
}
fn capture(tx: SyncSender<Vec<u8>>, stop: Receiver<()>) -> anyhow::Result<()> {
    use nokhwa::{Camera, pixel_format::RgbAFormat, utils::*};
    let format = RequestedFormat::with_formats(
        RequestedFormatType::Closest(CameraFormat::new_from(640, 480, FrameFormat::YUYV, 30)),
        &[FrameFormat::YUYV, FrameFormat::NV12, FrameFormat::RAWRGB],
    );
    let mut camera = Camera::new(CameraIndex::Index(crate::devices::camera()), format)?;
    camera.open_stream()?;
    let mut enc = BaselineH264Encoder::new();
    let mut sent = Instant::now();
    while matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
        let frame = camera.frame()?;
        if sent.elapsed() < Duration::from_millis(100) {
            continue;
        }
        sent = Instant::now();
        let pixels = frame.decode_image::<RgbAFormat>()?;
        let data = enc.encode_rgba(&pixels, pixels.width(), pixels.height());
        let _ = tx.try_send(data);
    }
    camera.stop_stream()?;
    Ok(())
}
pub struct Video {
    decoder: SyncSender<VideoAccessUnit>,
    camera: Option<(SyncSender<()>, Receiver<Vec<u8>>)>,
}
impl Video {
    pub(super) fn new(screen: &Screen) -> Self {
        let (decoder, frames) = sync_channel::<VideoAccessUnit>(4);
        let image = screen.image.clone();
        std::thread::spawn(move || {
            let mut decoder = Decoder::new();
            while let Ok(unit) = frames.recv() {
                if unit.codec != VideoRxCodec::H264 || unit.data.len() > 2_097_152 {
                    continue;
                }
                for nal in rust_h264::nal::parse_annex_b(&unit.data) {
                    if let Ok(Some(f)) = decoder.decode_nal(&nal)
                        && let Some(img) = rgb(&f, unit.rotation_deg)
                    {
                        *image.lock().unwrap() = Some(img);
                    }
                }
            }
        });
        Self {
            decoder,
            camera: None,
        }
    }
    pub fn toggle(&mut self, enabled: bool) {
        self.camera = None;
        if enabled {
            let (tx, rx) = sync_channel(1);
            let (stop, signal) = sync_channel(1);
            std::thread::spawn(move || {
                let _ = capture(tx, signal);
            });
            self.camera = Some((stop, rx));
        }
    }
    pub fn pump(&mut self, tg: &mut TgCallsSession, now: u64) -> anyhow::Result<bool> {
        for unit in tg.drain_video_access_units() {
            if self.decoder.try_send(unit).is_err() {
                tg.request_keyframe(now);
            }
        }
        if let Some((_, rx)) = &self.camera {
            match rx.try_recv() {
                Ok(data) => tg.push_video_annex_b(&data, (now * 90) as u32, now)?,
                Err(TryRecvError::Disconnected) => {
                    self.camera = None;
                    tg.set_local_video_active(false);
                    return Ok(false);
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        Ok(true)
    }
}
#[test]
fn encode_decode_camera_without_devices() {
    let mut enc = BaselineH264Encoder::new();
    let mut dec = Decoder::new();
    let data = enc.encode_rgba(&[90; 64 * 48 * 4], 64, 48);
    for nal in rust_h264::nal::parse_annex_b(&data) {
        dec.decode_nal(&nal).unwrap();
    }
    let frame = dec.flush().unwrap();
    assert!(rgb(&frame, 90).is_some());
}
