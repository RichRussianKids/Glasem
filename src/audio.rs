use super::*;
use crate::gallery::Player;
use grammers_client::{message::Message, tl::enums as t};

#[derive(Clone)]
pub struct Audio {
    pub title: String,
    duration: Duration,
    waveform: Vec<u8>,
    voice: bool,
}

pub fn parse(m: &Message) -> Option<Box<Audio>> {
    let t::Message::Message(message) = &m.raw else {
        return None;
    };
    let t::MessageMedia::Document(media) = message.media.as_ref()? else {
        return None;
    };
    if message.noforwards
        || message.ttl_period.is_some()
        || media.ttl_seconds.is_some()
        || media.spoiler
    {
        return None;
    }
    let t::Document::Document(doc) = media.document.as_ref()? else {
        return None;
    };
    if !(1..=32 * 1024 * 1024).contains(&doc.size) {
        return None;
    }
    from_attributes(&doc.attributes).map(Box::new)
}

fn from_attributes(attributes: &[t::DocumentAttribute]) -> Option<Audio> {
    use t::DocumentAttribute as Attr;
    let audio = attributes.iter().find_map(|attr| {
        if let Attr::Audio(info) = attr {
            Some(info)
        } else {
            None
        }
    })?;
    let title = if audio.voice {
        crate::lang::t("Voice message", "Голосовое сообщение").to_owned()
    } else {
        let name = audio
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                attributes.iter().find_map(|attr| match attr {
                    Attr::Filename(f) if !f.file_name.trim().is_empty() => Some(f.file_name.trim()),
                    _ => None,
                })
            })
            .unwrap_or(crate::lang::t("Audio", "Аудиозапись"));
        if let Some(performer) = audio
            .performer
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            format!("{performer} — {name}")
        } else {
            name.to_owned()
        }
    };
    Some(Audio {
        title,
        duration: Duration::from_secs(audio.duration.max(0) as u64),
        waveform: audio.waveform.as_deref().map(unpack).unwrap_or_default(),
        voice: audio.voice,
    })
}

// Telegram packs five-bit amplitudes consecutively, least significant bit first.
fn unpack(data: &[u8]) -> Vec<u8> {
    let mut peaks = Vec::new();
    let mut bits = 0;
    let mut window = 0u16;
    for byte in data.iter().take(128) {
        window |= (*byte as u16) << bits;
        bits += 8;
        while bits >= 5 {
            peaks.push((window & 31) as u8);
            bits -= 5;
            window >>= 5;
        }
    }
    peaks
}

fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn play_button(ui: &mut Ui, r: Rect, key: Id, playing: bool, enabled: bool) -> bool {
    let response = ui.interact(
        r,
        key,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    let center = r.center();
    let hover = ui
        .ctx()
        .animate_bool_with_time(key, enabled && response.hovered(), 0.12);
    p.circle_filled(
        center,
        r.height() * 0.46 + hover,
        if enabled { MINT } else { white(38) },
    );
    let ink = if enabled { DEEP } else { DIM };
    if playing {
        for x in [-3.5, 3.5] {
            p.rect_filled(
                Rect::from_center_size(center + vec2(x, 0.), vec2(3.2, 14.)),
                2,
                ink,
            );
        }
    } else {
        glyph(p, center, "play", ink);
    }
    enabled
        && response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if playing {
                crate::lang::t("Pause", "Пауза")
            } else {
                crate::lang::t("Play", "Воспроизвести")
            })
            .clicked()
}

fn fraction(r: Rect, pos: Pos2) -> f32 {
    ((pos.x - r.left()) / r.width().max(1.)).clamp(0., 1.)
}

fn line(p: &Painter, r: Rect, ratio: f32, knob: bool) {
    let y = r.center().y;
    let left = pos2(r.left(), y);
    let at = pos2(r.left() + r.width() * ratio, y);
    p.line_segment([left, r.right_center()], Stroke::new(3_f32, white(65)));
    if ratio > 0. {
        p.line_segment([left, at], Stroke::new(3_f32, MINT));
    }
    if knob {
        p.circle_filled(at, 4., MINT);
    }
}

fn progress(
    ui: &mut Ui,
    r: Rect,
    key: Id,
    player: Option<&Player>,
    duration: Duration,
    peaks: &[u8],
) {
    let p = ui.painter_at(r);
    let mut ratio = 0.;
    let mut knob = false;
    if let Some(active) = player
        && !duration.is_zero()
    {
        let pos = active.position();
        ratio = (pos.as_secs_f32() / duration.as_secs_f32()).clamp(0., 1.);
        if !active.sink.is_paused() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        let response = ui
            .interact(r, key, Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);
        knob = response.hovered() || response.dragged();
        if let Some(cursor) = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos())
        {
            let at = fraction(r, cursor);
            let dest = duration.mul_f32(at);
            if response.dragged() {
                ratio = at;
            }
            if response.clicked() || response.drag_stopped() {
                let failed = active.sink.try_seek(dest).is_err();
                ui.data_mut(|d| d.insert_temp(key, failed));
            }
            if ui.data(|d| d.get_temp::<bool>(key)).unwrap_or_default() {
                response.on_hover_text(crate::lang::t(
                    "Cannot seek in this recording",
                    "Не удалось перемотать эту запись",
                ));
            } else {
                response.on_hover_text(clock(dest));
            }
        }
    }
    if peaks.is_empty() {
        line(&p, r.shrink2(vec2(4., 0.)), ratio, knob);
    } else {
        let n = ((r.width() / 4.).floor() as usize).clamp(1, peaks.len());
        let w = r.width() / n as f32;
        for i in 0..n {
            let peak = peaks[i * peaks.len() / n..(i + 1) * peaks.len() / n]
                .iter()
                .copied()
                .max()
                .unwrap_or(0);
            let h = 3. + (r.height() - 4.) * (peak as f32 / 31.);
            let center = pos2(r.left() + (i as f32 + 0.5) * w, r.center().y);
            let col = if (i as f32 + 0.5) / n as f32 <= ratio {
                MINT
            } else {
                white(145)
            };
            p.rect_filled(
                Rect::from_center_size(center, vec2(w.min(4.) * 0.66, h)),
                2,
                col,
            );
        }
    }
}

impl Player {
    fn position(&self) -> Duration {
        self.tempo
            .as_ref()
            .map_or_else(|| self.sink.get_pos(), |t| t.position())
    }
    fn toggle(&self) {
        if self.sink.is_paused() {
            self.sink.play()
        } else {
            self.sink.pause()
        }
    }

    pub fn bar(&self, ui: &mut Ui, enabled: bool) -> bool {
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
        let p = ui.painter_at(r);
        let id = response.id.with(self.source);
        let close = Rect::from_center_size(r.right_center() - vec2(18., 0.), Vec2::splat(34.));
        let wide = r.width() > 340.;
        let volume_x = close.left() - if wide { 100. } else { 0. };
        let x = if let Some(ctrl) = &self.tempo {
            let speed = Rect::from_center_size(pos2(volume_x - 29., r.center().y), vec2(54., 27.));
            let hit = ui
                .interact(speed, id.with("rate"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if enabled && (hit.clicked() || hit.secondary_clicked()) {
                ctrl.cycle(hit.secondary_clicked());
            }
            let active = ctrl.label() != "1×";
            let color = ui.visuals().hyperlink_color;
            p.rect_filled(
                speed,
                12,
                if active {
                    color.gamma_multiply(0.26)
                } else {
                    white(if hit.hovered() { 35 } else { 18 })
                },
            );
            label(
                &p,
                speed.center(),
                Align2::CENTER_CENTER,
                ctrl.label(),
                13.,
                true,
                if active { color } else { INK },
            );
            hit.on_hover_text(crate::lang::t(
                "Voice speed · right-click to go back",
                "Скорость голосового · ПКМ для шага назад",
            ));
            speed.left()
        } else {
            volume_x
        };
        let left = r.left() + 48.;
        let top = r.top() + 10.;
        if play_button(
            ui,
            Rect::from_center_size(r.left_center() + vec2(21., 0.), Vec2::splat(36.)),
            id.with("play"),
            !self.sink.is_paused(),
            enabled,
        ) {
            self.toggle();
        }
        let mut time = clock(self.position());
        if let Some(duration) = self.duration {
            time.push_str(" / ");
            time.push_str(&clock(duration));
            progress(
                ui,
                Rect::from_min_max(pos2(left, r.bottom() - 20.), pos2(x - 14., r.bottom())),
                id.with("seek"),
                Some(self),
                duration,
                &[],
            );
        }
        let label_y = if self.duration.is_some() {
            top
        } else {
            r.center().y
        };
        label(
            &p,
            pos2(x - 14., label_y),
            Align2::RIGHT_CENTER,
            &time,
            13.,
            false,
            DIM,
        );
        let text_right = x - 26. - time.len() as f32 * 7.;
        if text_right > left {
            clipped_line(
                &ui.painter_at(Rect::from_min_max(r.min, pos2(text_right, r.bottom()))),
                pos2(left, label_y),
                &self.title,
                14.,
                true,
                INK,
            );
        }
        if wide {
            let volume = Rect::from_center_size(pos2(volume_x + 46., r.center().y), vec2(74., 25.));
            let slider = ui
                .interact(volume, id.with("volume"), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::PointingHand);
            if (slider.clicked() || slider.dragged())
                && let Some(pos) = slider.interact_pointer_pos()
            {
                self.sink.set_volume(fraction(volume, pos));
            }
            let level = self.sink.volume().clamp(0., 1.);
            line(&p, volume, level, true);
            slider.on_hover_text(crate::localized!(
                "Volume · {:.0} %",
                "Громкость · {:.0} %",
                level * 100.
            ));
        }
        let stop = ui
            .interact(close, id.with("close"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if stop.hovered() {
            p.rect_filled(close, 10, white(21));
        }
        glyph(&p, close.center(), "close", INK);
        stop.on_hover_text(crate::lang::t("Close player", "Закрыть плеер"))
            .clicked()
    }
}

// Return true only when the caller must request a track from Telegram.
#[allow(clippy::too_many_arguments)]
pub fn render(
    ui: &mut Ui,
    a: &Audio,
    id: i64,
    mid: i32,
    width: f32,
    player: &mut Option<Player>,
    enabled: bool,
) -> bool {
    let (r, response) = ui.allocate_exact_size(
        vec2(width.clamp(1., 317.), if a.voice { 56. } else { 66. }),
        Sense::hover(),
    );
    if !ui.is_rect_visible(r) {
        return false;
    }
    let active = player
        .as_ref()
        .filter(|p| p.source == (id, mid) && !p.sink.empty());
    let playing = active.is_some_and(|p| !p.sink.is_paused());
    let key = response.id.with((id, mid));
    let button = Rect::from_center_size(r.left_center() + vec2(22., 0.), Vec2::splat(44.));
    let mut request = false;
    if play_button(ui, button, key.with("play"), playing, enabled || playing) {
        if let Some(p) = active {
            p.toggle();
        } else {
            request = true;
        }
    }
    let p = ui.painter_at(r);
    let left = r.left() + 54.;
    let total = active.and_then(|p| p.duration).unwrap_or(a.duration);
    let detail = if let Some(active) = active {
        format!("{} / {}", clock(active.position()), clock(total))
    } else {
        clock(total)
    };
    if !a.voice {
        clipped_line(&p, pos2(left, r.top() + 10.), &a.title, 15., true, INK);
    }
    if r.width() > 74. {
        let track = Rect::from_min_max(
            pos2(left, r.top() + if a.voice { 3. } else { 21. }),
            pos2(r.right() - 3., r.bottom() - 23.),
        );
        progress(ui, track, key.with("seek"), active, total, &a.waveform);
        clipped_line(&p, pos2(left, r.bottom() - 12.), &detail, 13., false, DIM);
    }
    request
}
#[test]
fn tg_voice_bits() {
    assert_eq!(
        unpack(&[0x41, 0x0c, 0x52, 0xcc, 0x41]),
        [1, 2, 3, 4, 5, 6, 7, 8]
    );
    assert_eq!(unpack(&[0xff, 0xff]), [31, 31, 31]);
    assert!(unpack(&[]).is_empty());
}
#[test]
fn metadata_and_clock() {
    let mut attr = grammers_client::tl::types::DocumentAttributeAudio {
        voice: false,
        title: None,
        performer: Some("Артист".into()),
        duration: 3672,
        waveform: None,
    };
    let filename =
        t::DocumentAttribute::Filename(grammers_client::tl::types::DocumentAttributeFilename {
            file_name: "Трек.mp3".into(),
        });
    let music = from_attributes(&[t::DocumentAttribute::Audio(attr.clone()), filename]).unwrap();
    assert_eq!(music.title, "Артист — Трек.mp3");
    assert_eq!(clock(music.duration), "1:01:12");
    attr.voice = true;
    let voice = from_attributes(&[t::DocumentAttribute::Audio(attr)]).unwrap();
    assert_eq!(
        voice.title,
        crate::lang::t("Voice message", "Голосовое сообщение")
    );
    assert!(from_attributes(&[]).is_none());
}
#[test]
fn seek_clamps_to_track() {
    let r = Rect::from_min_size(pos2(10., 10.), vec2(200., 25.));
    assert_eq!(fraction(r, pos2(-1., 15.)), 0.);
    assert_eq!(fraction(r, pos2(110., 15.)), 0.5);
    assert_eq!(fraction(r, pos2(300., 15.)), 1.);
}
