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
pub struct Details {
    about: String,
    count: Option<i32>,
}
pub struct Card {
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
            count: None,
        },
        tl::enums::ChatFull::ChannelFull(c) => Details {
            about: c.about,
            count: c.participants_count,
        },
        _ => Details {
            about: String::new(),
            count: None,
        },
    })
}
impl Glasem {
    pub fn open_profile(&mut self, c: &Chat) {
        let details = if self.account.stage == Stage::Demo {
            Some(Some(Details {
                about: "Фотография · путешествия".into(),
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
        });
    }
    pub fn profile_view(&mut self, ctx: &Context) {
        let Some(card) = &self.account.profile else {
            return;
        };
        let chat = self
            .account
            .chats
            .iter()
            .find(|c| c.id == card.chat.id)
            .unwrap_or(&card.chat);
        let mut open = true;
        Window::new("Профиль")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_size(vec2(310., 315.))
            .max_height(ctx.content_rect().height() - 110.)
            .vscroll(true)
            .default_pos(ctx.content_rect().center() - vec2(165., 195.))
            .frame(
                Frame::window(&ctx.style())
                    .fill(tint(14, 24, 39, 253))
                    .inner_margin(18)
                    .corner_radius(22)
                    .stroke(Stroke::new(1_f32, white(24))),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(108.), Sense::hover());
                    if let Some(img) = self.account.avatars.get(&chat.id) {
                        Image::new(img).corner_radius(54).paint_at(ui, r)
                    } else {
                        avatar(ui.painter(), r.center(), 54., chat.id, &chat.name, 54);
                    }
                    ui.add_space(6.);
                    ui.label(RichText::new(&chat.name).font(font(22., true)));
                    if chat.verified {
                        ui.colored_label(MINT, "Подтверждённый аккаунт");
                    }
                    ui.colored_label(if chat.online() { MINT } else { DIM }, chat.subtitle());
                    if !chat.username.is_empty() {
                        let user = format!("@{}", chat.username);
                        if ui
                            .link(&user)
                            .on_hover_text("Скопировать имя пользователя")
                            .clicked()
                        {
                            ctx.copy_text(user);
                        }
                    }
                });
                ui.add_space(10.);
                ui.separator();
                match &card.details {
                    None => {
                        ui.spinner();
                    }
                    Some(None) => {
                        ui.small("Не удалось загрузить описание");
                    }
                    Some(Some(info)) => {
                        if let Some(n) = info.count {
                            ui.label(format!(
                                "{} · {n}",
                                if chat.channel {
                                    "Подписчики"
                                } else {
                                    "Участники"
                                }
                            ));
                        }
                        if !info.about.is_empty() {
                            ui.label(self.prefs.display(&info.about));
                            ui.add_space(8.);
                        }
                    }
                }
                if ui
                    .button(format!("ID   {}", chat.id))
                    .on_hover_text("Скопировать ID")
                    .clicked()
                {
                    ctx.copy_text(chat.id.to_string());
                }
            });
        if !open {
            self.account.profile = None;
        }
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
