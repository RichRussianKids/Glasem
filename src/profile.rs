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
            return crate::lang::t("Saved messages", "Сохранённые сообщения").into();
        }
        if self.group {
            return crate::lang::t("Group", "Группа").into();
        }
        if self.channel {
            return crate::lang::t("Channel", "Канал").into();
        }
        if self.bot {
            return crate::lang::t("Bot", "Бот").into();
        }
        if self.id == 777000 {
            return crate::lang::t("Telegram notifications", "Уведомления Telegram").into();
        }
        if self.online() {
            return crate::lang::t("online", "в сети").into();
        }
        match self.presence {
            Presence::Seen(t) => last_seen(t, Local::now()),
            Presence::Online(_) | Presence::Recently => {
                crate::lang::t("last seen recently", "был(а) недавно").into()
            }
            Presence::Week => {
                crate::lang::t("last seen within a week", "был(а) на этой неделе").into()
            }
            Presence::Month => {
                crate::lang::t("last seen within a month", "был(а) в этом месяце").into()
            }
            Presence::Unknown => {
                crate::lang::t("Last seen unavailable", "Время посещения недоступно").into()
            }
        }
    }
}
fn last_seen(t: i32, now: DateTime<Local>) -> String {
    let Some(time) = DateTime::from_timestamp(t.into(), 0) else {
        return crate::lang::t("Last seen unavailable", "Время посещения недоступно").into();
    };
    let time = time.with_timezone(&Local);
    let when = match (now.date_naive() - time.date_naive()).num_days() {
        0 => crate::lang::t("today", "сегодня").into(),
        1 => crate::lang::t("yesterday", "вчера").into(),
        _ => time.format("%d.%m.%Y").to_string(),
    };
    crate::localized!(
        "last seen {when} at {}",
        "был(а) {when} в {}",
        time.format("%H:%M")
    )
}
use crate::gallery::{Item, Tab};
pub enum Change {
    Schedule,
    Reminder(tl::enums::InputGroupCall, bool),
    Mute(i32),
    Name(String, String),
}
pub async fn change(client: Client, peer: PeerRef, op: &Change) -> anyhow::Result<()> {
    match op {
        Change::Schedule => {
            let random_id = getrandom::u32().map_err(|_| {
                anyhow::anyhow!(crate::lang::t("Windows RNG error", "Ошибка Windows RNG"))
            })? as i32;
            client
                .invoke(&tl::functions::phone::CreateGroupCall {
                    peer: peer.into(),
                    rtmp_stream: false,
                    random_id,
                    title: None,
                    schedule_date: Some((Local::now().timestamp() + 1800) as i32),
                })
                .await?;
        }
        Change::Reminder(call, subscribed) => {
            client
                .invoke(&tl::functions::phone::ToggleGroupCallStartSubscription {
                    call: call.clone(),
                    subscribed: *subscribed,
                })
                .await?;
        }
        Change::Mute(mute) => {
            let ok = client
                .invoke(&tl::functions::account::UpdateNotifySettings {
                    peer: tl::types::InputNotifyPeer { peer: peer.into() }.into(),
                    settings: tl::types::InputPeerNotifySettings {
                        show_previews: None,
                        silent: None,
                        mute_until: Some(*mute),
                        sound: None,
                        stories_muted: None,
                        stories_hide_sender: None,
                        stories_sound: None,
                    }
                    .into(),
                })
                .await?;
            anyhow::ensure!(
                ok,
                crate::lang::t(
                    "Telegram could not change notifications",
                    "Telegram не подтвердил изменение уведомлений"
                )
            );
        }
        Change::Name(first, last) => {
            anyhow::ensure!(
                peer.id.kind() == PeerKind::User && !first.is_empty(),
                crate::lang::t("Enter a name", "Введите имя")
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
    music: Option<String>,
    channel: Option<(String, Option<String>)>,
    gifts: Option<i32>,
    birthday: Option<String>,
    room: Option<Room>,
    address: String,
    about: String,
    count: Option<i32>,
}
fn song(doc: tl::enums::Document) -> Option<String> {
    let tl::enums::Document::Document(d) = doc else {
        return None;
    };
    let mut filename = None;
    for attr in d.attributes {
        match attr {
            tl::enums::DocumentAttribute::Audio(a) => {
                if let Some(title) = a.title.filter(|s| !s.is_empty()) {
                    return Some(if let Some(p) = a.performer.filter(|s| !s.is_empty()) {
                        format!("{p} — {title}")
                    } else {
                        title
                    });
                }
            }
            tl::enums::DocumentAttribute::Filename(n) => filename = Some(n.file_name),
            _ => {}
        }
    }
    filename
}
pub enum Extra {
    Channel(String),
    Gifts,
}
pub fn extras(ui: &mut Ui, d: &Details) -> Option<Extra> {
    let mut dest = None;
    let mut field = |symbol: &str, value: &str, sub: &str, action: Option<Extra>| {
        let (r, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), 54.),
            if action.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let p = ui.painter_at(r);
        p.rect_filled(
            r,
            13,
            white(if response.hovered() && action.is_some() {
                26
            } else {
                12
            }),
        );
        glyph(&p, r.left_center() + vec2(23., 0.), symbol, MINT);
        let mut job = text::LayoutJob::simple_singleline(value.into(), font(15., true), INK);
        job.wrap = epaint::text::TextWrapping::truncate_at_width((r.width() - 55.).max(40.));
        let g = ui.fonts_mut(|f| f.layout_job(job));
        p.galley(r.min + vec2(46., 6.), g, INK);
        label(
            &p,
            r.min + vec2(46., 28.),
            Align2::LEFT_TOP,
            sub,
            13.,
            false,
            DIM,
        );
        if action.is_some() {
            glyph(&p, r.right_center() - vec2(16., 0.), "right", DIM);
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        if response.clicked() {
            dest = action;
        }
    };
    if let Some(s) = &d.music {
        field(
            "music",
            s,
            crate::lang::t("Profile music", "Музыка профиля"),
            None,
        );
    }
    if let Some((name, user)) = &d.channel {
        field(
            "link",
            name,
            crate::lang::t("Personal channel", "Личный канал"),
            user.clone().map(Extra::Channel),
        );
    }
    if let Some(n) = d.gifts.filter(|n| *n > 0) {
        field(
            "gift",
            &crate::localized!("Gifts · {n}", "Подарки · {n}"),
            crate::lang::t("Open gallery", "Открыть галерею"),
            Some(Extra::Gifts),
        );
    }
    if let Some(b) = &d.birthday {
        field("gift", b, crate::lang::t("Birthday", "День рождения"), None);
    }
    dest
}
struct Room {
    call: tl::enums::InputGroupCall,
    title: String,
    count: i32,
    scheduled: Option<i32>,
    subscribed: bool,
    participants: Vec<String>,
}
async fn room(client: &Client, call: Option<tl::enums::InputGroupCall>) -> Option<Room> {
    let call = call?;
    let tl::enums::phone::GroupCall::Call(data) = client
        .invoke(&tl::functions::phone::GetGroupCall {
            call: call.clone(),
            limit: 24,
        })
        .await
        .ok()?;
    let tl::enums::GroupCall::Call(info) = data.call else {
        return None;
    };
    let mut participants = vec![];
    for tl::enums::GroupCallParticipant::Participant(p) in data.participants {
        if let tl::enums::Peer::User(u) = p.peer
            && !p.left
            && let Some(name) = data.users.iter().find_map(|v| match v {
                tl::enums::User::User(x) if x.id == u.user_id => x.first_name.as_ref(),
                _ => None,
            })
        {
            participants.push(name.clone());
        }
    }
    Some(Room {
        call,
        title: info
            .title
            .unwrap_or_else(|| crate::lang::t("Voice chat", "Голосовой чат").into()),
        count: info.participants_count,
        scheduled: info.schedule_date,
        subscribed: info.schedule_start_subscribed,
        participants,
    })
}
#[derive(Default)]
pub struct Card {
    pub counts: Option<gallery::Counts>,
    pub expanded: bool,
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
                music: u.saved_music.and_then(song),
                gifts: u.stargifts_count,
                birthday: u.birthday.map(|tl::enums::Birthday::Birthday(b)| {
                    format!(
                        "{:02}.{:02}{}",
                        b.day,
                        b.month,
                        b.year.map(|y| format!(".{y}")).unwrap_or_default()
                    )
                }),
                channel: f.chats.into_iter().find_map(|chat| match chat {
                    tl::enums::Chat::Channel(c) if Some(c.id) == u.personal_channel_id => {
                        Some((c.title, c.username))
                    }
                    _ => None,
                }),
                room: None,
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
            room: room(&client, c.call).await,
            about: c.about,
            ..Default::default()
        },
        tl::enums::ChatFull::ChannelFull(c) => Details {
            room: room(&client, c.call).await,
            about: c.about,
            count: c.participants_count,
            gifts: c.stargifts_count,
            address: match c.location {
                Some(tl::enums::ChannelLocation::Location(v)) => v.address,
                _ => String::new(),
            },
            ..Default::default()
        },
        _ => Details::default(),
    })
}
impl Glasem {
    pub fn open_profile(&mut self, c: &Chat) {
        let details = if self.account.stage == Stage::Demo {
            Some(Some(Details {
                room: None,
                about: "Фотография · путешествия".into(),
                address: "Санкт-Петербург".into(),
                music: Some("Sunset.mp3".into()),
                channel: Some(("Путешествия".into(), None)),
                gifts: Some(4),
                birthday: None,
                count: None,
            }))
        } else if self.link.tx.send(Request::Profile(c.id)).is_err() {
            Some(None)
        } else {
            None
        };
        if c.own_dialog && self.account.stage == Stage::Chats {
            let _ = self.link.tx.send(Request::SavedCounts(c.id));
        }
        self.account.profile = Some(Card {
            counts: if c.own_dialog && self.account.stage == Stage::Demo {
                Some(gallery::Counts {
                    chats: Some(21),
                    values: [3041, 1456, 2054, 452, 1642, 1106, 92].map(Some),
                })
            } else {
                None
            },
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
    assert!(last_seen(now.timestamp() as i32, now).contains(crate::lang::t("today", "сегодня")));
    c.bot = true;
    assert_eq!(c.subtitle(), crate::lang::t("Bot", "Бот"));
}
fn action_tile(ui: &mut Ui, kind: &str, title: &str, enabled: bool) -> Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(105., 60.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, enabled && response.hovered(), 0.14);
    let p = ui.painter();
    p.rect_filled(r, 14, white((14. + t * 20.) as u8));
    let color = if enabled { INK } else { white(105) };
    glyph(p, r.center() - vec2(0., 9.), kind, color);
    label(
        p,
        r.center() + vec2(0., 13.),
        Align2::CENTER_CENTER,
        title,
        13.,
        true,
        color,
    );
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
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
        glyph(ui.painter(), r.center(), icon, INK);
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 4.).max(60.));
            ui.spacing_mut().item_spacing.y = 0.;
            if ui
                .add(Button::new(RichText::new(value).size(14.).strong()).frame(false))
                .on_hover_text(crate::lang::t("Copy", "Скопировать"))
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
        let mut photo = None;
        let mut find = false;
        let phone = if !c.phone.is_empty() && c.phone.bytes().all(|b| b.is_ascii_digit()) {
            format!("+{}", c.phone)
        } else {
            String::new()
        };
        let link = format!("https://t.me/{}", c.username);
        let area = ctx.content_rect();
        Window::new(crate::lang::t("Profile","Профиль"))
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
                if c.own_dialog && !card.expanded{
                    ui.horizontal(|ui|{
                        ui.vertical(|ui|{
                            ui.label(RichText::new(crate::lang::t("Saved Messages","Избранное")).font(font(17.,true)));
                            if let Some(n)=card.counts.as_ref().and_then(|c|c.chats){ui.label(RichText::new(crate::localized!("Chats  ·  {n}","Чатов  ·  {n}")).color(DIM));}
                            else if card.counts.is_none(){ui.spinner();}
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if icon(ui,"close",crate::lang::t("Close","Закрыть"),false){open=false;}});
                    });
                    ui.add_space(9.);
                    self.story_buttons(ui,&c);ui.add_space(6.);
                    ui.spacing_mut().item_spacing.y=2.;
                    for (i,(tab,symbol,name)) in gallery::saved().into_iter().enumerate(){
                        let (r,response)=ui.allocate_exact_size(vec2(ui.available_width(),43.),Sense::click());
                        let t=ctx.animate_bool_with_time(response.id,response.hovered(),0.13);
                        let p=ui.painter();
                        p.rect_filled(r,10,white((t*22.) as u8));
                        let center=r.left_center();
                        glyph(p,center+vec2(23.,0.),symbol,INK);
                        label(p,center+vec2(54.+3.*t,0.),Align2::LEFT_CENTER,name,15.,false,INK);
                        if let Some(n)=card.counts.as_ref().and_then(|c|c.values[i]){
                            label(p,r.right_center()-vec2(38.,0.),Align2::RIGHT_CENTER,n,14.,false,DIM);
                        }
                        glyph(p,r.right_center()-vec2(16.,0.),"right",white(124));
                        if response.on_hover_cursor(CursorIcon::PointingHand).clicked(){
                            card.tab=tab;card.expanded=true;card.items.clear();card.busy=false;card.more=live;card.failed=false;card.selected=None;card.saved=false;
                        }
                    }
                    if !self.prefs.streamer{
    let (r,response)=ui.allocate_exact_size(vec2(ui.available_width(),43.),Sense::click());
    let p=ui.painter();
    if response.hovered(){p.rect_filled(r,10,white(22));}
    glyph(p,r.left_center()+vec2(23.,0.),"gift",MINT);
    label(p,r.left_center()+vec2(54.,0.),Align2::LEFT_CENTER,crate::lang::t("My gifts","Мои подарки"),15.,false,INK);
    glyph(p,r.right_center()-vec2(16.,0.),"right",white(124));
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked(){self.account.gifts=Some(if live{gifts::Gallery::profile(None)}else{gifts::Gallery::demo()});}
}
if live && card.counts.as_ref().is_some_and(|v|v.values.iter().all(Option::is_none)) && ui.button(crate::lang::t("Refresh counts","Обновить счётчики")).clicked(){
                        card.counts=None;let _=self.link.tx.send(Request::SavedCounts(id));
                    }
                    return;
                }
                ui.horizontal(|ui| {
                    if icon(ui, "close", crate::lang::t("Close","Закрыть"), false) {
                        open = false;
                    }
                    if card.expanded{
                        if icon(ui,"left",crate::lang::t("Back","Назад"),false){card.expanded=false;card.selected=None;return;}
                        let title=if c.own_dialog{gallery::saved().iter().find(|r|r.0==card.tab).map(|r|r.2).unwrap_or(&c.name)}else{&c.name};
                        ui.add(Label::new(RichText::new(title).strong()).truncate());
                        return;
                    }
                    ui.label(
                        RichText::new(if c.channel {
                            crate::lang::t("Channel","Канал")
                        } else if c.group {
                            crate::lang::t("Group","Группа")
                        } else {
                            crate::lang::t("Profile","Профиль")
                        })
                        .font(font(17., true)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.visuals_mut().button_frame = false;
                        dots(ui,(self.prefs.menu_color,self.prefs.menu_alpha,self.prefs.menu_blur),|ui| {
                            if message_menu::row(ui,"copy",crate::lang::t("Copy ID","Копировать ID")).clicked() {
                                ctx.copy_text(id.to_string());
                                ui.close();
                            }
                            if !c.username.is_empty() && message_menu::row(ui,"link",crate::lang::t("Copy link","Скопировать ссылку")).clicked()
                            {
                                ctx.copy_text(link.clone());
                                ui.close();
                            }
                            if message_menu::row(ui,"search",crate::lang::t("Search messages","Поиск по переписке")).clicked() {
                                find = true;
                                goto = true;
                                ui.close();
                            }
                        });
                        if user && icon(ui,"edit",crate::lang::t("Edit contact","Редактировать контакт"),card.edit.is_some())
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
                    .id_salt(("card-body", id,card.tab as usize,card.expanded,card.selected))
                    .max_height((area.height() - 140.).max(180.))
                    .show(ui, |ui| {
                        ui.set_width(334.);
                        if !card.expanded{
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
                                ui.colored_label(MINT, crate::lang::t("Verified account","Подтверждённый аккаунт"));
                            }
                            ui.colored_label(if c.online() { MINT } else { DIM }, c.subtitle());self.story_buttons(ui,&c);
                        });
                        ui.add_space(6.);
                        ui.horizontal(|ui| {
                            if action_tile(ui,"phone",crate::lang::t("Call","Звонок"),self.callable(&c)).clicked(){
                                self.account.dial=Some(c.clone());open=false;
                            }
                            if action_tile(ui,if c.muted(){"muted"}else{"bell"},if c.muted(){crate::lang::t("Unmute","Вкл. звук")}else{crate::lang::t("Silent","Без звука")},ready).clicked(){
                                self.request(Request::Change(id,Change::Mute(c.toggle_mute())));
                            }
                            let extra=action_tile(ui,"more",crate::lang::t("More","Ещё"),true);
                            Popup::menu(&extra).show(|ui|{
                                if ui.add_enabled(self.pending.is_none(),Button::new(crate::lang::t("Go to chat","Перейти в чат")),
                                    )
                                    .clicked()
                                {
                                    goto = true;
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        self.pending.is_none(),
                                        Button::new(crate::lang::t("Search messages","Поиск по переписке")),
                                    )
                                    .clicked()
                                {
                                    find = true;
                                    goto = true;
                                    ui.close();
                                }
                                if message_menu::row(ui,"copy",crate::lang::t("Copy ID","Копировать ID")).clicked() {
                                    ctx.copy_text(id.to_string());
                                    ui.close();
                                }
                                if !c.username.is_empty() && ui.button(crate::lang::t("Profile QR code","QR-код профиля")).clicked()
                                {
                                    card.qr = !card.qr;
                                    ui.close();
                                }
                            });
                        });
                        let mut cancel_edit=false;
                        if let Some((first, last)) = &mut card.edit {
                            block().show(ui, |ui| {
                                ui.set_width(310.);
                                ui.spacing_mut().item_spacing.y=9.;
                                ui.label(RichText::new(crate::lang::t("Edit contact","Изменить контакт")).font(font(16.,true)));
                                for (field,title) in [(first as &mut String,crate::lang::t("First name","Имя")),(last as &mut String,crate::lang::t("Last name","Фамилия"))]{
                                    Frame::NONE.fill(white(15)).corner_radius(10).inner_margin(Margin::symmetric(12,7)).show(ui,|ui|{
                                        ui.label(RichText::new(title).color(DIM).size(12.));
                                        ui.add(TextEdit::singleline(field).frame(false).desired_width(286.).font(font(16.,false)).char_limit(64));
                                    });
                                }
                                ui.horizontal(|ui|{
                                if ui.add(Button::new(crate::lang::t("Cancel","Отмена")).corner_radius(10).fill(white(16)).min_size(vec2(112.,36.))).clicked(){cancel_edit=true;}
                                if ui
                                    .add_enabled(
                                        ready && !first.trim().is_empty(),
                                        Button::new(RichText::new(crate::lang::t("Save","Сохранить")).color(Color32::from_rgb(12,40,44))).fill(MINT).corner_radius(10).min_size(vec2(188.,36.)),
                                    )
                                    .clicked()
                                {
                                    self.request(Request::Change(
                                        id,
                                        Change::Name(first.trim().into(), last.trim().into()),
                                    ));
                                }
                                });
                            });
                        }
                        if cancel_edit{card.edit=None;}
                        block().show(ui, |ui| {
                            ui.set_width(310.);
                            let blue = Color32::from_rgb(39, 146, 224);
                            let green = Color32::from_rgb(43, 165, 102);
                            row(ui, crate::lang::t("Phone","Телефон"), &phone, "phone", green);
                            if !c.username.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.allocate_ui(vec2(260., 39.), |ui| {
                                        row(
                                            ui,
                                            crate::lang::t("Username","Имя пользователя"),
                                            &format!("@{}", c.username),
                                            "user",
                                            blue,
                                        )
                                    });
                                    if icon(ui,"qr",crate::lang::t("Profile QR code","QR-код профиля"),card.qr)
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
                                    ui.small(crate::lang::t("Description unavailable","Описание недоступно"));
                                }
                                Some(Some(info)) => {
if !self.prefs.streamer && let Some(dest)=extras(ui,info){match dest{Extra::Channel(name)=>{self.account.resolve=Some(name);open=false;},Extra::Gifts=>self.account.gifts=Some(if live{gifts::Gallery::profile((!c.own_dialog).then_some(id))}else{gifts::Gallery::demo()})}}
                                    if let Some(room)=&info.room{
                                        ui.colored_label(MINT,&room.title);
                                        if let Some(at)=room.scheduled.and_then(|ts|DateTime::from_timestamp(ts.into(),0)){
                                            ui.label(at.with_timezone(&Local).format("%d.%m.%Y  %H:%M").to_string());
                                            if ui.add_enabled(ready,Button::new(if room.subscribed{crate::lang::t("Cancel reminder","Отменить напоминание")}else{crate::lang::t("Remind me when it starts","Напомнить о начале")})).clicked(){
                                                self.request(Request::Change(id,Change::Reminder(room.call.clone(),!room.subscribed)));
                                            }
                                        }else{
                                            ui.label(crate::localized!("Live · {}","В эфире · {}",room.count));
                                            ui.weak(room.participants.join(", "));
                                            if self.account.call.is_none()&&self.account.voice.is_some(){
                                                ui.menu_button(crate::lang::t("Join conversation","Присоединиться к разговору"),|ui|{
                                                    ui.label(crate::lang::t("Join as yourself? Glasem will open your audio devices with your microphone muted.","Войти под своим именем? Glasem откроет аудиоустройства. Микрофон будет выключен."));
                                                    if ui.button(crate::lang::t("Join muted","Войти без звука микрофона")).clicked(){
                                                        self.voice_command(crate::calls::Command::Join(id,room.call.clone()));
                                                        open=false;ui.close();
                                                    }
                                                });
                                            }
                                        }
                                    }else if c.group && ready{
                                        ui.menu_button(crate::lang::t("Schedule voice chat","Запланировать голосовой чат"),|ui|{
                                            ui.label(crate::lang::t("Schedule a group meeting in 30 minutes? Admin rights required.","Создать встречу через 30 минут для всей группы? Нужны права администратора."));
                                            if ui.button(crate::lang::t("Create meeting","Создать встречу")).clicked(){self.request(Request::Change(id,Change::Schedule));ui.close();}
                                        });
                                    }
                                    row(ui, crate::lang::t("Location","Местоположение"), &info.address, "location", green);
                                    if let Some(n) = info.count {
                                        ui.label(format!(
                                            "{} · {n}",
                                            if c.channel {
                                                crate::lang::t("Subscribers","Подписчики")
                                            } else {
                                                crate::lang::t("Members","Участники")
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
                        }
                        if let Some(n)=card.items.first().and_then(|item|item.total){ui.weak(crate::localized!("Total · {n}","Всего · {n}"));}
                        if !c.own_dialog{ScrollArea::horizontal()
                            .id_salt("gallery-tabs")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 3.;
                                    for (tab, name) in [
                                        (Tab::Media, crate::lang::t("Media","Медиа")),
                                        (Tab::Saved, crate::lang::t("Saved","Сохранённое")),
                                        (Tab::Files, crate::lang::t("Files","Файлы")),
                                        (Tab::Links, crate::lang::t("Links","Ссылки")),
                                        (Tab::Music, crate::lang::t("Music","Музыка")),
                                        (Tab::Voice, crate::lang::t("Voice","Голосовые")),
                                        (Tab::Gif, "GIF"),
                                    ] {
                                        let active = tab == card.tab;
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new(name)
                                                        .size(13.)
                                                        .color(if active { MINT } else { DIM }),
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
                                        {
                                            card.expanded=true;
                                            if active{continue;}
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
                            });
                        }
if let Some(i) = card.selected
                            && let Some(item) = card.items.get(i)
                        {
                            if icon(ui,"left",crate::lang::t("Back to list","Назад к списку"),false) {
                                card.selected = None;
                            }
                            if let Some(img) = self
                                .account
                                .photos
                                .get(&(id, item.id))
                                .filter(|_| card.tab.grid())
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
                                if let Some(url)=item.url.as_ref().filter(|u|!item.text.contains(u.as_str())){ui.hyperlink_to(snippet(url,36),url);}
                                for url in item.text.split_whitespace().filter(|s| {
                                    s.starts_with("https://") || s.starts_with("http://")
                                }) {
                                    ui.hyperlink_to(snippet(url, 36), url);
                                }
                            }
                            if ui.button(crate::lang::t("Copy text","Скопировать текст")).clicked() {
                                ctx.copy_text(item.text.clone());
                            }
                            if (item.video||card.tab==Tab::Gif)&&ready&&ui.button(crate::lang::t("Play video","Смотреть видео")).clicked(){self.play_video(ctx,id,cinema::Source::Message(item.id),card.tab==Tab::Gif);}
if matches!(card.tab,Tab::Music|Tab::Voice)
                                && ui
                                    .add_enabled(
                                        ready && self.account.call.is_none(),
                                        Button::new(crate::lang::t("Play","Воспроизвести")),
                                    )
                                    .clicked()
                            {
                                self.request(Request::Play(id, item.id, item.name.clone()));
                            }
                            if matches!(
                                card.tab,
                                Tab::Files | Tab::Media | Tab::Photos | Tab::Videos | Tab::Music | Tab::Voice | Tab::Gif
                            ) && ui
                                .add_enabled(ready, Button::new(crate::lang::t("Save file…","Сохранить файл…")))
                                .clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .set_file_name(if let Some(ref filename)=item.filename{filename.as_str()}else if item.photo {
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
                                ui.colored_label(MINT, crate::lang::t("File saved","Файл сохранён"));
                            }
                        } else {
                            let mut clicked = None;
                            if card.tab.grid() {
                                Grid::new(("gallery", id))
                                    .num_columns(3)
                                    .spacing([3., 3.])
                                    .show(ui, |ui| {
                                        for (i, item) in card.items.iter().enumerate() {
                                            let (r, resp) = ui.allocate_exact_size(
                                                Vec2::splat(109.),
                                                Sense::click(),
                                            );
                                            if item.concealed {crate::attachments::spoiler(ui,r);}else if let Some(img) = &item.image {
                                                Image::new(img).corner_radius(5).paint_at(ui, r);
                                            } else {
                                                ui.painter().rect_filled(r, 5, white(14));
                                                label(
                                                    ui.painter(),
                                                    r.center(),
                                                    Align2::CENTER_CENTER,
                                                    crate::lang::t("Media","Медиа"),
                                                    12.,
                                                    false,
                                                    DIM,
                                                );
                                            }
                                            if item.video {
                                                glyph(ui.painter(),r.left_bottom()+vec2(14.,-14.),"play",INK);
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
                                    if crate::gallery::tile(ui, item, card.tab).clicked() {
                                        clicked = Some(i);
                                    }
                                }
                            }
                            if let Some(i) = clicked {
                                card.saved = false;
                                card.selected = Some(i);
                                let item = &card.items[i];
                                if item.photo && ready{
                                    card.selected=None;
                                    photo=Some(item.id);
                                }
                            }
                            if card.failed {
                                if ui.button(crate::lang::t("Retry download","Повторить загрузку")).clicked() {
                                    card.failed = false;
                                    card.more = true;
                                }
                            } else if card.busy {
                                ui.spinner();
                            } else if card.more
                                && (card.items.is_empty() || ui.is_rect_visible(ui.available_rect_before_wrap().with_max_y(ui.cursor().top()+20.)))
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
                                    ui.small(crate::lang::t("Nothing here yet","Здесь пока пусто"));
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
            if let Some(mid) = photo {
                self.open_photo(id, mid);
            }
        } else if live {
            let _ = self.link.tx.send(Request::Gallery(0, Tab::Media, 0));
        }
    }
}
