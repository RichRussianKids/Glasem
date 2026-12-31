//! In-app playback for common Telegram MP4 videos and MP4 animations.
mod decode;
mod mp4;
#[cfg(test)]
mod tests;
use super::*;
use crate::lang::t;
use anyhow::{Context as _, Result, ensure};
use grammers_client::{
    Client,
    media::{Document, Media},
    tl,
};
use grammers_session::types::PeerRef;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
const MAX: usize = 64 * 1024 * 1024;
#[derive(Clone, Copy)]
pub struct Clip {
    pub seconds: u32,
    pub animated: bool,
    pub round: bool,
}
pub fn info(media: &Media) -> Option<Clip> {
    let Media::Document(d) = media else {
        return None;
    };
    if d.raw.spoiler
        || d.raw.ttl_seconds.is_some()
        || d.mime_type() != Some("video/mp4")
        || d.size()? > MAX
    {
        return None;
    }
    let tl::enums::Document::Document(data) = d.raw.document.as_ref()? else {
        return None;
    };
    let mut v = Clip {
        seconds: 0,
        animated: false,
        round: false,
    };
    for attr in &data.attributes {
        match attr {
            tl::enums::DocumentAttribute::Video(meta) => {
                v.seconds = meta.duration.round() as u32;
                v.round = meta.round_message;
            }
            tl::enums::DocumentAttribute::Animated => v.animated = true,
            _ => {}
        }
    }
    Some(v)
}
#[derive(Clone, Copy)]
pub enum Source {
    Message(i32),
    Story(i32, bool),
}
pub struct Fetch {
    source: Source,
    data: mpsc::Sender<Result<Arc<[u8]>>>,
    progress: Arc<AtomicUsize>,
    closed: tokio::sync::oneshot::Receiver<()>,
}
impl Fetch {
    pub async fn run(mut self, c: Client, peer: PeerRef, ctx: Context) {
        tokio::select! {
        _=&mut self.closed=>{},
        result=tokio::time::timeout(Duration::from_secs(240),download(c,peer,self.source,&self.progress))=>{
        let result=result.unwrap_or_else(|_|Err(anyhow::anyhow!(t("Video download timed out","Истекло время загрузки видео"))));
        let _=self.data.send(result);ctx.request_repaint();
        }
        }
    }
}
async fn download(
    c: Client,
    peer: PeerRef,
    source: Source,
    progress: &AtomicUsize,
) -> Result<Arc<[u8]>> {
    let missing = t("Video unavailable", "Видео недоступно");
    let media = match source {
        Source::Message(mid) => {
            let rows = c.get_messages_by_id(peer, &[mid]).await?;
            let m = rows.first().and_then(Option::as_ref).context(missing)?;
            ensure!(
                m.peer_id() == peer.id
                    && matches!(&m.raw,tl::enums::Message::Message(v) if !v.noforwards&&v.ttl_period.is_none()),
                missing
            );
            m.media().context(missing)?
        }
        Source::Story(mid, _) => {
            let tl::enums::stories::Stories::Stories(rows) = c
                .invoke(&tl::functions::stories::GetStoriesById {
                    peer: peer.into(),
                    id: vec![mid],
                })
                .await?;
            rows.stories
                .into_iter()
                .find_map(|s| match s {
                    tl::enums::StoryItem::Item(s) if s.id == mid => match s.media {
                        tl::enums::MessageMedia::Document(d) => {
                            Some(Media::Document(Document::from_raw_media(d)))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .context(missing)?
        }
    };
    ensure!(
        info(&media).is_some(),
        t(
            "Playback supports MP4 files up to 64 MB",
            "Для просмотра нужен MP4 до 64 МБ"
        )
    );
    let size = media
        .size()
        .filter(|s| (1..=MAX).contains(s))
        .context(missing)?;
    let mut input = c.iter_download(&media);
    let mut data = Vec::with_capacity(size);
    while let Some(bytes) = input.next().await? {
        ensure!(bytes.len() <= size - data.len(), missing);
        data.extend_from_slice(&bytes);
        progress.store(data.len() * 100 / size, Ordering::Relaxed);
    }
    ensure!(data.len() == size, missing);
    Ok(Arc::from(data))
}
fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}
pub fn tile(
    ui: &mut Ui,
    width: f32,
    clip: Clip,
    img: Option<&TextureHandle>,
    size: Option<usize>,
) -> bool {
    let width = width.min(if clip.round { 225. } else { 375. }).max(110.);
    let ratio = img.map(|v| v.aspect_ratio()).unwrap_or(1.7).clamp(0.7, 2.1);
    let (r, response) = ui.allocate_exact_size(
        vec2(width, if clip.round { width } else { width / ratio }),
        Sense::hover(),
    );
    let radius = if clip.round { (width / 2.) as u8 } else { 12 };
    attachments::tile(ui, r, img, CornerRadius::same(radius));
    let p = ui.painter();
    p.circle_filled(r.center(), 23., Color32::from_black_alpha(157));
    glyph(p, r.center(), "play", INK);
    let stamp = if clip.animated {
        "GIF".to_owned()
    } else {
        clock(clip.seconds as u64 * 1000)
    };
    let text = if !clip.round
        && let Some(size) = size
    {
        format!("{} · {}", stamp, gallery::filesize(size))
    } else {
        stamp
    };
    let c = if clip.round {
        r.center_bottom() - vec2(0., 22.)
    } else {
        r.left_top() + vec2(65., 18.)
    };
    p.rect_filled(
        Rect::from_center_size(c, vec2(if clip.round { 52. } else { 118. }, 23.)),
        10,
        Color32::from_black_alpha(155),
    );
    label(p, c, Align2::CENTER_CENTER, text, 12., true, INK);
    response.on_hover_cursor(CursorIcon::PointingHand);
    ui.rect_contains_pointer(r)
}
type Track = rodio::Decoder<std::io::Cursor<Arc<[u8]>>>;
fn soundtrack(bytes: Arc<[u8]>, seek: u64) -> Result<Box<Track>> {
    use rodio::Source;
    let count = bytes.len() as u64;
    let mut track = rodio::Decoder::builder()
        .with_data(std::io::Cursor::new(bytes))
        .with_byte_len(count)
        .with_hint("mp4")
        .with_seekable(true)
        .build()?;
    if seek > 0 {
        track
            .try_seek(Duration::from_millis(seek))
            .map_err(|_| anyhow::anyhow!("Audio seek failed"))?;
    }
    Ok(Box::new(track))
}
struct Sound {
    sink: rodio::Sink,
    _output: rodio::OutputStream,
}
impl Sound {
    fn open(decoder: Track) -> Result<Self> {
        let output =
            rodio::OutputStreamBuilder::from_device(devices::device(false).context("No output")?)?
                .open_stream()?;
        let sink = rodio::Sink::connect_new(output.mixer());
        sink.pause();
        sink.append(decoder);
        Ok(Self {
            sink,
            _output: output,
        })
    }
}
pub struct View {
    chat: i64,
    source: Source,
    started: bool,
    repeat: bool,
    _close: tokio::sync::oneshot::Sender<()>,
    rx: mpsc::Receiver<Result<Arc<[u8]>>>,
    progress: Arc<AtomicUsize>,
    bytes: Option<Arc<[u8]>>,
    stream: Option<decode::Stream>,
    texture: Option<TextureHandle>,
    next: Option<(u64, ColorImage)>,
    duration: u64,
    base: u64,
    start: Option<Instant>,
    paused: bool,
    ended: bool,
    audio: Option<Sound>,
    has_audio: bool,
    muted: bool,
    waiting: bool,
    error: Option<String>,
    was_full: bool,
    full: bool,
}
impl View {
    fn new(chat: i64, source: Source, repeat: bool, full: bool) -> (Self, Fetch) {
        let (tx, rx) = mpsc::channel();
        let (done, closed) = tokio::sync::oneshot::channel();
        let progress = Arc::new(AtomicUsize::new(0));
        let job = Fetch {
            source,
            data: tx,
            progress: progress.clone(),
            closed,
        };
        (
            Self {
                chat,
                source,
                started: false,
                repeat,
                _close: done,
                rx,
                progress,
                bytes: None,
                stream: None,
                texture: None,
                next: None,
                duration: 0,
                base: 0,
                start: None,
                paused: false,
                ended: false,
                audio: None,
                has_audio: false,
                muted: false,
                waiting: true,
                error: None,
                was_full: full,
                full,
            },
            job,
        )
    }
    fn time(&self) -> u64 {
        (self.base
            + self
                .start
                .map(|s| s.elapsed().as_millis() as u64)
                .unwrap_or_default())
        .min(self.duration)
    }
    fn pause(&mut self, paused: bool) {
        self.base = self.time();
        self.paused = paused;
        self.start = (!paused && !self.waiting).then(Instant::now);
        if let Some(a) = &self.audio {
            if paused || self.waiting {
                a.sink.pause()
            } else {
                a.sink.play()
            }
        }
    }
    fn seek(&mut self, ctx: &Context, ms: u64) {
        let Some(bytes) = &self.bytes else { return };
        self.stream = None;
        self.next = None;
        self.start = None;
        self.waiting = true;
        self.ended = false;
        self.base = ms.min(self.duration.saturating_sub(100));
        self.audio = None;
        self.stream = Some(decode::Stream::start(bytes.clone(), self.base, ctx.clone()));
    }
    fn tick(&mut self, ctx: &Context) -> Result<()> {
        if self.bytes.is_none() {
            match self.rx.try_recv() {
                Ok(b) => {
                    self.bytes = Some(b?);
                    self.seek(ctx, 0);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    anyhow::bail!(t("Download stopped", "Загрузка остановлена"))
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
            }
        }
        if self.ended {
            if self.repeat && !self.paused {
                self.seek(ctx, 0);
            }
            return Ok(());
        }
        let mut present = None;
        for _ in 0..5 {
            if let Some((pts, _)) = &self.next {
                if *pts > self.time() + 6 && !self.waiting {
                    break;
                }
                present = self.next.take();
                if self.waiting {
                    break;
                }
            }
            let Some(s) = &self.stream else { break };
            match s.frames.try_recv() {
                Ok(decode::Output::Start {
                    duration,
                    audio,
                    track,
                }) => {
                    self.duration = duration;
                    self.has_audio = audio;
                    self.audio = track.and_then(|t| Sound::open(*t).ok());
                    if let Some(a) = &self.audio {
                        a.sink.set_volume(if self.muted { 0. } else { 1. });
                    }
                }
                Ok(decode::Output::Frame(pts, image)) => {
                    self.next = Some((pts, image));
                }
                Ok(decode::Output::End) => {
                    self.stream = None;
                    break;
                }
                Ok(decode::Output::Error) | Err(mpsc::TryRecvError::Disconnected) => {
                    anyhow::bail!(t(
                        "Could not decode this video. Use a standard H.264 MP4 up to 1080p.",
                        "Не удалось воспроизвести видео. Поддерживается обычный MP4 с H.264 до 1080p."
                    ))
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if let Some((pts, image)) = present {
            if let Some(tex) = &mut self.texture {
                tex.set(image, TextureOptions::LINEAR);
            } else {
                self.texture = Some(ctx.load_texture("mp4", image, TextureOptions::LINEAR));
            }
            if self.waiting {
                self.waiting = false;
                self.base = self.base.max(pts);
                self.pause(self.paused);
            }
        }
        if self.stream.is_none() && self.next.is_none() && self.time() >= self.duration {
            self.ended = true;
            self.base = self.duration;
            self.start = None;
            self.audio = None;
        }
        Ok(())
    }
}

impl Glasem {
    pub fn play_video(&mut self, ctx: &Context, chat: i64, source: Source, repeat: bool) {
        if self.account.recording.is_some()
            || self.account.call.is_some()
            || self.account.stage != Stage::Chats
        {
            return;
        }
        if let Some(player) = &self.account.player {
            player.sink.pause();
        }
        let (v, fetch) = View::new(
            chat,
            source,
            repeat,
            ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
        );
        if self.link.tx.send(Request::Video(chat, fetch)).is_ok() {
            self.account.movie = Some(v);
            ctx.request_repaint();
        }
    }
    pub fn movie_ui(&mut self, ctx: &Context) {
        let Some(mut v) = self.account.movie.take() else {
            return;
        };
        if !ctx.input(|i| i.focused) && !v.paused {
            v.pause(true);
        }
        if v.error.is_none()
            && let Err(e) = v.tick(ctx)
        {
            v.error = Some(e.to_string());
            v.stream = None;
            v.audio = None;
            v.waiting = false;
        }
        if v.texture.is_some() && !v.started {
            if let Source::Story(mid, true) = v.source {
                if self.pending.is_none() {
                    self.request(Request::Stories(v.chat, stories::Job::Viewed(mid)));
                    v.started = true;
                }
            } else {
                v.started = true;
            }
        }
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape)) || self.account.call.is_some();
        let mut toggle = ctx.input(|i| i.key_pressed(Key::Space));
        let mut full = ctx.input(|i| i.key_pressed(Key::F11));
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(12, 15, 20))
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    close |= icon(ui, "left", t("Back", "Назад"), false);
                    ui.strong(match v.source {
                        Source::Story(..) => t("Story", "История"),
                        _ => t("Video", "Видео"),
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close |= icon(ui, "close", t("Close", "Закрыть"), false);
                        full |= icon(
                            ui,
                            "max",
                            t("Full screen · F11", "Во весь экран · F11"),
                            v.full,
                        );
                    });
                });
                let size = vec2(ui.available_width(), (ui.available_height() - 62.).max(60.));
                let (r, response) = ui.allocate_exact_size(size, Sense::click());
                if response.double_clicked() {
                    full = true;
                } else {
                    toggle |= response.clicked();
                }
                let p = ui.painter();
                if let Some(tex) = &v.texture {
                    let img = tex.size_vec2();
                    let scale = (size.x / img.x).min(size.y / img.y);
                    Image::new(tex).paint_at(ui, Rect::from_center_size(r.center(), img * scale));
                }
                if let Some(err) = &v.error {
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(r.shrink(30.))
                            .layout(Layout::centered_and_justified(Direction::TopDown)),
                        |ui| {
                            ui.label(RichText::new(err).color(INK).background_color(DEEP));
                        },
                    );
                } else if v.waiting {
                    let text = if v.bytes.is_none() {
                        format!(
                            "{} · {}%",
                            t("Loading video", "Загрузка видео"),
                            v.progress.load(Ordering::Relaxed)
                        )
                    } else {
                        t("Preparing video…", "Подготовка видео…").to_string()
                    };
                    label(p, r.center(), Align2::CENTER_CENTER, text, 16., true, INK);
                } else if v.paused || v.ended {
                    p.circle_filled(r.center(), 32., Color32::from_black_alpha(155));
                    glyph(p, r.center(), if v.ended { "refresh" } else { "play" }, INK);
                }
                if v.error.is_none() && v.duration > 0 {
                    let now = v.time();
                    let mut seek = None;
                    if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                        seek = Some(now.saturating_sub(5000));
                    }
                    if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
                        seek = Some(now + 5000);
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(if v.ended {
                                t("Replay", "Повтор")
                            } else if v.paused {
                                t("Play", "Смотреть")
                            } else {
                                t("Pause", "Пауза")
                            })
                            .clicked()
                        {
                            toggle = true;
                        }
                        ui.monospace(clock(now));
                        let total = v.duration;
                        let (bar, hit) = ui.allocate_exact_size(
                            vec2((ui.available_width() - 215.).max(50.), 28.),
                            Sense::click_and_drag(),
                        );
                        let frac = now as f32 / total as f32;
                        let at = pos2(bar.left() + bar.width() * frac, bar.center().y);
                        let color = self.prefs.accent();
                        let p = ui.painter();
                        p.line_segment(
                            [bar.left_center(), bar.right_center()],
                            Stroke::new(4_f32, white(50)),
                        );
                        p.line_segment([bar.left_center(), at], Stroke::new(4_f32, color));
                        p.circle_filled(at, 5., color);
                        if let Some(pos) = hit.hover_pos() {
                            hit.clone().on_hover_text(clock(
                                (total as f32 * ((pos.x - bar.left()) / bar.width()).clamp(0., 1.))
                                    as u64,
                            ));
                        }
                        if (hit.clicked() || hit.drag_stopped())
                            && let Some(pos) = hit.interact_pointer_pos()
                        {
                            seek = Some(
                                (total as f32 * ((pos.x - bar.left()) / bar.width()).clamp(0., 1.))
                                    as u64,
                            );
                        }
                        ui.monospace(clock(total));
                        if let Some(a) = &v.audio {
                            if icon(
                                ui,
                                if v.muted { "muted" } else { "bell" },
                                t("Sound", "Звук"),
                                !v.muted,
                            ) || ctx.input(|i| i.key_pressed(Key::M))
                            {
                                v.muted = !v.muted;
                                a.sink.set_volume(if v.muted { 0. } else { 1. });
                            }
                        } else if v.has_audio && !v.ended {
                            ui.weak(t("No audio", "Без звука"));
                        }
                        if ui.selectable_label(v.repeat, t("Loop", "Повтор")).clicked() {
                            v.repeat = !v.repeat;
                        }
                    });
                    if toggle {
                        if v.ended {
                            v.paused = false;
                            v.seek(ctx, 0);
                        } else {
                            v.pause(!v.paused);
                        }
                    } else if let Some(ms) = seek {
                        v.seek(ctx, ms);
                    }
                }
            });
        if full && !close {
            v.full = !v.full;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(v.full));
        }
        if close {
            if v.was_full != v.full {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(v.was_full));
            }
            ctx.request_repaint();
        } else {
            if v.error.is_none() && (v.waiting || !v.paused && (!v.ended || v.repeat)) {
                ctx.request_repaint_after(Duration::from_millis(if v.waiting { 70 } else { 15 }));
            }
            self.account.movie = Some(v);
        }
    }
}
