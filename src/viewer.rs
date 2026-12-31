use super::*;

struct Entry {
    mid: i32,
    name: String,
    date: String,
}
pub struct Viewer {
    peer: i64,
    entries: Vec<Entry>,
    index: usize,
    image: TextureHandle,
    zoom: f32,
    pan: Vec2,
    turns: u8,
    opened: Instant,
    entered: bool,
    was_full: bool,
    full: bool,
    waiting: Option<i32>,
    older: bool,
}

fn fit(size: Vec2, space: Vec2, turns: u8) -> Vec2 {
    let rotated = if turns % 2 == 1 {
        vec2(size.y, size.x)
    } else {
        size
    };
    size * (space / rotated).min_elem()
}
fn button(ui: &mut Ui, c: Pos2, k: &str, tip: &str) -> bool {
    let rect = Rect::from_center_size(c, Vec2::splat(42.));
    let r = ui.interact(rect, ui.id().with(k), Sense::click());
    let t = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.12);
    ui.painter().rect_filled(rect, 12, white((t * 32.) as u8));
    glyph(ui.painter(), c, k, white((174. + 81. * t) as u8));
    r.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}
impl Glasem {
    pub fn copy_photo(&mut self, peer: i64, mid: i32) {
        if self.pending.is_some() {
            self.error = crate::lang::t(
                "Wait for the download to finish, then copy again",
                "Подождите завершения загрузки и повторите копирование",
            )
            .into();
            return;
        }
        self.request(Request::CopyPhoto(peer, mid));
    }
    pub fn open_photo(&mut self, peer: i64, mid: i32) {
        let Some(img) = self.account.photos.get(&(peer, mid)).cloned() else {
            self.account.canceled_photo = false;
            self.request(Request::Photo(peer, mid));
            return;
        };
        if let Some(v) = &mut self.account.viewer {
            if let Some(i) = v.entries.iter().position(|e| e.mid == mid) {
                v.index = i;
                v.image = img;
                v.pan = Vec2::ZERO;
                v.zoom = 1.;
                v.turns = 0;
                v.opened = Instant::now();
            }
            v.waiting = None;
            return;
        }
        let mut entries: Vec<_> =
            if let Some(card) = self.account.profile.as_ref().filter(|c| c.chat.id == peer) {
                card.items
                    .iter()
                    .rev()
                    .filter(|item| item.photo && (!item.concealed || item.id == mid))
                    .map(|item| Entry {
                        mid: item.id,
                        name: item
                            .filename
                            .clone()
                            .unwrap_or_else(|| format!("IMG_{}.jpg", item.id)),
                        date: item.date.clone(),
                    })
                    .collect()
            } else {
                self.account
                    .browser
                    .rows()
                    .or_else(|| self.account.messages.get(&peer))
                    .into_iter()
                    .flatten()
                    .filter(|m| {
                        m.photo
                            && (!m.concealed || m.id == mid)
                            && !m.deleted
                            && !self.account.hidden.contains(&(peer, m.id))
                            && (self.account.revealed.contains(&peer)
                                || !filtered(
                                    self.pattern.as_ref(),
                                    self.prefs.reversed,
                                    m.own,
                                    &m.text,
                                ))
                    })
                    .map(|m| Entry {
                        mid: m.id,
                        name: m
                            .filename
                            .clone()
                            .unwrap_or_else(|| format!("IMG_{}.jpg", m.id)),
                        date: format!("{}  ·  {}", m.day, m.time),
                    })
                    .collect()
            };
        let index = entries
            .iter()
            .position(|e| e.mid == mid)
            .unwrap_or_else(|| {
                entries.push(Entry {
                    mid,
                    name: format!("IMG_{mid}.jpg"),
                    date: String::new(),
                });
                entries.len() - 1
            });
        self.account.viewer = Some(Viewer {
            peer,
            entries,
            index,
            image: img,
            zoom: 1.,
            pan: Vec2::ZERO,
            turns: 0,
            opened: Instant::now(),
            entered: false,
            was_full: false,
            full: true,
            waiting: None,
            older: false,
        });
    }
    pub fn photo_view(&mut self, ctx: &Context) {
        let mut v = self.account.viewer.take().unwrap();
        if !v.entered {
            v.was_full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
            v.entered = true;
        }
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut next = None;
        let album = self
            .account
            .profile
            .as_mut()
            .filter(|c| c.chat.id == v.peer && c.tab == gallery::Tab::Photos);
        let mut total = v.entries.len();
        let mut more = false;
        if let Some(card) = album {
            if v.older && !card.busy {
                v.older = false;
                let mut entries: Vec<_> = card
                    .items
                    .iter()
                    .rev()
                    .filter(|item| item.photo && !item.concealed)
                    .map(|item| Entry {
                        mid: item.id,
                        name: item
                            .filename
                            .clone()
                            .unwrap_or_else(|| format!("IMG_{}.jpg", item.id)),
                        date: item.date.clone(),
                    })
                    .collect();
                if let Some(index) = entries
                    .iter()
                    .position(|entry| entry.mid == v.entries[v.index].mid)
                {
                    v.index = index;
                    std::mem::swap(&mut v.entries, &mut entries);
                    next = index.checked_sub(1);
                }
            }
            total = card
                .items
                .first()
                .and_then(|i| i.total)
                .unwrap_or_default()
                .max(v.entries.len());
            more = card.more && !card.busy && !card.failed;
        }
        let mut fetch_older = false;
        let mut save = false;
        let mut copy = ctx.input_mut(|i| {
            i.consume_key(Modifiers::CTRL, Key::C)
                || i.events
                    .iter()
                    .any(|e| matches!(e, eframe::egui::Event::Copy))
        });
        if self.pending.is_none() {
            v.waiting = None;
        }
        let entry = &v.entries[v.index];
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::from_rgb(27, 29, 32)))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let space = r.shrink2(vec2(72., 60.));
                let hit = ui.interact(space, Id::new("canvas"), Sense::click_and_drag());
                let mut delta = ctx.input(|i| i.smooth_scroll_delta.y / 380. + i.zoom_delta().ln());
                if hit.double_clicked() {
                    v.zoom = if v.zoom > 1. { 1. } else { 2. };
                    v.pan = Vec2::ZERO;
                }
                if hit.dragged() {
                    v.pan += hit.drag_delta();
                }
                close |= button(
                    ui,
                    r.right_top() + vec2(-24., 23.),
                    "close",
                    crate::lang::t("Close  ·  Esc", "Закрыть  ·  Esc"),
                );
                if button(
                    ui,
                    r.right_top() + vec2(-70., 23.),
                    "max",
                    crate::lang::t("Full screen  ·  F11", "Полный экран  ·  F11"),
                ) || ctx.input(|i| i.key_pressed(Key::F11))
                {
                    v.full = !v.full;
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(v.full));
                }
                if button(
                    ui,
                    r.right_top() + vec2(-116., 23.),
                    "min",
                    crate::lang::t("Minimize", "Свернуть"),
                ) {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                let base = r.right_bottom() - vec2(27., 27.);
                copy |= button(
                    ui,
                    base - vec2(186., 0.),
                    "copy",
                    crate::lang::t("Copy photo · Ctrl+C", "Копировать фото · Ctrl+C"),
                );
                if let Some((at, note)) = self.account.notice
                    && note == crate::lang::t("Photo copied", "Фото скопировано")
                    && at.elapsed().as_secs() < 3
                {
                    label(
                        ui.painter(),
                        r.center_top() + vec2(0., 24.),
                        Align2::CENTER_CENTER,
                        crate::lang::t("Photo copied", "Фото скопировано"),
                        14.,
                        true,
                        MINT,
                    );
                    ctx.request_repaint_after(Duration::from_secs(3));
                }
                if button(
                    ui,
                    base,
                    "download",
                    crate::lang::t("Save original", "Сохранить оригинал"),
                ) {
                    save = true;
                }
                if button(
                    ui,
                    base - vec2(46., 0.),
                    "rotate",
                    crate::lang::t("Rotate", "Повернуть"),
                ) || ctx.input(|i| i.key_pressed(Key::R))
                {
                    v.turns = (v.turns + 1) % 4;
                    v.pan = Vec2::ZERO;
                }
                if button(
                    ui,
                    base - vec2(94., 0.),
                    "plus",
                    crate::lang::t("Zoom in", "Увеличить"),
                ) {
                    delta += 0.22;
                }
                if button(
                    ui,
                    base - vec2(140., 0.),
                    "shrink",
                    crate::lang::t("Zoom out", "Уменьшить"),
                ) {
                    delta -= 0.22;
                }
                v.zoom = (v.zoom * delta.exp()).clamp(1., 8.);
                let size = fit(v.image.size_vec2(), space.size(), v.turns) * v.zoom;
                let bounds = if v.turns % 2 == 1 {
                    vec2(size.y, size.x)
                } else {
                    size
                };
                let limit = ((bounds - space.size()) * 0.5).max(Vec2::ZERO);
                v.pan = v.pan.clamp(-limit, limit);
                if v.zoom > 1. {
                    hit.on_hover_cursor(CursorIcon::Grab);
                }
                let t = (v.opened.elapsed().as_secs_f32() / 0.18).min(1.);
                if t < 1. {
                    ctx.request_repaint();
                }
                let step = (1. - t).powi(3);
                let dst =
                    Rect::from_center_size(space.center() + v.pan, size * (1. - 0.035 * step));
                let clip = ui.clip_rect();
                ui.set_clip_rect(space);
                Image::new(&v.image)
                    .rotate(v.turns as f32 * std::f32::consts::FRAC_PI_2, vec2(0.5, 0.5))
                    .tint(white((255. * (1. - step)) as u8))
                    .paint_at(ui, dst);
                ui.set_clip_rect(clip);
                if (v.index > 0 || more)
                    && (button(
                        ui,
                        r.left_center() + vec2(35., 0.),
                        "left",
                        crate::lang::t("Previous photo", "Предыдущее фото"),
                    ) || ctx.input(|i| i.key_pressed(Key::ArrowLeft)))
                {
                    next = v.index.checked_sub(1);
                    fetch_older = next.is_none();
                }
                if v.index + 1 < v.entries.len()
                    && (button(
                        ui,
                        r.right_center() - vec2(35., 0.),
                        "right",
                        crate::lang::t("Next photo", "Следующее фото"),
                    ) || ctx.input(|i| i.key_pressed(Key::ArrowRight)))
                {
                    next = Some(v.index + 1);
                }
                let bottom = r.left_bottom() + vec2(22., -28.);
                label(
                    ui.painter(),
                    bottom,
                    Align2::LEFT_CENTER,
                    crate::localized!(
                        "{}    {} of {}",
                        "{}    {} из {}",
                        snippet(&entry.name, 28),
                        v.index + 1 + (total - v.entries.len()),
                        total
                    ),
                    14.,
                    true,
                    INK,
                );
                label(
                    ui.painter(),
                    r.center_bottom() - vec2(0., 28.),
                    Align2::CENTER_CENTER,
                    &entry.date,
                    14.,
                    false,
                    DIM,
                );
                if self.pending.is_some() || v.older {
                    ui.put(
                        Rect::from_center_size(r.center_top() + vec2(0., 25.), Vec2::splat(20.)),
                        Spinner::new(),
                    );
                } else if !self.error.is_empty() {
                    label(
                        ui.painter(),
                        r.center_top() + vec2(0., 24.),
                        Align2::CENTER_CENTER,
                        snippet(&self.error, 72),
                        14.,
                        false,
                        INK,
                    );
                }
            });
        if close {
            if v.full != v.was_full {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(v.was_full));
            }
            self.account.canceled_photo = v.waiting.is_some();
            ctx.request_repaint();
            return;
        }
        let peer = v.peer;
        if fetch_older
            && let Some(card) = &mut self.account.profile
            && let Some(item) = card.items.last()
        {
            card.busy = self
                .link
                .tx
                .send(Request::Gallery(peer, card.tab, item.id))
                .is_ok();
            v.older = card.busy;
        }
        if copy && self.account.stage == Stage::Chats && v.waiting.is_none() {
            self.copy_photo(peer, entry.mid);
        }
        if (save || ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S)))
            && self.pending.is_none()
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name(
                    std::path::Path::new(&entry.name)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("photo.jpg"),
                )
                .save_file()
        {
            self.request(Request::Download(peer, entry.mid, path));
        }
        let target = next
            .filter(|_| self.pending.is_none())
            .map(|i| v.entries[i].mid);
        v.waiting = target.or(v.waiting);
        self.account.viewer = Some(v);
        if let Some(mid) = target {
            self.open_photo(peer, mid);
        }
    }
}
#[test]
fn photo_arrows_skip_spoilers_even_when_cached() {
    let ctx = Context::default();
    let mut app = test_app();
    app.account.messages.insert(
        6,
        (1..=4)
            .map(|id| Bubble {
                id,
                photo: true,
                concealed: id % 2 == 0,
                ..Default::default()
            })
            .collect(),
    );
    for id in 1..=4 {
        app.account.photos.insert(
            (6, id),
            ctx.load_texture(
                "mock",
                ColorImage::filled([3, 3], INK),
                TextureOptions::LINEAR,
            ),
        );
    }
    app.open_photo(6, 1);
    let list = |v: &Viewer| v.entries.iter().map(|e| e.mid).collect::<Vec<_>>();
    assert_eq!(list(app.account.viewer.as_ref().unwrap()), vec![1, 3]);
    app.account.viewer = None;
    app.open_photo(6, 2);
    assert_eq!(list(app.account.viewer.as_ref().unwrap()), vec![1, 2, 3]);
}
#[test]
fn photo_preserves_aspect_when_rotated() {
    let original = vec2(1920., 1080.);
    let viewport = vec2(1600., 900.);
    assert_eq!(fit(original, viewport, 0), viewport);
    assert_eq!(fit(original, viewport, 1), vec2(900., 506.25));
}
#[test]
fn arrows_and_escape_in_fullscreen() {
    let mut app = test_app();
    app.demo();
    let ctx = Context::default();
    setup(&ctx);
    app.account.messages.insert(
        1,
        (1..=3)
            .map(|id| Bubble {
                id,
                photo: true,
                ..Default::default()
            })
            .collect(),
    );
    app.account.hidden.insert((1, 2));
    for i in [1, 3] {
        app.account.photos.insert(
            (1, i),
            ctx.load_texture(
                "test",
                ColorImage::filled([8, 6], INK),
                TextureOptions::LINEAR,
            ),
        );
    }
    app.open_photo(1, 1);
    for key in [Key::ArrowRight, Key::Escape] {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                events: vec![eframe::egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            },
            |ctx| app.photo_view(ctx),
        );
        let enter = key == Key::ArrowRight;
        assert!(
            out.viewport_output[&ViewportId::ROOT]
                .commands
                .iter()
                .any(|cmd| matches!(cmd,ViewportCommand::Fullscreen(v) if *v==enter))
        );
        if let Some(v) = &app.account.viewer {
            assert_eq!(v.entries[v.index].mid, 3);
        }
    }
    assert!(app.account.viewer.is_none());
}
#[test]
fn copy_shortcut_requests_image() {
    let mut app = test_app();
    app.demo();
    app.account.stage = Stage::Chats;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.link.tx = tx;
    let ctx = Context::default();
    setup(&ctx);
    app.account.messages.insert(
        1,
        vec![Bubble {
            id: 8,
            photo: true,
            text: "Caption".into(),
            ..Default::default()
        }],
    );
    app.account.photos.insert(
        (1, 8),
        ctx.load_texture(
            "sample",
            ColorImage::filled([8, 6], INK),
            TextureOptions::LINEAR,
        ),
    );
    app.open_photo(1, 8);
    let out = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
            events: vec![eframe::egui::Event::Copy],
            ..Default::default()
        },
        |ctx| app.photo_view(ctx),
    );
    assert!(matches!(rx.try_recv(), Ok(Request::CopyPhoto(1, 8))));
    assert!(
        !out.platform_output
            .commands
            .iter()
            .any(|c| matches!(c, OutputCommand::CopyText(_)))
    );
}
