use crate::{model::*, storage};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Local};
use eframe::egui;
use grammers_client::{
    Client, SenderPool, SignInError,
    client::{LoginToken, PasswordToken},
    media::Media,
    message::{InputMessage, Message},
    peer::Peer,
    sender::ConnectionParams,
    tl,
    update::Update,
};
use grammers_session::{storages::MemorySession, types::PeerRef};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    collections::HashMap,
    sync::{Arc, mpsc},
    time::Duration,
};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

pub enum Request {
    Restore,
    Login(i32, String, String),
    Code(String),
    Password(String),
    Logout,
    Dialogs(usize),
    History(i64, i32, bool),
    Send(i64, Draft, bool),
    Photo(i64, i32),
}
pub enum Event {
    Login,
    Code,
    Password,
    Ready(i64),
    Live(i64, Bubble),
    Removed(Option<i64>, Vec<i32>),
    StreamFailed,
    Dialogs(Vec<Chat>),
    History(i64, i32, Vec<Bubble>, bool),
    Sent(i64),
    Photo(i64, i32, egui::ColorImage),
    Error(String),
}
pub struct Link {
    pub ghost: Arc<AtomicBool>,
    pub tx: UnboundedSender<Request>,
    pub rx: mpsc::Receiver<Event>,
}

pub fn start(ctx: egui::Context, enabled: bool) -> Link {
    let ghost = Arc::new(AtomicBool::new(enabled));
    let gate = ghost.clone();
    let (tx, mut requests) = unbounded_channel();
    let (events, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let mut worker = Worker::default();
            while let Some(request) = requests.recv().await {
                let wait = if matches!(request, Request::Send(_, Draft { file: Some(_), .. }, _)) {
                    300
                } else {
                    35
                };
                let event = match tokio::time::timeout(
                    Duration::from_secs(wait),
                    worker.handle(request, &gate),
                )
                .await
                {
                    Ok(Ok(e)) => e,
                    Ok(Err(e)) => Event::Error(format!("{e:#}")),
                    Err(_) => Event::Error(
                        "Время запроса истекло. Проверьте соединение и историю перед повтором."
                            .into(),
                    ),
                };
                if matches!(event, Event::Ready(_)) {
                    worker.listen(events.clone(), ctx.clone());
                }
                if events.send(event).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
    });
    Link { tx, rx, ghost }
}

#[derive(Default)]
struct Worker {
    updates: Option<tokio::sync::mpsc::Receiver<grammers_session::updates::UpdatesLike>>,
    listener: Option<tokio::task::JoinHandle<()>>,
    client: Option<Client>,
    session: Arc<MemorySession>,
    api_id: i32,
    login: Option<LoginToken>,
    password: Option<PasswordToken>,
    peers: HashMap<i64, PeerRef>,
    runner: Option<tokio::task::JoinHandle<()>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(task) = self.listener.take() {
            task.abort();
        }
        if let Some(r) = self.runner.take() {
            r.abort()
        }
    }
}
impl Worker {
    fn listen(&mut self, events: mpsc::Sender<Event>, ctx: egui::Context) {
        let (Some(client), Some(rx)) = (self.client.clone(), self.updates.take()) else {
            return;
        };
        self.listener = Some(tokio::spawn(async move {
            if let Ok(mut stream) = client.stream_updates(rx, Default::default()).await {
                while let Ok(update) = stream.next().await {
                    let event = match update {
                        Update::NewMessage(m) | Update::MessageEdited(m) => {
                            let Some(id) = m.peer_id().bot_api_dialog_id() else {
                                continue;
                            };
                            Event::Live(id, bubble(&m))
                        }
                        Update::MessageDeleted(d) => {
                            Event::Removed(d.channel_id(), d.into_messages())
                        }
                        _ => continue,
                    };
                    if events.send(event).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
            let _ = events.send(Event::StreamFailed);
            ctx.request_repaint();
        }));
    }
    async fn ready(&self) -> Result<Event> {
        let me = self.client()?.get_me().await?;
        Ok(Event::Ready(me.id().bare_id().context("Нет ID аккаунта")?))
    }
    fn connect(&mut self, id: i32, session: MemorySession) -> Client {
        *self = Self::default();
        self.api_id = id;
        self.session = Arc::new(session);
        let pool = SenderPool::with_configuration(
            self.session.clone(),
            id,
            ConnectionParams {
                app_version: concat!("Glasem ", env!("CARGO_PKG_VERSION")).into(),
                device_model: "Glasem Desktop".into(),
                ..Default::default()
            },
        );
        let client = Client::new(pool.handle);
        self.updates = Some(pool.updates);
        self.runner = Some(tokio::spawn(async move {
            let _ = pool.runner.run().await;
        }));
        self.client = Some(client.clone());
        client
    }
    fn peer(&self, id: i64) -> Result<PeerRef> {
        self.peers
            .get(&id)
            .copied()
            .context("Обновите список чатов")
    }
    fn client(&self) -> Result<Client> {
        self.client.clone().context("Сначала войдите в Telegram")
    }
    async fn persist(&mut self) -> Result<Event> {
        self.login = None;
        self.password = None;
        if let Err(e) = storage::save(self.api_id, &self.session) {
            let _ = self.client()?.sign_out().await;
            bail!("Не удалось сохранить сеанс Windows. Начните вход заново. {e}");
        }
        self.ready().await
    }

    async fn handle(&mut self, r: Request, ghost: &AtomicBool) -> Result<Event> {
        match r {
            Request::Restore => {
                let Some((id, s)) = storage::load()? else {
                    return Ok(Event::Login);
                };
                let client = self.connect(id, s);
                if client.is_authorized().await? {
                    return self.ready().await;
                }
                storage::clear()?;
                Ok(Event::Login)
            }
            Request::Login(id, hash, phone) => {
                ensure!(
                    id > 0 && hash.len() == 32 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
                    "Проверьте API ID и API Hash"
                );
                ensure!(
                    phone.starts_with('+')
                        && (8..=16).contains(&phone.len())
                        && phone[1..].bytes().all(|b| b.is_ascii_digit()),
                    "Введите номер с кодом страны, например +79991234567"
                );
                let client = self.connect(id, MemorySession::default());
                self.login = Some(client.request_login_code(&phone, &hash).await?);
                Ok(Event::Code)
            }
            Request::Code(code) => {
                match self
                    .client()?
                    .sign_in(self.login.as_ref().context("Запросите код ещё раз")?, &code)
                    .await
                {
                    Ok(_) => self.persist().await,
                    Err(SignInError::PasswordRequired(p)) => {
                        self.password = Some(p);
                        Ok(Event::Password)
                    }
                    Err(SignInError::InvalidCode) => bail!("Неверный или устаревший код"),
                    Err(e) => Err(e.into()),
                }
            }
            Request::Password(pass) => {
                let p = self
                    .password
                    .take()
                    .context("Повторите вход с номера телефона")?;
                match self.client()?.check_password(p, pass.as_bytes()).await {
                    Ok(_) => self.persist().await,
                    Err(SignInError::InvalidPassword(p)) => {
                        self.password = Some(p);
                        bail!("Неверный пароль")
                    }
                    Err(e) => Err(e.into()),
                }
            }
            Request::Logout => {
                self.client()?.sign_out().await?;
                *self = Self::default();
                storage::clear()?;
                Ok(Event::Login)
            }
            Request::Dialogs(n) => {
                let mut dialogs = self.client()?.iter_dialogs().limit(n);
                let mut chats = Vec::new();
                while let Some(d) = dialogs.next().await? {
                    let Some(id) = d.peer_id().bot_api_dialog_id() else {
                        continue;
                    };
                    let Some(peer) = d.peer().to_ref().await.map_err(anyhow::Error::from_boxed)?
                    else {
                        continue;
                    };
                    self.peers.insert(id, peer);
                    let unread = match &d.raw {
                        tl::enums::Dialog::Dialog(x) => x.unread_count,
                        _ => 0,
                    };
                    let name = match d.peer() {
                        Peer::User(u) if u.is_self() => "Избранное".to_owned(),
                        Peer::User(u) if !u.full_name().is_empty() => u.full_name(),
                        p => p.name().unwrap_or("Без имени").to_owned(),
                    };
                    let last = d.last_message.as_ref().map(bubble).unwrap_or_default();
                    chats.push(Chat {
                        id,
                        name,
                        preview: last.text,
                        own: last.own,
                        time: last.time,
                        unread,
                        group: matches!(d.peer(), Peer::Group(_)),
                        channel: matches!(d.peer(), Peer::Channel(_)),
                    });
                }
                Ok(Event::Dialogs(chats))
            }
            Request::History(id, before, read) => {
                let client = self.client()?;
                let peer = self.peer(id)?;
                let mut it = client.iter_messages(peer).offset_id(before).limit(50);
                let mut rows = Vec::new();
                while let Some(m) = it.next().await? {
                    rows.push(bubble(&m))
                }
                rows.reverse();
                let receipt =
                    read && before == 0 && !rows.is_empty() && !ghost.load(Ordering::Acquire);
                if receipt {
                    client.mark_as_read(peer).await?;
                }
                Ok(Event::History(id, before, rows, receipt))
            }
            Request::Send(id, draft, silent) => {
                ensure!(draft.valid(), "Проверьте длину сообщения");
                let client = self.client()?;
                let peer = self.peer(id)?;
                let mut msg = InputMessage::new()
                    .text(draft.text)
                    .silent(silent)
                    .reply_to(draft.reply);
                if let Some(path) = draft.file {
                    let file = client.upload_file(&path).await?;
                    msg = msg.file(file);
                }
                if let Some(edit) = draft.edit {
                    client.edit_message(peer, edit, msg).await?;
                } else {
                    client.send_message(peer, msg).await?;
                }
                Ok(Event::Sent(id))
            }
            Request::Photo(id, mid) => {
                let client = self.client()?;
                let msgs = client.get_messages_by_id(self.peer(id)?, &[mid]).await?;
                let photo = msgs
                    .first()
                    .and_then(Option::as_ref)
                    .and_then(Message::photo)
                    .context("Фото недоступно")?;
                let mut stream = client.iter_download(&photo);
                let mut bytes = Vec::new();
                while let Some(chunk) = stream.next().await? {
                    ensure!(
                        bytes.len() + chunk.len() <= 12 * 1024 * 1024,
                        "Фото больше 12 МБ"
                    );
                    bytes.extend(chunk);
                }
                let mut reader =
                    image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(8192);
                limits.max_image_height = Some(8192);
                limits.max_alloc = Some(128 * 1024 * 1024);
                reader.limits(limits);
                let img = reader.decode()?.thumbnail(1200, 1000).into_rgba8();
                Ok(Event::Photo(
                    id,
                    mid,
                    egui::ColorImage::from_rgba_unmultiplied(
                        [img.width() as usize, img.height() as usize],
                        img.as_raw(),
                    ),
                ))
            }
        }
    }
}

fn bubble(m: &Message) -> Bubble {
    let date = DateTime::from_timestamp(m.date().as_second(), 0)
        .unwrap_or_default()
        .with_timezone(&Local);
    let text = if !m.text().is_empty() {
        m.text().to_owned()
    } else {
        match m.media() {
            Some(Media::Photo(_)) => "Фотография",
            Some(Media::Sticker(_)) => "Стикер",
            Some(Media::Document(_)) => "Файл",
            Some(Media::Poll(_)) => "Опрос",
            Some(_) => "Вложение",
            None => "Служебное сообщение",
        }
        .into()
    };
    Bubble {
        retainable: matches!(&m.raw,tl::enums::Message::Message(raw)
            if !raw.noforwards && raw.ttl_period.is_none() && raw.media.is_none() && !raw.message.is_empty()),
        deleted: false,
        id: m.id(),
        sender: m.sender().and_then(Peer::name).unwrap_or_default().into(),
        own: m.outgoing(),
        text,
        time: date.format("%H:%M").to_string(),
        day: date.format("%d.%m.%Y").to_string(),
        photo: m.photo().is_some(),
        edited: m.edit_date().is_some(),
        reply: m.reply_to_message_id(),
    }
}
