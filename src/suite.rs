use super::*;
use crate::{lang::t, network::Event};
use anyhow::{Result, ensure};
use grammers_client::{Client, message::InputMessage, tl};
use grammers_session::types::PeerRef;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Tools {
    mine: BTreeSet<i32>,
    pub hide_batch: bool,
    queue_query: String,
    shift: Option<(i32, String)>,
    pub minutes: u32,
    pub selected: BTreeMap<i32, String>,
    pub panel: Option<Panel>,
    target: Option<i64>,
    filter: String,
}
pub enum Panel {
    Delete(Vec<i32>),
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
    Delete(Vec<i32>),
    Move(i32, i32),
    Poll(Poll, bool),
    Save(Vec<i32>),
    List,
    Schedule(i32, bool),
    Forward(i64, Vec<i32>),
}
pub enum Reply {
    Deleted(Vec<i32>),
    Moved(i32, i32),
    Partial(Vec<i32>),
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
        Job::Move(mid, when) => {
            ensure!(
                valid_time(i64::from(when), chrono::Utc::now().timestamp()),
                t("Choose a future time", "Выберите время в будущем")
            );
            client
                .invoke(&rpc::EditMessage {
                    no_webpage: false,
                    invert_media: false,
                    peer: peer.into(),
                    id: mid,
                    message: None,
                    media: None,
                    reply_markup: None,
                    entities: None,
                    schedule_date: Some(when),
                    schedule_repeat_period: None,
                    quick_reply_shortcut_id: None,
                    rich_message: None,
                })
                .await?;
            Reply::Moved(mid, when)
        }
        Job::Delete(ids) => {
            ensure!(
                (1..=100).contains(&ids.len())
                    && ids.iter().all(|i| *i > 0)
                    && ids.windows(2).all(|p| p[0] < p[1]),
                "Invalid selection"
            );
            let rows = client.get_messages_by_id(peer, &ids).await?;
            ensure!(
                rows.len() == ids.len()
                    && rows
                        .iter()
                        .zip(&ids)
                        .all(|(m, i)| m.as_ref().is_some_and(|m| m.peer_id() == peer.id
                            && m.id() == *i
                            && m.outgoing()
                            && matches!(&m.raw, tl::enums::Message::Message(_)))),
                t(
                    "Can only delete your own available messages in this chat.",
                    "Можно удалить только свои доступные сообщения в этом чате."
                )
            );
            client.delete_messages(peer, &ids).await?;
            Reply::Deleted(ids)
        }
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
            let result = client.forward_messages(me, &ids, peer).await?;
            forward_result(&ids, &result)
        }
        Job::Forward(_, ids) => {
            ensure!((1..=100).contains(&ids.len()), "Invalid selection");
            let result = client
                .forward_messages(
                    dest.ok_or_else(|| anyhow::anyhow!("Unknown destination"))?,
                    &ids,
                    peer,
                )
                .await?;
            forward_result(&ids, &result)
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
fn forward_result<T>(ids: &[i32], result: &[Option<T>]) -> Reply {
    let failed = ids
        .iter()
        .enumerate()
        .filter_map(|(n, id)| {
            result
                .get(n)
                .and_then(Option::as_ref)
                .is_none()
                .then_some(*id)
        })
        .collect::<Vec<_>>();
    if failed.is_empty() {
        Reply::Forwarded
    } else {
        Reply::Partial(failed)
    }
}
fn valid_time(time: i64, now: i64) -> bool {
    (60..=365 * 86400).contains(&(time - now)) && i32::try_from(time).is_ok()
}
fn parse_time(input: &str) -> Option<i32> {
    let date = chrono::NaiveDateTime::parse_from_str(input.trim(), "%Y-%m-%d %H:%M")
        .ok()?
        .and_local_timezone(chrono::Local)
        .single()?
        .timestamp();
    valid_time(date, chrono::Utc::now().timestamp()).then_some(date as i32)
}
impl Tools {
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.mine.clear();
    }
    pub fn remove_ids(&mut self, ids: &[i32]) {
        for mid in ids {
            self.selected.remove(mid);
            self.mine.remove(mid);
        }
    }
    pub fn toggle_row(&mut self, b: &Bubble) {
        self.toggle(b.id, &b.text);
        if b.own && self.selected.contains_key(&b.id) {
            self.mine.insert(b.id);
        } else {
            self.mine.remove(&b.id);
        }
    }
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
            if self.selected.keys().all(|k| self.mine.contains(k))
                && ui.button(t("Delete", "Удалить")).clicked()
            {
                self.panel = Some(Panel::Delete(self.selected.keys().copied().collect()));
            }
            if ui
                .button(t("Hide until restart", "Скрыть до перезапуска"))
                .clicked()
            {
                self.hide_batch = true;
            }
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
                self.clear_selection();
            }
            if ui.button(t("Cancel", "Отмена")).clicked() {
                self.clear_selection();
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
            Reply::Queue(list) => {
                tools.queue_query.clear();
                tools.shift = None;
                tools.panel = Some(Panel::Queue(list, None));
            }
            Reply::Partial(ids) => {
                tools.selected.retain(|i, _| ids.contains(i));
                tools.mine.retain(|i| ids.contains(i));
                tools.panel = None;
                self.error=t("Some forwards were not confirmed. Check the destination before retrying the remaining selection.","Часть пересылок не подтверждена. Перед повтором проверьте чат назначения.").into();
            }
            Reply::Deleted(ids) => {
                tools.panel = None;
                tools.remove_ids(&ids);
                self.account.browser.remove(&ids);
                self.account
                    .archive
                    .remove(archive::channel(id), &ids, self.prefs.keep_deleted);
                if let Some(rows) = self.account.messages.get_mut(&id) {
                    rows.retain(|m| !ids.contains(&m.id));
                    self.account
                        .archive
                        .decorate(id, rows, self.account.exhausted);
                }
                self.refresh();
            }
            Reply::Moved(mid, date) => {
                tools.shift = None;
                if let Some(Panel::Queue(items, confirm)) = &mut tools.panel {
                    *confirm = None;
                    if let Some(item) = items.iter_mut().find(|r| r.id == mid) {
                        item.date = date;
                    }
                    items.sort_by_key(|r| r.date);
                }
            }
            Reply::Updated(mid) => {
                if let Some(Panel::Queue(items, confirm)) = &mut tools.panel {
                    items.retain(|i| i.id != mid);
                    *confirm = None;
                }
                self.refresh();
            }
            Reply::Published | Reply::Forwarded => {
                if matches!(reply, Reply::Forwarded) {
                    tools.clear_selection();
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
                            Panel::Delete(_)=>t("Delete messages","Удаление сообщений"),Panel::Queue(..) => t("Scheduled messages", "Отложенные сообщения"),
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
                            Panel::Delete(ids)=>{
ui.label(format!("{} · {}",t("Your messages","Ваши сообщения"),ids.len()));
ui.label(t("Delete for everyone in this chat? This cannot be undone. Local history follows your AyuGram settings.","Удалить у всех в этом чате? Отменить нельзя. Локальная история сохраняется по настройкам AyuGram."));
if ui.button(RichText::new(t("Delete for everyone","Удалить у всех")).color(Color32::LIGHT_RED)).clicked(){job=Some(Job::Delete(ids.clone()));}
}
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
                                ui.add(TextEdit::singleline(&mut tools.queue_query).hint_text(t("Search scheduled messages","Поиск в очереди")).desired_width(f32::INFINITY));let query=tools.queue_query.trim().to_lowercase();
for item in items.iter().filter(|item|item.text.to_lowercase().contains(&query)) {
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
                                    if let Some((mid,date))=&mut tools.shift&&*mid==item.id{
ui.small(t("Local time · YYYY-MM-DD HH:MM","Местное время · ГГГГ-ММ-ДД ЧЧ:ММ"));
ui.text_edit_singleline(date);
let when=parse_time(date);
if let Some(timestamp)=when{if ui.button(t("Save time","Сохранить время")).clicked(){job=Some(Job::Move(item.id,timestamp));}}else{ui.weak(t("Choose a time 1 minute to 365 days ahead.","Выберите время от 1 минуты до 365 дней вперёд."));}
if ui.button(t("Cancel","Отмена")).clicked(){tools.shift=None;}
}else{ui.horizontal_wrapped(|ui| {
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
                                            if ui.button(t("Reschedule","Перенести")).clicked()&&let Some(d)=chrono::DateTime::from_timestamp(item.date.into(),0){tools.shift=Some((item.id,d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()));*confirm=None;}
if ui.button(t("Delete", "Удалить")).clicked() {
                                                *confirm = Some((item.id, false));
                                            }
                                        }
                                    });}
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
    fn partial_forwards_keep_unconfirmed_ids() {
        assert!(matches!(
            forward_result(&[1, 2], &[Some(1), Some(2)]),
            Reply::Forwarded
        ));
        assert!(
            matches!(forward_result(&[1,2,3],&[Some(1),None]),Reply::Partial(ids) if ids==vec![2,3])
        );
    }
    #[test]
    fn reschedule_boundaries_and_sort() {
        assert!(!valid_time(159, 100));
        assert!(valid_time(160, 100));
        assert!(!valid_time(366 * 86400, 0));
        assert!(parse_time("2030-13-40 01:22").is_none());
        let mut app = test_app();
        app.account.selected = Some(5);
        app.finish_tools(
            5,
            Reply::Queue(vec![
                Item {
                    id: 1,
                    date: 1,
                    text: "a".into(),
                },
                Item {
                    id: 2,
                    date: 2,
                    text: "b".into(),
                },
            ]),
        );
        app.finish_tools(5, Reply::Moved(1, 3));
        assert!(
            matches!(&app.account.tools.panel,Some(Panel::Queue(items,None)) if items[0].id==2&&items[1].date==3)
        );
    }
    #[test]
    fn ownership_follows_selection() {
        let mut tools = Tools::default();
        let mut b = Bubble {
            id: 1,
            own: true,
            ..Default::default()
        };
        tools.toggle_row(&b);
        assert!(tools.mine.contains(&1));
        b.id = 2;
        b.own = false;
        tools.toggle_row(&b);
        assert!(!tools.mine.contains(&2));
        tools.remove_ids(&[1]);
        assert!(tools.mine.is_empty());
        tools.clear_selection();
        assert!(tools.selected.is_empty());
    }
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
