use super::*;
use chrono::{DateTime, Local};
use grammers_client::{Client, tl};
use grammers_session::types::{PeerKind, PeerRef};

#[derive(Clone, Copy, Default)]
pub enum Presence {
    #[default]
    Unknown,
    Online(i32),
    Seen(i32),
    Recently,
    Week,
    Month,
}
pub fn presence(s: &tl::enums::UserStatus) -> Presence {
    use tl::enums::UserStatus::*;
    match s {
        Online(v) => Presence::Online(v.expires),
        Offline(v) if v.was_online > 0 => Presence::Seen(v.was_online),
        Recently(_) => Presence::Recently,
        LastWeek(_) => Presence::Week,
        LastMonth(_) => Presence::Month,
        _ => Presence::Unknown,
    }
}
impl Chat {
    pub fn online(&self) -> bool {
        !self.own_dialog
            && !self.bot
            && matches!(self.presence, Presence::Online(t) if i64::from(t)>Local::now().timestamp())
    }
    pub fn subtitle(&self) -> String {
        if self.own_dialog {
            return "Сохранённые сообщения".into();
        }
        if self.group {
            return "Группа".into();
        }
        if self.channel {
            return "Канал".into();
        }
        if self.bot {
            return "Бот".into();
        }
        if self.id == 777000 {
            return "Уведомления Telegram".into();
        }
        if self.online() {
            return "в сети".into();
        }
        match self.presence {
            Presence::Seen(t) => last_seen(t, Local::now()),
            Presence::Online(_) | Presence::Recently => "был(а) недавно".into(),
            Presence::Week => "был(а) на этой неделе".into(),
            Presence::Month => "был(а) в этом месяце".into(),
            Presence::Unknown => "Время посещения недоступно".into(),
        }
    }
}
fn last_seen(t: i32, now: DateTime<Local>) -> String {
    let Some(time) = DateTime::from_timestamp(t.into(), 0) else {
        return "Время посещения недоступно".into();
    };
    let time = time.with_timezone(&Local);
    let when = match (now.date_naive() - time.date_naive()).num_days() {
        0 => "сегодня".into(),
        1 => "вчера".into(),
        _ => time.format("%d.%m.%Y").to_string(),
    };
    format!("был(а) {when} в {}", time.format("%H:%M"))
}
use crate::gallery::{Item, Tab};
pub enum Change {
    Mute(bool),
    Name(String, String),
}
pub async fn change(client: Client, peer: PeerRef, op: &Change) -> anyhow::Result<()> {
    match op {
        Change::Mute(mute) => {
            let ok = client
                .invoke(&tl::functions::account::UpdateNotifySettings {
                    peer: tl::types::InputNotifyPeer { peer: peer.into() }.into(),
                    settings: tl::types::InputPeerNotifySettings {
                        show_previews: None,
                        silent: None,
                        mute_until: Some(if *mute { i32::MAX } else { 0 }),
                        sound: None,
                        stories_muted: None,
                        stories_hide_sender: None,
                        stories_sound: None,
                    }
                    .into(),
                })
                .await?;
            anyhow::ensure!(ok, "Telegram не подтвердил изменение уведомлений");
        }
        Change::Name(first, last) => {
            anyhow::ensure!(
                peer.id.kind() == PeerKind::User && !first.is_empty(),
                "Введите имя"
            );
            client
                .invoke(&tl::functions::contacts::AddContact {
                    add_phone_privacy_exception: false,
                    id: (&peer).into(),
                    first_name: first.clone(),
                    last_name: last.clone(),
                    phone: String::new(),
                    note: None,
                })
                .await?;
        }
    }
    Ok(())
}
#[derive(Default)]
pub struct Details {
    address: String,
    about: String,
    count: Option<i32>,
}
#[derive(Default)]
pub struct Card {
    pub saved: bool,
    pub tab: Tab,
    pub items: Vec<Item>,
    pub more: bool,
    pub busy: bool,
    pub failed: bool,
    pub edit: Option<(String, String)>,
    qr: bool,
    selected: Option<usize>,
    pub chat: Chat,
    pub details: Option<Option<Details>>,
}
pub async fn load(client: Client, peer: PeerRef) -> anyhow::Result<Details> {
    let reply = match peer.id.kind() {
        PeerKind::User => {
            let tl::enums::users::UserFull::Full(f) = client
                .invoke(&tl::functions::users::GetFullUser { id: (&peer).into() })
                .await?;
            let tl::enums::UserFull::Full(u) = f.full_user;
            return Ok(Details {
                address: u
                    .business_location
                    .map(|tl::enums::BusinessLocation::Location(v)| v.address)
                    .unwrap_or_default(),
                about: u.about.unwrap_or_default(),
                count: None,
            });
        }
        PeerKind::Chat => {
            client
                .invoke(&tl::functions::messages::GetFullChat {
                    chat_id: peer.id.bare_id_unchecked(),
                })
                .await?
        }
        PeerKind::Channel => {
            client
                .invoke(&tl::functions::channels::GetFullChannel {
                    channel: (&peer).into(),
                })
                .await?
        }
    };
    let tl::enums::messages::ChatFull::Full(f) = reply;
    Ok(match f.full_chat {
        tl::enums::ChatFull::Full(c) => Details {
            about: c.about,
            ..Default::default()
        },
        tl::enums::ChatFull::ChannelFull(c) => Details {
            about: c.about,
            count: c.participants_count,
            address: match c.location {
                Some(tl::enums::ChannelLocation::Location(v)) => v.address,
                _ => String::new(),
            },
        },
        _ => Details::default(),
    })
}
impl Glasem {
    pub fn open_profile(&mut self, c: &Chat) {
        let details = if self.account.stage == Stage::Demo {
            Some(Some(Details {
                about: "Фотография · путешествия".into(),
                address: "Санкт-Петербург".into(),
                count: None,
            }))
        } else if self.link.tx.send(Request::Profile(c.id)).is_err() {
            Some(None)
        } else {
            None
        };
        self.account.profile = Some(Card {
            chat: c.clone(),
            details,
            more: self.account.stage == Stage::Chats,
            ..Default::default()
        });
    }
}
#[test]
fn statuses() {
    let mut c = Chat {
        presence: Presence::Online(1),
        ..Default::default()
    };
    assert!(!c.online());
    c.presence = Presence::Week;
    assert!(!c.subtitle().contains(':'));
    let now = Local::now();
    assert!(last_seen(now.timestamp() as i32, now).contains("сегодня"));
    c.bot = true;
    assert_eq!(c.subtitle(), "Бот");
}
fn block() -> Frame {
    Frame::NONE
        .fill(white(12))
        .corner_radius(17)
        .inner_margin(12)
}
fn row(ui: &mut Ui, kind: &str, value: &str, icon: &str, color: Color32) {
    if value.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(30.), Sense::hover());
        ui.painter().rect_filled(r, 9, color);
        label(
            ui.painter(),
            r.center(),
            Align2::CENTER_CENTER,
            icon,
            17.,
            true,
            INK,
        );
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 4.).max(60.));
            ui.spacing_mut().item_spacing.y = 0.;
            if ui
                .add(Button::new(RichText::new(value).size(14.).strong()).frame(false))
                .on_hover_text("Скопировать")
                .clicked()
            {
                ui.ctx().copy_text(value.to_owned());
            }
            ui.label(RichText::new(kind).size(12.).color(DIM));
        });
    });
}
fn qr(ui: &mut Ui, url: &str) {
    if let Ok(code) = qrcode::QrCode::new(url) {
        let n = code.width();
        let size = 5. / ui.ctx().pixels_per_point().max(1.);
        let (r, _) = ui.allocate_exact_size(Vec2::splat(size * (n + 8) as f32), Sense::hover());
        ui.painter().rect_filled(r, 8, Color32::WHITE);
        for y in 0..n {
            for x in 0..n {
                if code[(x, y)] == qrcode::Color::Dark {
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            r.min + vec2((x + 4) as f32, (y + 4) as f32) * size,
                            Vec2::splat(size),
                        ),
                        0,
                        Color32::BLACK,
                    );
                }
            }
        }
    }
}
impl Glasem {
    pub fn profile_view(&mut self, ctx: &Context) {
        let Some(mut card) = self.account.profile.take() else {
            return;
        };
        let c = self
            .account
            .chats
            .iter()
            .find(|c| c.id == card.chat.id)
            .unwrap_or(&card.chat)
            .clone();
        let id = c.id;
        let user = !c.channel && !c.group && !c.bot && !c.own_dialog;
        let live = self.account.stage == Stage::Chats;
        let ready = live && self.pending.is_none();
        let mut open = true;
        let mut goto = false;
        let mut find = false;
        let phone = if !c.phone.is_empty() && c.phone.bytes().all(|b| b.is_ascii_digit()) {
            format!("+{}", c.phone)
        } else {
            String::new()
        };
        let link = format!("https://t.me/{}", c.username);
        let area = ctx.content_rect();
        Window::new("Профиль")
            .id(Id::new(("contact-card", id)))
            .title_bar(false)
            .resizable(false)
            .default_pos(pos2((area.right() - 384.).max(4.), 48.))
            .default_size(vec2(340., (area.height() - 94.).max(265.)))
            .frame(
                Frame::NONE
                    .corner_radius(22)
                    .fill(tint(25, 27, 33, 255))
                    .stroke(Stroke::new(1_f32, white(24)))
                    .inner_margin(14),
            )
            .show(ctx, |ui| {
                ui.set_width(340.);
                ui.horizontal(|ui| {
                    if icon(ui, "close", "Закрыть", false) {
                        open = false;
                    }
                    ui.label(
                        RichText::new(if c.channel {
                            "Канал"
                        } else if c.group {
                            "Группа"
                        } else {
                            "Профиль"
                        })
                        .font(font(17., true)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.visuals_mut().button_frame = false;
                        ui.menu_button(RichText::new("⋮").size(23.), |ui| {
                            if ui.button("Копировать ID").clicked() {
                                ctx.copy_text(id.to_string());
                                ui.close();
                            }
                            if !c.username.is_empty() && ui.button("Скопировать ссылку").clicked()
                            {
                                ctx.copy_text(link.clone());
                                ui.close();
                            }
                            if ui.button("Поиск по переписке").clicked() {
                                find = true;
                                goto = true;
                                ui.close();
                            }
                        });
                        if user
                            && ui
                                .button(RichText::new("✎").size(21.))
                                .on_hover_text("Редактировать контакт")
                                .clicked()
                        {
                            card.edit = if card.edit.is_none() {
                                Some((c.name.clone(), String::new()))
                            } else {
                                None
                            };
                        }
                    });
                });
                ScrollArea::vertical()
                    .id_salt(("card-body", id))
                    .max_height((area.height() - 140.).max(180.))
                    .show(ui, |ui| {
                        ui.set_width(334.);
                        ui.vertical_centered(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(102.), Sense::hover());
                            if let Some(img) = self.account.avatars.get(&id) {
                                Image::new(img).corner_radius(51).paint_at(ui, r);
                            } else {
                                avatar(ui.painter(), r.center(), 51., id, &c.name, 51);
                            }
                            ui.add_space(6.);
                            ui.label(RichText::new(&c.name).font(font(21., true)));
                            if c.verified {
                                ui.colored_label(MINT, "Подтверждённый аккаунт");
                            }
                            ui.colored_label(if c.online() { MINT } else { DIM }, c.subtitle());
                        });
                        ui.add_space(6.);
                        ui.horizontal(|ui| {
                            let button = |s: &str| {
                                Button::new(RichText::new(s).size(13.5))
                                    .min_size(vec2(105., 48.))
                                    .fill(white(14))
                                    .corner_radius(14)
                            };
                            if ui
                                .add_enabled(live && !phone.is_empty() && user, button("☎  Звонок"))
                                .on_hover_text("Позвонить по номеру через Windows")
                                .on_disabled_hover_text("Нет доступного номера")
                                .clicked()
                                && !dial(&phone)
                            {
                                self.error =
                                    "Выберите приложение для телефонных звонков в Windows".into();
                            }
                            if ui
                                .add_enabled(
                                    ready,
                                    button(if c.muted {
                                        "Вкл. звук"
                                    } else {
                                        "Без звука"
                                    }),
                                )
                                .clicked()
                            {
                                self.request(Request::Change(id, Change::Mute(!c.muted)));
                            }
                            eframe::egui::containers::menu::MenuButton::from_button(button(
                                "•••  Ещё",
                            ))
                            .ui(ui, |ui| {
                                if ui
                                    .add_enabled(
                                        self.pending.is_none(),
                                        Button::new("Перейти в чат"),
                                    )
                                    .clicked()
                                {
                                    goto = true;
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        self.pending.is_none(),
                                        Button::new("Поиск по переписке"),
                                    )
                                    .clicked()
                                {
                                    find = true;
                                    goto = true;
                                    ui.close();
                                }
                                if ui.button("Копировать ID").clicked() {
                                    ctx.copy_text(id.to_string());
                                    ui.close();
                                }
                                if !c.username.is_empty() && ui.button("QR-код профиля").clicked()
                                {
                                    card.qr = !card.qr;
                                    ui.close();
                                }
                            });
                        });
                        if let Some((first, last)) = &mut card.edit {
                            block().show(ui, |ui| {
                                ui.label("Контакт Telegram");
                                ui.add(TextEdit::singleline(first).hint_text("Имя").char_limit(64));
                                ui.add(
                                    TextEdit::singleline(last)
                                        .hint_text("Фамилия")
                                        .char_limit(64),
                                );
                                if ui
                                    .add_enabled(
                                        ready && !first.trim().is_empty(),
                                        Button::new("Сохранить контакт"),
                                    )
                                    .clicked()
                                {
                                    self.request(Request::Change(
                                        id,
                                        Change::Name(first.trim().into(), last.trim().into()),
                                    ));
                                }
                            });
                        }
                        block().show(ui, |ui| {
                            ui.set_width(310.);
                            let blue = Color32::from_rgb(39, 146, 224);
                            let green = Color32::from_rgb(43, 165, 102);
                            row(ui, "Телефон", &phone, "☎", green);
                            if !c.username.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.allocate_ui(vec2(260., 39.), |ui| {
                                        row(
                                            ui,
                                            "Имя пользователя",
                                            &format!("@{}", c.username),
                                            "@",
                                            blue,
                                        )
                                    });
                                    if ui.button("QR").on_hover_text("QR-код профиля").clicked()
                                    {
                                        card.qr = !card.qr;
                                    }
                                });
                                if card.qr {
                                    ui.vertical_centered(|ui| qr(ui, &link));
                                }
                            }
                            match &card.details {
                                None => {
                                    ui.spinner();
                                }
                                Some(None) => {
                                    ui.small("Описание недоступно");
                                }
                                Some(Some(info)) => {
                                    row(ui, "Местоположение", &info.address, "⌖", green);
                                    if let Some(n) = info.count {
                                        ui.label(format!(
                                            "{} · {n}",
                                            if c.channel {
                                                "Подписчики"
                                            } else {
                                                "Участники"
                                            }
                                        ));
                                    }
                                    if !info.about.is_empty() {
                                        ui.label(self.prefs.display(&info.about));
                                    }
                                }
                            }
                            if self.prefs.show_id || (phone.is_empty() && c.username.is_empty()) {
                                ui.small(format!("ID   {id}"));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            for (tab, name) in [
                                (Tab::Media, "Медиа"),
                                (Tab::Saved, "Сохранённое"),
                                (Tab::Files, "Файлы"),
                                (Tab::Links, "Ссылки"),
                            ] {
                                let active = tab == card.tab;
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(name).size(13.).color(if active {
                                                MINT
                                            } else {
                                                DIM
                                            }),
                                        )
                                        .fill(if active {
                                            white(22)
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .corner_radius(13)
                                        .min_size(vec2(70., 32.)),
                                    )
                                    .clicked()
                                    && !active
                                {
                                    card.tab = tab;
                                    card.items.clear();
                                    card.more = live;
                                    card.failed = false;
                                    card.busy = false;
                                    card.selected = None;
                                    card.saved = false;
                                }
                            }
                        });
                        if let Some(i) = card.selected
                            && let Some(item) = card.items.get(i)
                        {
                            if ui.button("‹  Назад к списку").clicked() {
                                card.selected = None;
                            }
                            if let Some(img) = self
                                .account
                                .photos
                                .get(&(id, item.id))
                                .filter(|_| card.tab == Tab::Media)
                                .or(item.image.as_ref())
                            {
                                ui.add(
                                    Image::new(img)
                                        .max_width(326.)
                                        .max_height(280.)
                                        .corner_radius(10),
                                );
                            }
                            ui.label(&item.text);
                            if card.tab == Tab::Links {
                                for url in item.text.split_whitespace().filter(|s| {
                                    s.starts_with("https://") || s.starts_with("http://")
                                }) {
                                    ui.hyperlink_to(snippet(url, 36), url);
                                }
                            }
                            if ui.button("Скопировать текст").clicked() {
                                ctx.copy_text(item.text.clone());
                            }
                            if matches!(card.tab, Tab::Files | Tab::Media)
                                && ui
                                    .add_enabled(ready, Button::new("Сохранить файл…"))
                                    .clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .set_file_name(if item.photo {
                                        "photo.jpg"
                                    } else if item.video {
                                        "video.mp4"
                                    } else {
                                        "document.bin"
                                    })
                                    .save_file()
                            {
                                self.request(Request::Download(id, item.id, path));
                            }
                            if card.saved {
                                ui.colored_label(MINT, "Файл сохранён");
                            }
                        } else {
                            let mut clicked = None;
                            if card.tab == Tab::Media {
                                Grid::new(("gallery", id))
                                    .num_columns(3)
                                    .spacing([3., 3.])
                                    .show(ui, |ui| {
                                        for (i, item) in card.items.iter().enumerate() {
                                            let (r, resp) = ui.allocate_exact_size(
                                                Vec2::splat(109.),
                                                Sense::click(),
                                            );
                                            if let Some(img) = &item.image {
                                                Image::new(img).corner_radius(5).paint_at(ui, r);
                                            } else {
                                                ui.painter().rect_filled(r, 5, white(14));
                                                label(
                                                    ui.painter(),
                                                    r.center(),
                                                    Align2::CENTER_CENTER,
                                                    "Медиа",
                                                    12.,
                                                    false,
                                                    DIM,
                                                );
                                            }
                                            if item.video {
                                                label(
                                                    ui.painter(),
                                                    r.left_bottom() + vec2(8., -10.),
                                                    Align2::LEFT_CENTER,
                                                    "▶",
                                                    16.,
                                                    true,
                                                    INK,
                                                );
                                            }
                                            if resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                clicked = Some(i);
                                            }
                                            if i % 3 == 2 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                            } else {
                                for (i, item) in card.items.iter().enumerate() {
                                    if ui
                                        .add(
                                            Button::new(snippet(&item.text, 88))
                                                .wrap()
                                                .min_size(vec2(322., 40.))
                                                .corner_radius(9),
                                        )
                                        .clicked()
                                    {
                                        clicked = Some(i);
                                    }
                                }
                            }
                            if let Some(i) = clicked {
                                card.saved = false;
                                card.selected = Some(i);
                                let item = &card.items[i];
                                if item.photo
                                    && card.tab == Tab::Media
                                    && ready
                                    && !self.account.photos.contains_key(&(id, item.id))
                                {
                                    self.request(Request::Photo(id, item.id));
                                }
                            }
                            if card.failed {
                                if ui.button("Повторить загрузку").clicked() {
                                    card.failed = false;
                                    card.more = true;
                                }
                            } else if card.busy {
                                ui.spinner();
                            } else if card.more
                                && (card.items.is_empty() || ui.button("Показать ещё").clicked())
                            {
                                card.busy = self
                                    .link
                                    .tx
                                    .send(Request::Gallery(
                                        id,
                                        card.tab,
                                        card.items.last().map_or(0, |x| x.id),
                                    ))
                                    .is_ok();
                                card.failed = !card.busy;
                            } else if card.items.is_empty() {
                                ui.vertical_centered(|ui| {
                                    ui.small("Здесь пока пусто");
                                });
                            }
                        }
                    });
            });
        if goto {
            if self.account.selected != Some(id) {
                self.select(id);
            }
            if find {
                self.account.find = Some(String::new());
            }
            open = false;
        }
        if open {
            self.account.profile = Some(card);
        } else if live {
            let _ = self.link.tx.send(Request::Gallery(0, Tab::Media, 0));
        }
    }
}

fn dial(phone: &str) -> bool {
    if !phone
        .strip_prefix('+')
        .is_some_and(|s| (4..=15).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            parent: isize,
            operation: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    let url: Vec<u16> = format!("tel:{phone}").encode_utf16().chain([0]).collect();
    // Only a validated tel URI from an explicit click is handed to the OS.
    unsafe {
        ShellExecuteW(
            0,
            windows_sys::core::w!("open"),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        ) > 32
    }
}
