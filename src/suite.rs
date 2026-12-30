use super::*;
use crate::{lang::t, network::Event};
use anyhow::{Result, ensure};
use grammers_client::{Client, message::InputMessage, tl};
use grammers_session::types::PeerRef;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Tools {
    pub minutes: u32,
    pub selected: BTreeMap<i32, String>,
    pub panel: Option<Panel>,
    target: Option<i64>,
    filter: String,
}
pub enum Panel {
    Poll(Poll),
    Queue(Vec<Item>, Option<(i32, bool)>),
    Save,
    Forward,
}
#[derive(Default)]
pub struct Poll {
    question: String,
    answers: Vec<String>,
    multi: bool,
    seconds: i32,
}
pub struct Item {
    id: i32,
    date: i32,
    text: String,
}
pub enum Job {
    Poll(Poll, bool),
    Save(Vec<i32>),
    List,
    Schedule(i32, bool),
    Forward(i64, Vec<i32>),
}
pub enum Reply {
    Published,
    Queue(Vec<Item>),
    Updated(i32),
    Forwarded,
}
impl Poll {
    fn valid(&self) -> bool {
        let valid = |s: &str, n| !s.trim().is_empty() && s.trim().encode_utf16().count() <= n;
        let mut seen = BTreeSet::new();
        valid(&self.question, 255)
            && (2..=10).contains(&self.answers.len())
            && self
                .answers
                .iter()
                .all(|a| valid(a, 100) && seen.insert(a.trim().to_lowercase()))
    }
    fn media(self) -> tl::types::InputMediaPoll {
        let rich = |s: String| {
            tl::types::TextWithEntities {
                text: s.trim().to_owned(),
                entities: vec![],
            }
            .into()
        };
        tl::types::InputMediaPoll {
            poll: tl::types::Poll {
                id: 0,
                closed: false,
                public_voters: false,
                multiple_choice: self.multi,
                quiz: false,
                open_answers: false,
                revoting_disabled: false,
                shuffle_answers: false,
                hide_results_until_close: false,
                creator: false,
                subscribers_only: false,
                question: rich(self.question),
                answers: self
                    .answers
                    .into_iter()
                    .enumerate()
                    .map(|(i, a)| {
                        tl::types::PollAnswer {
                            text: rich(a),
                            option: vec![i as u8],
                            media: None,
                            added_by: None,
                            date: None,
                        }
                        .into()
                    })
                    .collect(),
                close_period: (self.seconds > 0).then_some(self.seconds),
                close_date: None,
                countries_iso2: None,
                hash: 0,
            }
            .into(),
            correct_answers: None,
            attached_media: None,
            solution: None,
            solution_entities: None,
            solution_media: None,
        }
    }
}
pub async fn execute(
    client: Client,
    peer: PeerRef,
    id: i64,
    job: Job,
    dest: Option<PeerRef>,
) -> Result<Event> {
    use tl::enums::messages::Messages;
    use tl::functions::messages as rpc;
    let reply = match job {
        Job::Poll(p, silent) => {
            ensure!(p.valid(), "Invalid poll");
            client
                .send_message(peer, InputMessage::new().silent(silent).media(p.media()))
                .await?;
            Reply::Published
        }
        Job::List => {
            let list = match client
                .invoke(&rpc::GetScheduledHistory {
                    peer: peer.into(),
                    hash: 0,
                })
                .await?
            {
                Messages::Messages(v) => v.messages,
                Messages::Slice(v) => v.messages,
                Messages::ChannelMessages(v) => v.messages,
                _ => vec![],
            };
            let mut items = list
                .into_iter()
                .filter_map(|m| {
                    if let tl::enums::Message::Message(m) = m {
                        Some(Item {
                            id: m.id,
                            date: m.date,
                            text: m.message,
                        })
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            items.sort_by_key(|m| m.date);
            Reply::Queue(items)
        }
        Job::Schedule(mid, send) => {
            if send {
                client
                    .invoke(&rpc::SendScheduledMessages {
                        peer: peer.into(),
                        id: vec![mid],
                    })
                    .await?;
            } else {
                client
                    .invoke(&rpc::DeleteScheduledMessages {
                        peer: peer.into(),
                        id: vec![mid],
                    })
                    .await?;
            }
            Reply::Updated(mid)
        }
        Job::Save(ids) => {
            ensure!((1..=100).contains(&ids.len()), "Invalid selection");
            let me = client
                .get_me()
                .await?
                .to_ref()
                .await
                .map_err(anyhow::Error::from_boxed)?
                .ok_or_else(|| {
                    anyhow::anyhow!(t("Saved Messages unavailable", "Нет доступа к Избранному"))
                })?;
            client.forward_messages(me, &ids, peer).await?;
            Reply::Forwarded
        }
        Job::Forward(_, ids) => {
            ensure!((1..=100).contains(&ids.len()), "Invalid selection");
            client
                .forward_messages(
                    dest.ok_or_else(|| anyhow::anyhow!("Unknown destination"))?,
                    &ids,
                    peer,
                )
                .await?;
            Reply::Forwarded
        }
    };
    Ok(Event::Tools(id, reply))
}
pub async fn album(client: Client, peer: PeerRef, d: &Draft, silent: bool) -> Result<()> {
    ensure!((2..=10).contains(&d.photos.len()), "Expected 2–10 photos");
    let mut multi_media = Vec::with_capacity(d.photos.len());
    for (i, path) in d.photos.iter().enumerate() {
        let file = client.upload_file(path).await?;
        let media = client
            .upload_media(
                peer,
                tl::types::InputMediaUploadedPhoto {
                    spoiler: false,
                    file: file.raw,
                    stickers: None,
                    ttl_seconds: None,
                    live_photo: false,
                    video: None,
                },
            )
            .await?
            .and_then(|v| v.to_raw_input_media())
            .ok_or_else(|| {
                anyhow::anyhow!(t(
                    "Could not prepare every photo. Album was not sent.",
                    "Не удалось подготовить все фотографии. Альбом не отправлен."
                ))
            })?;
        let random_id =
            getrandom::u64().map_err(|_| anyhow::anyhow!("Random ID unavailable"))? as i64;
        multi_media.push(
            tl::types::InputSingleMedia {
                media,
                random_id,
                message: if i == 0 {
                    d.text.clone()
                } else {
                    String::new()
                },
                entities: None,
            }
            .into(),
        );
    }
    let schedule_date =
        (d.delay > 0).then(|| (chrono::Utc::now().timestamp() + i64::from(d.delay)) as i32);
    client
        .invoke(&tl::functions::messages::SendMultiMedia {
            silent: silent || d.silent_once,
            background: false,
            clear_draft: false,
            peer: peer.into(),
            reply_to: d.reply.map(|reply_to_msg_id| {
                tl::types::InputReplyToMessage {
                    reply_to_msg_id,
                    top_msg_id: None,
                    reply_to_peer_id: None,
                    quote_text: None,
                    quote_entities: None,
                    quote_offset: None,
                    monoforum_peer_id: None,
                    todo_item_id: None,
                    poll_option: None,
                    quote_rich: None,
                }
                .into()
            }),
            schedule_date,
            multi_media,
            send_as: None,
            noforwards: false,
            update_stickersets_order: false,
            invert_media: false,
            quick_reply_shortcut: None,
            effect: None,
            allow_paid_floodskip: false,
            allow_paid_stars: None,
        })
        .await?;
    Ok(())
}
impl Tools {
    pub fn toggle(&mut self, mid: i32, text: &str) {
        if self.selected.remove(&mid).is_none() && self.selected.len() < 100 {
            self.selected.insert(mid, text.to_owned());
        }
    }
    pub fn poll(&mut self) {
        self.panel = Some(Panel::Poll(Poll {
            answers: vec![String::new(); 2],
            ..Default::default()
        }));
    }
    pub fn bar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!(
                "{} · {}",
                t("Selected", "Выбрано"),
                self.selected.len()
            ));
            if ui.button(t("Forward", "Переслать")).clicked() {
                self.panel = Some(Panel::Forward);
                self.filter.clear();
                self.target = None;
            }
            if ui.button(t("Save", "В Избранное")).clicked() {
                self.panel = Some(Panel::Save);
            }
            if self.selected.values().any(|s| !s.is_empty())
                && ui.button(t("Copy text", "Копировать текст")).clicked()
            {
                ui.ctx().copy_text(
                    self.selected
                        .values()
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                );
                self.selected.clear();
            }
            if ui.button(t("Cancel", "Отмена")).clicked() {
                self.selected.clear();
            }
        });
    }
}
impl Glasem {
    pub fn finish_tools(&mut self, id: i64, reply: Reply) {
        if self.account.selected != Some(id) {
            return;
        }
        let tools = &mut self.account.tools;
        match reply {
            Reply::Queue(list) => tools.panel = Some(Panel::Queue(list, None)),
            Reply::Updated(mid) => {
                if let Some(Panel::Queue(items, confirm)) = &mut tools.panel {
                    items.retain(|i| i.id != mid);
                    *confirm = None;
                }
                self.refresh();
            }
            Reply::Published | Reply::Forwarded => {
                if matches!(reply, Reply::Forwarded) {
                    tools.selected.clear();
                }
                tools.panel = None;
                self.account.notice = Some((Instant::now(), t("Sent", "Отправлено")));
                self.refresh();
            }
        }
    }
    pub fn tools_ui(&mut self, ctx: &Context) {
        let Some(id) = self.account.selected else {
            return;
        };
        let tools = &mut self.account.tools;
        let Some(panel) = &mut tools.panel else {
            return;
        };
        let mut job = None;
        let mut close = false;
        let busy = self.pending.is_some();
        let accent = self.prefs.accent();
        let modal = Modal::new(Id::new(("chat-tools", id)))
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(24, 33, 45))
                    .corner_radius(18)
                    .inner_margin(18),
            )
            .show(ctx, |ui| {
                ui.set_width(370_f32.min(ctx.content_rect().width() - 48.));
                ui.spacing_mut().item_spacing.y = 9.;
                ui.visuals_mut().selection.bg_fill = accent;
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(match panel {
                            Panel::Queue(..) => t("Scheduled messages", "Отложенные сообщения"),
                            Panel::Poll(_) => t("Anonymous poll", "Анонимный опрос"),
                            Panel::Save => t("Saved Messages", "Избранное"),
                            Panel::Forward => t("Forward to", "Переслать в"),
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(t("Close", "Закрыть")).clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.separator();
                    ScrollArea::vertical()
                        .id_salt("tools")
                        .max_height(ctx.content_rect().height() * 0.62)
                        .show(ui, |ui| match panel {
                            Panel::Poll(p) => {
                                ui.add(
                                    TextEdit::singleline(&mut p.question)
                                        .desired_width(f32::INFINITY)
                                        .hint_text(t("Question", "Вопрос"))
                                        .char_limit(255),
                                );
                                let mut remove = None;
                                let removable = p.answers.len() > 2;
                                for (i, a) in p.answers.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            TextEdit::singleline(a)
                                                .desired_width(ui.available_width() - 75.)
                                                .hint_text(format!(
                                                    "{} {}",
                                                    t("Option", "Вариант"),
                                                    i + 1
                                                ))
                                                .char_limit(100),
                                        );
                                        if removable
                                            && ui.small_button(t("Remove", "Убрать")).clicked()
                                        {
                                            remove = Some(i);
                                        }
                                    });
                                }
                                if let Some(i) = remove {
                                    p.answers.remove(i);
                                }
                                if p.answers.len() < 10
                                    && ui.button(t("Add option", "Добавить вариант")).clicked()
                                {
                                    p.answers.push(String::new());
                                }
                                ui.checkbox(
                                    &mut p.multi,
                                    t("Multiple answers", "Несколько ответов"),
                                );
                                ui.horizontal(|ui| {
                                    let mut timed = p.seconds > 0;
                                    if ui
                                        .checkbox(&mut timed, t("Auto-close", "Закрыть по таймеру"))
                                        .changed()
                                    {
                                        p.seconds = if timed { 300 } else { 0 };
                                    }
                                    if timed {
                                        ui.add(
                                            DragValue::new(&mut p.seconds)
                                                .range(5..=600)
                                                .suffix(t(" sec", " сек")),
                                        );
                                    }
                                });
                                ui.weak(t(
                                    "Enter a question and 2–10 distinct options.",
                                    "Введите вопрос и от 2 до 10 разных вариантов.",
                                ));
                                if ui
                                    .add_enabled(
                                        p.valid(),
                                        Button::new(t("Publish poll", "Опубликовать опрос"))
                                            .corner_radius(10)
                                            .fill(accent),
                                    )
                                    .clicked()
                                {
                                    job = Some(Job::Poll(
                                        Poll {
                                            question: p.question.clone(),
                                            answers: p.answers.clone(),
                                            multi: p.multi,
                                            seconds: p.seconds,
                                        },
                                        self.prefs.silent.enabled(self.prefs.ghost_for(id)),
                                    ));
                                }
                            }
                            Panel::Queue(items, confirm) => {
                                if items.is_empty() {
                                    ui.weak(t("Nothing scheduled", "Нет отложенных сообщений"));
                                }
                                for item in items {
                                    if let Some(date) =
                                        chrono::DateTime::from_timestamp(item.date.into(), 0)
                                    {
                                        ui.colored_label(
                                            accent,
                                            date.with_timezone(&chrono::Local)
                                                .format("%d.%m.%Y  %H:%M")
                                                .to_string(),
                                        );
                                    }
                                    ui.label(if item.text.is_empty() {
                                        t("Attachment", "Вложение")
                                    } else {
                                        &item.text
                                    });
                                    ui.horizontal(|ui| {
                                        if let Some((mid, send)) = *confirm
                                            && mid == item.id
                                        {
                                            if ui
                                                .button(if send {
                                                    t("Confirm send", "Отправить сейчас?")
                                                } else {
                                                    t("Confirm deletion", "Подтвердить удаление")
                                                })
                                                .clicked()
                                            {
                                                job = Some(Job::Schedule(mid, send));
                                            }
                                            if ui.button(t("Cancel", "Отмена")).clicked() {
                                                *confirm = None;
                                            }
                                        } else {
                                            if ui
                                                .button(t("Send now", "Отправить сейчас"))
                                                .clicked()
                                            {
                                                *confirm = Some((item.id, true));
                                            }
                                            if ui.button(t("Delete", "Удалить")).clicked() {
                                                *confirm = Some((item.id, false));
                                            }
                                        }
                                    });
                                    ui.separator();
                                }
                            }
                            Panel::Save => {
                                if ui
                                    .button(format!(
                                        "{} · {}",
                                        t("Send to Saved Messages", "Отправить в Избранное"),
                                        tools.selected.len()
                                    ))
                                    .clicked()
                                {
                                    job = Some(Job::Save(tools.selected.keys().copied().collect()));
                                }
                            }
                            Panel::Forward => {
                                ui.add(
                                    TextEdit::singleline(&mut tools.filter)
                                        .hint_text(t("Search chats", "Поиск чатов"))
                                        .desired_width(f32::INFINITY),
                                );
                                let q = tools.filter.to_lowercase();
                                for c in
                                    self.account.chats.iter().filter(|c| {
                                        c.writable() && c.name.to_lowercase().contains(&q)
                                    })
                                {
                                    if ui
                                        .selectable_label(tools.target == Some(c.id), &c.name)
                                        .clicked()
                                    {
                                        tools.target = Some(c.id);
                                    }
                                }
                            }
                        });
                    if matches!(panel, Panel::Forward)
                        && let Some(target) = tools.target
                        && let Some(c) = self
                            .account
                            .chats
                            .iter()
                            .find(|c| c.id == target && c.writable())
                        && ui
                            .button(format!(
                                "{} {} → {}",
                                t("Send", "Отправить"),
                                tools.selected.len(),
                                c.name
                            ))
                            .clicked()
                    {
                        job = Some(Job::Forward(
                            target,
                            tools.selected.keys().copied().collect(),
                        ));
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(Color32::LIGHT_RED, &self.error);
                    }
                });
            });
        if !busy && (close || modal.should_close()) {
            tools.panel = None;
        } else if let Some(j) = job {
            self.request(Request::Tools(id, j));
        }
    }
}
pub fn paste(d: &mut Draft) -> Result<()> {
    let raw = arboard::Clipboard::new()?.get_image()?;
    ensure!(
        raw.width.saturating_mul(raw.height) <= 25_000_000,
        "Image too large"
    );
    let rgba =
        image::RgbaImage::from_raw(raw.width as u32, raw.height as u32, raw.bytes.into_owned())
            .ok_or_else(|| anyhow::anyhow!("Invalid image"))?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(rgba).write_to(&mut bytes, image::ImageFormat::Png)?;
    d.detach();
    d.pasted = Some(std::sync::Arc::new(bytes.into_inner()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn polls_trim_validate_and_preserve_flags() {
        let mut p = Poll {
            question: " Which? ".into(),
            answers: vec!["One".into(), " ONE ".into()],
            multi: true,
            seconds: 60,
        };
        assert!(!p.valid());
        p.answers[1] = "Two".into();
        assert!(p.valid());
        let tl::enums::Poll::Poll(wire) = p.media().poll;
        assert!(wire.multiple_choice && !wire.public_voters);
        assert_eq!(wire.close_period, Some(60));
        assert_eq!(wire.answers.len(), 2);
    }
    #[test]
    fn limits_and_reset() {
        let mut d = Draft {
            photos: vec!["1.jpg".into(), "2.png".into()],
            ..Default::default()
        };
        assert!(d.valid());
        d.text = "😀".repeat(513);
        assert!(!d.valid());
        d.detach();
        assert!(d.valid());
        d.text.clear();
        assert!(!d.valid());
        d.pasted = Some(std::sync::Arc::new(vec![1]));
        assert!(d.valid());
        d.detach();
        assert!(!d.valid());
    }
    #[test]
    fn ordered_selection_and_chat_isolation() {
        let mut app = test_app();
        for n in (1..=101).rev() {
            app.account.tools.toggle(n, "text");
        }
        assert_eq!(app.account.tools.selected.len(), 100);
        assert_eq!(app.account.tools.selected.keys().next(), Some(&2));
        app.account.tools.toggle(2, "text");
        assert_eq!(app.account.tools.selected.len(), 99);
        app.account.tools.poll();
        app.select(987);
        assert!(app.account.tools.selected.is_empty() && app.account.tools.panel.is_none());
    }
    #[test]
    fn chat_ghost_overrides_normal_reads() {
        let mut app = test_app();
        app.account.stage = Stage::Chats;
        app.prefs.ghost = false;
        app.prefs.ghost_chats.insert(17);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        app.link.tx = tx;
        app.select(17);
        assert!(matches!(rx.try_recv(), Ok(Request::History(17, 0, false))));
        app.pending = None;
        app.select(18);
        assert!(matches!(rx.try_recv(), Ok(Request::History(18, 0, true))));
    }
    #[test]
    fn schedule_completion_is_scoped() {
        let mut app = test_app();
        app.account.selected = Some(7);
        app.finish_tools(8, Reply::Queue(vec![]));
        assert!(app.account.tools.panel.is_none());
        app.finish_tools(
            7,
            Reply::Queue(vec![Item {
                id: 1,
                date: 0,
                text: "draft".into(),
            }]),
        );
        app.finish_tools(7, Reply::Updated(1));
        assert!(matches!(app.account.tools.panel,Some(Panel::Queue(ref v,None)) if v.is_empty()));
    }
}
