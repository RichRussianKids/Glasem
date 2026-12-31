//! Recording starts only from the microphone button. Until the normal send
//! action the note is an in-memory local attachment, just like a pasted photo.
use super::*;
use crate::lang::t;
use anyhow::{Context as _, Result, bail, ensure};
use cpal::traits::{DeviceTrait, StreamTrait};
use grammers_client::{Client, tl};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};
const SECONDS: usize = 110;
pub struct Note {
    bytes: Vec<u8>,
    seconds: i32,
    waveform: Vec<u8>,
}
impl Note {
    pub fn title(&self) -> String {
        format!(
            "{} · {}:{:02}",
            t("Voice message", "Голосовое сообщение"),
            self.seconds / 60,
            self.seconds % 60
        )
    }
    fn attribute(&self) -> tl::types::DocumentAttributeAudio {
        tl::types::DocumentAttributeAudio {
            voice: true,
            duration: self.seconds,
            title: None,
            performer: None,
            waveform: Some(self.waveform.clone()),
        }
    }
    pub async fn upload(&self, c: &Client) -> Result<tl::types::InputMediaUploadedDocument> {
        let file = c
            .upload_stream(
                &mut self.bytes.as_slice(),
                self.bytes.len(),
                "voice.ogg".into(),
            )
            .await?;
        Ok(tl::types::InputMediaUploadedDocument {
            nosound_video: false,
            force_file: false,
            spoiler: false,
            file: file.raw,
            thumb: None,
            mime_type: "audio/ogg".into(),
            attributes: vec![self.attribute().into()],
            stickers: None,
            video_cover: None,
            video_timestamp: None,
            ttl_seconds: None,
        })
    }
}
#[derive(Default)]
struct Feed {
    stop: AtomicBool,
    cancel: AtomicBool,
    failed: AtomicBool,
    paused: AtomicBool,

    samples: AtomicUsize,
    rate: AtomicUsize,
    peaks: Mutex<std::collections::VecDeque<u8>>,
}
impl Feed {
    fn elapsed(&self) -> f32 {
        let rate = self.rate.load(Ordering::Acquire).max(1);
        self.samples.load(Ordering::Acquire) as f32 / rate as f32
    }
}
struct Ready {
    note: Arc<Note>,
    preview: Vec<f32>,
}
fn encode(data: &[f32], rate: u32) -> Result<Ready> {
    ensure!(
        (8000..=192000).contains(&rate)
            && data.len() >= rate as usize / 2
            && data.len() <= rate as usize * SECONDS,
        t(
            "Record at least half a second.",
            "Запишите хотя бы полсекунды."
        )
    );
    let packet = crangram_voip::audio::encode_voice_note(data, rate as f32)?;
    let (preview, _) = crangram_voip::audio::decode_voice_note(&packet.ogg_bytes)?;
    let note = Arc::new(Note {
        bytes: packet.ogg_bytes,
        seconds: packet.duration_secs,
        waveform: packet.waveform,
    });
    Ok(Ready { note, preview })
}
fn mono<T: cpal::Sample>(samples: &[T], channels: usize, limit: usize, out: &mut Vec<f32>) -> f32
where
    f32: cpal::FromSample<T>,
{
    let mut top = 0f32;
    for frame in samples
        .chunks_exact(channels)
        .take(limit.saturating_sub(out.len()))
    {
        let val = frame.iter().map(|x| x.to_sample::<f32>()).sum::<f32>() / channels as f32;
        let val = if val.is_finite() {
            val.clamp(-1., 1.)
        } else {
            0.
        };
        top = top.max(val.abs());
        out.push(val);
    }
    top
}
fn stream<T: cpal::SizedSample>(
    device: &cpal::Device,
    cfg: &cpal::StreamConfig,
    feed: Arc<Feed>,
    pcm: Arc<Mutex<Vec<f32>>>,
) -> Result<cpal::Stream>
where
    f32: cpal::FromSample<T>,
{
    let channels = cfg.channels as usize;
    let limit = cfg.sample_rate.0 as usize * SECONDS;
    let fail = feed.clone();
    Ok(device.build_input_stream(
        cfg,
        move |chunk: &[T], _| {
            if feed.paused.load(Ordering::Acquire)
                || feed.cancel.load(Ordering::Acquire)
                || feed.stop.load(Ordering::Acquire)
            {
                return;
            }
            let Ok(mut data) = pcm.try_lock() else { return };
            let peak = mono(chunk, channels, limit, &mut data);
            feed.samples.store(data.len(), Ordering::Release);
            if let Ok(mut p) = feed.peaks.try_lock() {
                if p.len() >= 72 {
                    p.pop_front();
                }
                p.push_back((peak.sqrt() * 255.) as u8);
            }
            if data.len() >= limit {
                feed.stop.store(true, Ordering::Release);
            }
        },
        move |_| fail.failed.store(true, Ordering::Release),
        None,
    )?)
}
fn capture(feed: Arc<Feed>) -> Result<Ready> {
    let mic = devices::device(true).context(t(
        "Microphone unavailable. Check Sound and camera.",
        "Микрофон недоступен. Проверьте раздел «Звук и камера».",
    ))?;
    let supported = mic.default_input_config()?;
    let cfg = supported.config();
    let rate = cfg.sample_rate.0;
    ensure!(
        (8000..=192000).contains(&rate) && cfg.channels > 0,
        "Invalid input format"
    );
    let pcm = Arc::new(Mutex::new(Vec::with_capacity(rate as usize * SECONDS)));
    let recording = match supported.sample_format() {
        cpal::SampleFormat::F32 => stream::<f32>(&mic, &cfg, feed.clone(), pcm.clone())?,
        cpal::SampleFormat::I16 => stream::<i16>(&mic, &cfg, feed.clone(), pcm.clone())?,
        cpal::SampleFormat::U16 => stream::<u16>(&mic, &cfg, feed.clone(), pcm.clone())?,
        cpal::SampleFormat::I32 => stream::<i32>(&mic, &cfg, feed.clone(), pcm.clone())?,
        _ => bail!(t(
            "Unsupported microphone format",
            "Неподдерживаемый формат микрофона"
        )),
    };
    recording.play()?;
    feed.rate.store(rate as usize, Ordering::Release);
    let mut last = Instant::now();
    let mut n = 0;
    while !feed.stop.load(Ordering::Acquire) {
        if feed.cancel.load(Ordering::Acquire) {
            bail!("cancelled");
        }
        let samples = feed.samples.load(Ordering::Acquire);
        if samples != n || feed.paused.load(Ordering::Acquire) {
            last = Instant::now();
            n = samples;
        }
        ensure!(
            !feed.failed.load(Ordering::Acquire) && last.elapsed() < Duration::from_secs(8),
            t(
                "Microphone stopped. Check Windows permissions.",
                "Микрофон недоступен. Проверьте разрешения Windows."
            )
        );
        std::thread::sleep(Duration::from_millis(18));
    }
    drop(recording);

    ensure!(!feed.cancel.load(Ordering::Acquire), "cancelled");
    let data = pcm
        .lock()
        .map_err(|_| anyhow::anyhow!("Audio buffer unavailable"))?;
    encode(&data, rate)
}
pub struct Recorder {
    chat: i64,
    feed: Arc<Feed>,
    rx: mpsc::Receiver<Result<Ready>>,
    ready: Option<Ready>,
    player: Option<gallery::Player>,
    error: Option<String>,
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.feed.cancel.store(true, Ordering::Release);
    }
}
impl Recorder {
    #[cfg(feature = "preview")]
    pub fn sample(chat: i64) -> Self {
        let feed = Arc::new(Feed::default());
        feed.rate.store(48000, Ordering::Relaxed);
        feed.samples.store(14 * 48000, Ordering::Relaxed);
        feed.paused.store(true, Ordering::Relaxed);
        feed.stop.store(true, Ordering::Relaxed);
        feed.peaks
            .lock()
            .unwrap()
            .extend((0..72).map(|p| ((p as f32 * 0.37).sin().abs() * 150. + 45.) as u8));
        Self {
            chat,
            feed,
            rx: mpsc::channel().1,
            player: None,
            error: None,
            ready: Some(Ready {
                note: Arc::new(Note {
                    bytes: vec![],
                    seconds: 14,
                    waveform: vec![],
                }),
                preview: vec![],
            }),
        }
    }
    pub fn start(chat: i64, ctx: Context) -> Self {
        let feed = Arc::new(Feed::default());
        let rec = feed.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(capture(rec));
            ctx.request_repaint();
        });
        Self {
            chat,
            feed,
            rx,
            ready: None,
            player: None,
            error: None,
        }
    }
    fn paint(&mut self, ui: &mut Ui, accent: Color32) {
        let active = self.ready.is_none() && self.error.is_none();
        if active {
            match self.rx.try_recv() {
                Ok(Ok(audio)) => self.ready = Some(audio),
                Ok(Err(err)) => self.error = Some(err.to_string()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some(t("Recording interrupted", "Запись прервана").into())
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let paused = self.feed.paused.load(Ordering::Acquire);
        let stopping = self.feed.stop.load(Ordering::Acquire);
        let elapsed = self.feed.elapsed();
        let color = if paused || stopping {
            accent
        } else {
            Color32::from_rgb(255, 104, 111)
        };
        ui.horizontal(|ui| {
            let r = ui.allocate_space(Vec2::splat(28.)).1;
            glyph(ui.painter(), r.center(), "mic", color);
            ui.strong(if self.ready.is_some() {
                t("Preview", "Прослушивание")
            } else if stopping {
                t("Preparing…", "Обработка…")
            } else if paused {
                t("Paused", "Пауза")
            } else {
                t("Recording", "Запись")
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.monospace(format!(
                    "{}:{:02} / 1:50",
                    elapsed as u32 / 60,
                    elapsed as u32 % 60
                ));
            });
        });
        let r = ui.allocate_space(vec2(ui.available_width(), 48.)).1;
        ui.painter().rect_filled(r, 10, white(10));
        if let Ok(peaks) = self.feed.peaks.try_lock() {
            for i in 0usize..72 {
                let x = r.left() + 8. + i as f32 * (r.width() - 16.) / 71.;
                let v = peaks
                    .get(i.checked_sub(72 - peaks.len()).unwrap_or(72))
                    .copied()
                    .unwrap_or_default();
                let y = 1. + v as f32 / 255. * 17.;
                ui.painter().line_segment(
                    [pos2(x, r.center().y - y), pos2(x, r.center().y + y)],
                    Stroke::new(2.2_f32, color),
                );
            }
        }
        if let Some(err) = &self.error {
            ui.colored_label(Color32::LIGHT_RED, err);
        }
        if self.player.as_ref().is_some_and(|p| p.sink.empty()) {
            self.player = None;
        }
        if let Some(ready) = &self.ready {
            if let Some(p) = &self.player {
                if p.bar(ui, true) {
                    self.player = None;
                }
            } else if ui.button(t("Listen", "Прослушать")).clicked() {
                match gallery::Player::new(
                    self.chat,
                    0,
                    gallery::Track::Voice(ready.preview.clone()),
                    ready.note.title(),
                ) {
                    Ok(p) => self.player = Some(p),
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        } else if active && !stopping {
            ui.horizontal(|ui| {
                if ui
                    .button(if paused {
                        t("Resume", "Продолжить")
                    } else {
                        t("Pause", "Пауза")
                    })
                    .clicked()
                {
                    self.feed.paused.store(!paused, Ordering::Release);
                }
                if ui
                    .add_enabled(elapsed >= 0.5, Button::new(t("Stop", "Остановить")))
                    .clicked()
                {
                    self.feed.stop.store(true, Ordering::Release);
                }
            });
        }
        ui.ctx().request_repaint_after(Duration::from_millis(60));
    }
}
impl Glasem {
    pub fn recording_ui(&mut self, ctx: &Context) {
        let Some(rec) = &mut self.account.recording else {
            return;
        };
        if self.account.selected != Some(rec.chat)
            || self.account.call.is_some()
            || self.account.dial.is_some()
        {
            self.account.recording = None;
            return;
        }
        if !ctx.input(|i| i.focused) {
            rec.feed.paused.store(true, Ordering::Release);
            if let Some(p) = &rec.player {
                p.sink.pause();
            }
        }
        let mut close = false;
        let mut attach = false;
        Modal::new(Id::new("record-note"))
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(21, 29, 40))
                    .inner_margin(18)
                    .corner_radius(18),
            )
            .show(ctx, |ui| {
                ui.set_width(365.);
                ui.spacing_mut().item_spacing.y = 10.;
                rec.paint(ui, self.prefs.accent());
                ui.weak(t(
                    "Only stored in memory. Attach, then press Send in the chat.",
                    "Запись хранится в памяти. Прикрепите её и нажмите «Отправить» в чате.",
                ));
                ui.horizontal(|ui| {
                    if ui.button(t("Discard", "Отменить")).clicked() {
                        close = true;
                    }
                    if rec.ready.is_some()
                        && ui
                            .button(t("Attach voice message", "Прикрепить запись"))
                            .clicked()
                    {
                        attach = true;
                    }
                });
            });
        if attach && let Some(ready) = rec.ready.take() {
            let d = self.account.drafts.entry(rec.chat).or_default();
            if d.edit.is_none() && !d.has_attachment() {
                d.voice = Some(ready.note);
            }
            close = true;
        }
        if close {
            self.account.recording = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_capture_is_bounded() {
        let mut samples = vec![];
        mono(
            &[1., -1., 0.25, 0.75, f32::NAN, 0., 0., 1.],
            2,
            3,
            &mut samples,
        );
        assert_eq!(samples, vec![0., 0.5, 0.]);
        mono(&[1., 1.], 2, 3, &mut samples);
        assert_eq!(samples.len(), 3);
        assert!(encode(&samples, 48000).is_err());
    }
    #[test]
    fn voice_note_round_trip_without_microphone() {
        let mut raw = vec![0f32; 44100];
        for (i, x) in raw.iter_mut().enumerate() {
            *x = 0.16 * (i as f32 * 0.063).sin();
        }
        let recording = encode(&raw, 44100).unwrap();
        let a = recording.note.attribute();
        assert!(a.voice && a.duration == 1 && a.waveform.is_some());
        assert!(recording.note.bytes.starts_with(b"OggS"));
        assert!((46_000..=50_000).contains(&recording.preview.len()));
        assert!(recording.preview.iter().any(|x| x.abs() > 0.01));
        assert!(matches!(
            gallery::track(recording.note.bytes.clone()).unwrap(),
            gallery::Track::Voice(_)
        ));
        let mut d = Draft {
            voice: Some(recording.note),
            ..Default::default()
        };
        assert!(d.valid());
        d.detach();
        assert!(!d.valid());
    }
}
