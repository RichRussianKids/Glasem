use crate::{model::*, storage};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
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
use grammers_session::{Session, updates::UpdatesLike};
use grammers_session::{storages::MemorySession, types::PeerRef};

fn parse_app(id: &str, hash: &str) -> Result<(i32, String)> {
    let id = id.trim().parse::<i32>().unwrap_or_default();
    let hash = hash.trim();
    ensure!(
        id > 0 && hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        crate::lang::t(
            "This build is missing Telegram credentials. Contact the developer.",
            "Эта сборка Glasem не настроена для входа в Telegram. Обратитесь к разработчику."
        )
    );
    Ok((id, hash.to_owned()))
}
fn app_credentials() -> Result<(i32, String)> {
    parse_app(
        option_env!("TELEGRAM_API_ID").unwrap_or_default(),
        option_env!("TELEGRAM_API_HASH").unwrap_or_default(),
    )
}
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    collections::HashMap,
    sync::{Arc, mpsc},
    time::Duration,
};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

pub enum Request {
    Folders(crate::folder_editor::Job),
    Stickers(crate::stickers::Task),
    Video(i64, crate::cinema::Fetch),
    Stories(i64, crate::stories::Job),
    Tools(i64, crate::suite::Job),
    Manage(i64, crate::dialog::Action),
    Global(String),
    Remember(i64, PeerRef),
    CopyPhoto(i64, i32),
    Browse(i64, u64, crate::browse::Mode),
    GiftMotion(
        Box<grammers_client::media::Document>,
        std::sync::mpsc::SyncSender<crate::gift_motion::Clip>,
    ),
    Gifts(u64, crate::gifts::Query),
    ReactionIcon(i64, Box<grammers_client::media::PhotoSize>),
    Custom(String),
    Devices,
    Play(i64, i32, String),
    MessageAction(i64, i32, Action),
    Download(i64, i32, std::path::PathBuf),
    Gallery(i64, crate::gallery::Tab, i32),
    Change(i64, crate::profile::Change),
    Profile(i64),
    Mark(i64, bool),
    Offline,
    Restore,
    Qr,
    PollQr,
    CancelQr,
    Login(String),
    Code(String),
    Password(String),
    Logout,
    Dialogs(bool),
    History(i64, i32, bool),
    Send(i64, Draft, bool, bool),
    Photo(i64, i32),
    Preview(i64, i32),
    Resolve(String),
    SavedCounts(i64),
}
pub enum Event {
    Folders(crate::folder_editor::Reply),
    Stories(i64, crate::stories::Reply),
    Tools(i64, crate::suite::Reply),
    Managed(i64, crate::dialog::Action),
    Reader(i64, Vec<Bubble>),
    Global(String, crate::global::Page),
    Clipboard(image::RgbaImage),
    Browse(i64, u64, Option<Vec<Bubble>>),
    Gifts(u64, Option<crate::gifts::Page>),
    ReactionIcon(i64, Option<egui::ColorImage>),
    Identity(Box<crate::profile::Details>),
    Picker(crate::reactions::Catalog),
    Custom(String, Vec<crate::reactions::Item>),
    DownloadFailed(String),
    Translation(String),
    Devices(Vec<(String, String)>),
    Audio(i64, i32, crate::gallery::Track, String),
    Updated(i64, i32, Action, Option<Bubble>),
    VoiceReady(crate::calls::Control),
    Voice(Option<crate::calls::View>, String),
    Downloaded,
    Gallery(i64, crate::gallery::Tab, Option<Vec<crate::gallery::Item>>),
    Changed(i64, crate::profile::Change),
    Profile(i64, Option<crate::profile::Details>),
    Presence(i64, crate::profile::Presence),
    Marked(i64, bool),
    Status(bool),
    Qr(qrcode::QrCode, i32),
    Waiting,
    SignedOut,
    Login,
    Code,
    Password,
    Ready(i64),
    MuteUpdate(i64, i32),
    Live(i64, Bubble, Option<bool>),
    Removed(Option<i64>, Vec<i32>),
    Activity(crate::activity::Signal),
    StreamFailed,
    StreamWaiting(bool),
    RetryRead(Option<i64>, Duration),
    Dialogs(Vec<Chat>, Vec<(usize, String)>, bool, bool),
    Avatar(i64, egui::ColorImage),
    History(i64, i32, Vec<Bubble>, bool),
    Sent(i64, bool),
    Photo(i64, i32, egui::ColorImage),
    Preview(i64, i32, Option<egui::ColorImage>),
    Resolved(Box<Chat>),
    SavedCounts(i64, crate::gallery::Counts),
    RefreshError(String),
    Error(String),
}
pub struct Link {
    pub ghost: Arc<AtomicBool>,
    pub tx: UnboundedSender<Request>,
    pub rx: mpsc::Receiver<Event>,
}
pub enum Action {
    Vote(Vec<Vec<u8>>),
    Forward(i64),
    Translate(&'static str),
    Reaction(Option<tl::enums::Reaction>),
    Pin(bool),
    Save,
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
        tokio::task::LocalSet::new().block_on(&rt, async move {
            let mut worker = Worker::default();
            while let Some(request) = requests.recv().await {
                if let Request::Video(id,fetch)=request{if let(Ok(c),Ok(peer))=(worker.client(),worker.peer(id)){tokio::spawn(fetch.run(c,peer,ctx.clone()));}continue;}
                if let Request::SavedCounts(id) = request {
                    if let Ok(client) = worker.client() {
                        let events = events.clone();
                        let ctx = ctx.clone();
                        tokio::spawn(async move {
                            let counts = tokio::time::timeout(
                                Duration::from_secs(15),
                                crate::gallery::counts(&client),
                            )
                            .await
                            .unwrap_or_default();
                            let _ = events.send(Event::SavedCounts(id, counts));
                            ctx.request_repaint();
                        });
                    }
                    continue;
                }
                if let Request::Preview(id, mid) = request {
                    let target = (worker.client(), worker.peer(id));
                    let events = events.clone();
                    let ctx = ctx.clone();
                    tokio::spawn(async move {
                        let img = match target {
                            (Ok(client), Ok(peer)) => tokio::time::timeout(
                                Duration::from_secs(12),
                                preview(client, peer, mid),
                            )
                            .await
                            .ok()
                            .and_then(Result::ok),
                            _ => None,
                        };
                        let _ = events.send(Event::Preview(id, mid, img));
                        ctx.request_repaint();
                    });
                    continue;
                }
                if let Request::Gallery(id, tab, offset) = request {
                    if let Some(t) = worker.gallery_task.take() {
                        t.abort();
                    }
                    if id == 0 {
                        continue;
                    }
                    let target = (worker.client(), worker.peer(id));
                    let events = events.clone();
                    let ctx = ctx.clone();
                    worker.gallery_task = Some(tokio::spawn(async move {
                        let page = match target {
                            (Ok(client), Ok(peer)) => tokio::time::timeout(
                                Duration::from_secs(30),
                                crate::gallery::load(&client, peer, tab, offset, &ctx),
                            )
                            .await
                            .ok()
                            .and_then(Result::ok),
                            _ => None,
                        };
                        let _ = events.send(Event::Gallery(id, tab, page));
                        ctx.request_repaint();
                    }));
                    continue;
                }
                while worker.jobs.try_join_next().is_some(){}
if let Request::Remember(id,p)=request{worker.peers.insert(id,p);continue;}
if let Request::Global(q)=request{
if let Some(task)=worker.search_task.take(){task.abort();}
if !q.is_empty()&&let Ok(c)=worker.client(){
let events=events.clone();let ctx=ctx.clone();let tx=worker.avatar_tx.clone();
worker.search_task=Some(tokio::spawn(async move{
let page=tokio::time::timeout(Duration::from_secs(18),crate::global::fetch(c,&q,tx)).await.unwrap_or_default();
let _=events.send(Event::Global(q,page));ctx.request_repaint();}));}
continue;}
if let Request::Browse(id,seq,mode)=request{
if let Some(active)=worker.browse_task.take(){active.abort();}
let target=(worker.client(),worker.peer(id));
let events=events.clone();let ctx=ctx.clone();
worker.browse_task=Some(tokio::spawn(async move{
let page=if let (Ok(c),Ok(peer))=target{tokio::time::timeout(Duration::from_secs(22),crate::browse::fetch(c,peer,mode)).await.ok().and_then(Result::ok)}else{None};
let _=events.send(Event::Browse(id,seq,page));ctx.request_repaint();}));
continue;
}
if let Request::Stickers(task)=request{
    worker.jobs.spawn(task.run(worker.client(),ctx.clone()));
    continue;
}
if let Request::GiftMotion(doc,tx)=request{
if let Ok(c)=worker.client(){let ui=ctx.clone();worker.jobs.spawn(async move{let _=tokio::time::timeout(Duration::from_secs(14),crate::gift_motion::play(c,*doc,tx,ui)).await;});}
continue;
}
if let Request::Gifts(serial,q)=request{
let client=worker.client();
let target=q.peer.map(|id|worker.peer(id).map(|p|tl::enums::InputPeer::from(&p))).unwrap_or(Ok(tl::enums::InputPeer::PeerSelf));
let events=events.clone();let ctx=ctx.clone();
worker.jobs.spawn(async move{
let page=if let (Ok(c),Ok(peer))=(client,target){tokio::time::timeout(Duration::from_secs(22),crate::gifts::fetch(c,peer,q)).await.ok().and_then(Result::ok)}else{None};
let _=events.send(Event::Gifts(serial,page));ctx.request_repaint();});
continue;
}
if let Request::ReactionIcon(id,thumb)=request{
let client=worker.client();let events=events.clone();let ctx=ctx.clone();
worker.jobs.spawn(async move{
let img=if let Ok(c)=client{tokio::time::timeout(Duration::from_secs(8),thumbnail(c,vec![*thumb])).await.ok().and_then(Result::ok)}else{None};
let _=events.send(Event::ReactionIcon(id,img));ctx.request_repaint();});
continue;
}
if let Request::Custom(q)=request {
let client=worker.client();let events=events.clone();let ctx=ctx.clone();
worker.jobs.spawn(async move{let items=if let Ok(c)=client{crate::reactions::search(&c,&q).await}else{vec![]};let _=events.send(Event::Custom(q,items));ctx.request_repaint();});
continue;
}
if let Request::Download(id,mid,path)=request {
let target=(worker.client(),worker.peer(id));let events=events.clone();let ctx=ctx.clone();
worker.jobs.spawn(async move{let result=tokio::time::timeout(Duration::from_secs(7200),async {let (client,peer)=target;let client=client?;
                let rows = client.get_messages_by_id(peer?, &[mid]).await?;
                let m = rows
                    .first()
                    .and_then(Option::as_ref)
                    .context(crate::lang::t("Message unavailable","Сообщение недоступно"))?;
                ensure!(
                    matches!(&m.raw,tl::enums::Message::Message(v) if !v.noforwards && v.ttl_period.is_none()),
                    crate::lang::t("Saving unavailable","Сохранение недоступно")
                );
                let media = m.media().context(crate::lang::t("No attachment","Нет вложения"))?;
                ensure!(
                    media.size().is_some_and(|s| s <= 4usize << 30),
                    crate::lang::t("File size unknown or over 4 GB","Размер файла неизвестен или превышает 4 ГБ")
                );
                ensure!(!path.exists(), crate::lang::t("Choose a new file name","Выберите новое имя файла"));
                let mut stream = client.iter_download(&media);
                let temp =
                    tempfile::NamedTempFile::new_in(path.parent().context(crate::lang::t("Select folder","Выберите папку"))?)?;
                let mut file = tokio::fs::File::from_std(temp.reopen()?);
                use tokio::io::AsyncWriteExt;
                let mut n = 0usize;
                while let Some(bytes) = stream.next().await? {
                    n += bytes.len();
                    ensure!(n <= 4usize << 30, crate::lang::t("File too large","Файл слишком большой"));
                    file.write_all(&bytes).await?;
                }
                file.flush().await?;
                drop(file);
                ensure!(media.size() == Some(n), crate::lang::t("Download interrupted","Загрузка прервалась"));
                temp.persist_noclobber(path)?;
                Ok::<_,anyhow::Error>(Event::Downloaded)
            }).await;
let _=events.send(match result{Ok(Ok(v))=>v,Ok(Err(e))=>Event::DownloadFailed(e.to_string()),Err(_)=>Event::DownloadFailed(crate::lang::t("Download timed out","Истекло время загрузки").into())});ctx.request_repaint();});
continue;
}
if let Request::Profile(id) = request {
                    if let Some(task) = worker.profile_task.take() {
                        task.abort();
                    }
                    let target = (worker.client(), worker.peer(id));
                    let events = events.clone();
                    let ctx = ctx.clone();
                    worker.profile_task = Some(tokio::spawn(async move {
                        let details = match target {
                            (Ok(client), Ok(peer)) => tokio::time::timeout(
                                Duration::from_secs(8),
                                crate::profile::load(client, peer),
                            )
                            .await
                            .ok()
                            .and_then(Result::ok),
                            _ => None,
                        };
                        let _ = events.send(Event::Profile(id, details));
                        ctx.request_repaint();
                    }));
                    continue;
                }
                if matches!(request, Request::Offline) {
                    if let Some(client) = worker.client.clone()
                        && gate.load(Ordering::Acquire)
                    {
                        let ok = matches!(
                            tokio::time::timeout(
                                Duration::from_secs(5),
                                client.invoke(&tl::functions::account::UpdateStatus {
                                    offline: true
                                })
                            )
                            .await,
                            Ok(Ok(true))
                        );
                        let _ = events.send(Event::Status(ok));
                        ctx.request_repaint();
                    }
                    continue;
                }
                let refresh = matches!(request,Request::Dialogs(_)|Request::History(..));
                let retry = match &request{Request::Dialogs(_)=>Some(None),Request::History(id,0,_)=>Some(Some(*id)),_=>None};
                let wait = if matches!(
                    request,
                    Request::Send(_,ref d,..) if d.has_attachment()
                ) {
                    7200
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
                    Ok(Err(e)) => match (retry,e.downcast_ref::<grammers_client::InvocationError>().and_then(crate::recovery::minimum)){
                        (Some(history),Some(delay))=>Event::RetryRead(history,delay),
                        _=>Event::Error(format!("{e:#}")),
                    },
                    Err(_) if retry.is_some()=>Event::RetryRead(retry.flatten(),Duration::ZERO),
                    Err(_) => Event::Error(
                        crate::lang::t("Request timed out. Check your connection and chat before retrying.","Время запроса истекло. Проверьте соединение и историю перед повтором.")
                            .into(),
                    ),
                };
                let event=match event{
                    Event::Error(e) if refresh=>Event::RefreshError(e),
                    other=>other
                };
                let ready = matches!(event, Event::Ready(_));
                if events.send(event).is_err() {
                    break;
                }
                if ready {
                    worker.listen(events.clone(), ctx.clone());
                }
                ctx.request_repaint();
            }
        });
    });
    Link { tx, rx, ghost }
}

#[derive(Default)]
struct Worker {
    default_mute: [Option<i32>; 3],
    voice: Option<tokio::task::JoinHandle<()>>,
    gallery_task: Option<tokio::task::JoinHandle<()>>,
    cursor: Option<grammers_client::client::DialogIter>,
    filters: Vec<tl::enums::DialogFilter>,
    filter_time: Option<std::time::Instant>,
    avatar_tx: Option<UnboundedSender<(i64, Peer)>>,
    search_task: Option<tokio::task::JoinHandle<()>>,
    browse_task: Option<tokio::task::JoinHandle<()>>,
    profile_task: Option<tokio::task::JoinHandle<()>>,
    jobs: tokio::task::JoinSet<()>,
    avatar_task: Option<tokio::task::JoinHandle<()>>,
    avatars: std::collections::HashSet<i64>,
    qr: Option<i32>,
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
        if let Some(task) = self.voice.take() {
            task.abort();
        }
        if let Some(t) = self.gallery_task.take() {
            t.abort();
        }
        if let Some(task) = self.search_task.take() {
            task.abort();
        }
        if let Some(task) = self.browse_task.take() {
            task.abort();
        }
        if let Some(task) = self.profile_task.take() {
            task.abort();
        }
        if let Some(task) = self.avatar_task.take() {
            task.abort();
        }
        if let Some(task) = self.listener.take() {
            task.abort();
        }
        if let Some(r) = self.runner.take() {
            r.abort()
        }
    }
}
impl Worker {
    async fn begin_qr(&mut self) -> Result<Event> {
        let (id, _) = app_credentials()?;
        self.connect(id, MemorySession::default());
        self.qr_token().await
    }
    async fn qr_token(&mut self) -> Result<Event> {
        let (_, hash) = app_credentials()?;
        use tl::enums::auth::LoginToken as Token;
        let client = self.client()?;
        let mut token = client
            .invoke(&tl::functions::auth::ExportLoginToken {
                api_id: self.api_id,
                api_hash: hash,
                except_ids: vec![],
            })
            .await;
        if let Ok(Token::MigrateTo(m)) = token {
            self.session.set_home_dc_id(m.dc_id).await?;
            token = client
                .invoke(&tl::functions::auth::ImportLoginToken { token: m.token })
                .await;
        }
        self.qr = None;
        match token {
            Ok(Token::Token(t)) => {
                let url = format!("tg://login?token={}", URL_SAFE_NO_PAD.encode(t.token));
                self.qr = Some(t.expires);
                Ok(Event::Qr(qrcode::QrCode::new(url)?, t.expires))
            }
            Ok(Token::Success(_)) => self.persist().await,
            Err(e) if e.is("API_ID_PUBLISHED_FLOOD") || e.is("API_ID_INVALID") => {
                bail!(crate::lang::t(
                    "Telegram rejected the Glasem app registration. Contact the developer.",
                    "Telegram отклонил регистрацию приложения Glasem. Сообщите разработчику."
                ))
            }
            Ok(Token::MigrateTo(_)) => {
                bail!(crate::lang::t("Retry QR login", "Повторите вход по QR"))
            }
            Err(e) if e.is("SESSION_PASSWORD_NEEDED") => {
                let info = client
                    .invoke(&tl::functions::account::GetPassword {})
                    .await?;
                self.password = Some(PasswordToken::new(info.into()));
                Ok(Event::Password)
            }
            Err(e) => Err(e.into()),
        }
    }
    fn listen(&mut self, events: mpsc::Sender<Event>, ctx: egui::Context) {
        let (tx, mut rx) = unbounded_channel::<(i64, Peer)>();
        self.avatar_tx = Some(tx);
        let sender = events.clone();
        let repaint = ctx.clone();
        let downloader = self.client.clone().unwrap();
        let client = downloader.clone();
        let notify = events.clone();
        let ui = ctx.clone();
        self.jobs.spawn(async move {
            if let Ok(me) = client.get_me().await {
                let premium = matches!(&me.raw,tl::enums::User::User(u) if u.premium);
                let details = async {
                    if let Ok(Some(peer)) = me.to_ref().await
                        && let Ok(info) = crate::profile::load(client.clone(), peer).await
                    {
                        let _ = notify.send(Event::Identity(Box::new(info)));
                        ui.request_repaint();
                    }
                };
                let catalog = async {
                    let _ = notify.send(Event::Picker(
                        crate::reactions::load(&client, premium).await,
                    ));
                    ui.request_repaint();
                };
                tokio::join!(details, catalog);
            }
        });
        self.avatar_task = Some(tokio::spawn(async move {
            while let Some((id, peer)) = rx.recv().await {
                if let Ok(Ok(img)) =
                    tokio::time::timeout(Duration::from_secs(8), avatar_image(&downloader, peer))
                        .await
                {
                    if sender.send(Event::Avatar(id, img)).is_err() {
                        break;
                    }
                    repaint.request_repaint();
                }
            }
        }));
        let (Some(client), Some(rx)) = (self.client.clone(), self.updates.take()) else {
            return;
        };
        let (voice, commands) = unbounded_channel();
        self.voice = Some(tokio::task::spawn_local(crate::calls::run(
            client.clone(),
            events.clone(),
            ctx.clone(),
            commands,
        )));
        let _ = events.send(Event::VoiceReady(voice.clone()));
        self.listener = Some(tokio::spawn(async move {
            if let Ok(mut stream) = client.stream_updates(rx, Default::default()).await {
                let mut backoff = crate::recovery::Backoff::default();
                let mut interrupted = false;
                loop {
                    let update = match stream.next().await {
                        Ok(update) => {
                            if interrupted {
                                interrupted = false;
                                backoff.clear();
                                if events.send(Event::StreamWaiting(false)).is_err() {
                                    return;
                                }
                                ctx.request_repaint();
                            }
                            update
                        }
                        Err(e) => {
                            let Some(floor) = crate::recovery::minimum(&e) else {
                                break;
                            };
                            if !interrupted {
                                interrupted = true;
                                if events.send(Event::StreamWaiting(true)).is_err() {
                                    return;
                                }
                                ctx.request_repaint();
                            }
                            tokio::time::sleep(backoff.next(floor)).await;
                            continue;
                        }
                    };
                    let fresh = matches!(&update, Update::NewMessage(_));
                    let event = match update {
                        Update::Raw(r) => match r.raw {
                            tl::enums::Update::PhoneCall(c) => {
                                let _ = voice
                                    .send(crate::calls::Command::Update(Box::new(c.phone_call)));
                                continue;
                            }
                            tl::enums::Update::PhoneCallSignalingData(s) => {
                                let _ = voice
                                    .send(crate::calls::Command::Signal(s.phone_call_id, s.data));
                                continue;
                            }
                            tl::enums::Update::NotifySettings(update) => {
                                let tl::enums::NotifyPeer::Peer(target) = update.peer else {
                                    continue;
                                };
                                let id = match target.peer {
                                    tl::enums::Peer::User(v) => v.user_id,
                                    tl::enums::Peer::Chat(v) => -v.chat_id,
                                    tl::enums::Peer::Channel(v) => -1000000000000 - v.channel_id,
                                };
                                let tl::enums::PeerNotifySettings::Settings(n) =
                                    update.notify_settings;
                                let Some(until) = n.mute_until else { continue };
                                Event::MuteUpdate(id, until)
                            }
                            tl::enums::Update::UserStatus(s) => {
                                Event::Presence(s.user_id, crate::profile::presence(&s.status))
                            }
                            ref other => match crate::activity::Signal::from_update(other) {
                                Some(signal) => Event::Activity(signal),
                                None => continue,
                            },
                        },
                        Update::NewMessage(m) | Update::MessageEdited(m) => {
                            let Some(id) = m.peer_id().bot_api_dialog_id() else {
                                continue;
                            };
                            Event::Live(id, bubble(&m), fresh.then(|| m.silent()))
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
        if let Some(peer) = me.to_ref().await.map_err(anyhow::Error::from_boxed)? {
            self.session
                .cache_peer(grammers_session::types::PeerInfo::User {
                    id: me
                        .id()
                        .bare_id()
                        .context(crate::lang::t("No user ID", "Нет ID пользователя"))?,
                    auth: Some(peer.auth),
                    is_self: Some(true),
                    bot: Some(false),
                })
                .await?;
        }
        Ok(Event::Ready(me.id().bare_id().context(crate::lang::t(
            "No account ID",
            "Нет ID аккаунта",
        ))?))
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
        self.peers.get(&id).copied().context(crate::lang::t(
            "Refresh your chats",
            "Обновите список чатов",
        ))
    }
    fn client(&self) -> Result<Client> {
        self.client.clone().context(crate::lang::t(
            "Sign in to Telegram first",
            "Сначала войдите в Telegram",
        ))
    }
    async fn persist(&mut self) -> Result<Event> {
        self.login = None;
        self.password = None;
        if let Err(e) = storage::save(self.api_id, &self.session) {
            let _ = self.client()?.sign_out().await;
            bail!(crate::localized!(
                "Could not save Windows session. Sign in again. {e}",
                "Не удалось сохранить сеанс Windows. Начните вход заново. {e}"
            ));
        }
        self.ready().await
    }

    async fn handle(&mut self, r: Request, ghost: &AtomicBool) -> Result<Event> {
        match r {
            Request::SavedCounts(..) | Request::Preview(..) => unreachable!(),
            Request::Resolve(name) => {
                let p = self
                    .client()?
                    .resolve_username(&name)
                    .await?
                    .context(crate::lang::t(
                        "No such user or channel",
                        "Такого пользователя или канала нет",
                    ))?;
                let id = p
                    .id()
                    .bot_api_dialog_id()
                    .context(crate::lang::t("Missing chat ID", "Нет идентификатора чата"))?;
                let peer = p
                    .to_ref()
                    .await
                    .map_err(anyhow::Error::from_boxed)?
                    .context(crate::lang::t("Chat unavailable", "Чат недоступен"))?;
                self.peers.insert(id, peer);
                if let Some(tx) = &self.avatar_tx {
                    let _ = tx.send((id, p.clone()));
                }
                Ok(Event::Resolved(Box::new(Chat {
                    id,
                    peer: Some(peer),
                    name: p.name().unwrap_or(&name).into(),
                    username: p.username().unwrap_or(&name).into(),
                    group: matches!(p, Peer::Group(_)),
                    channel: matches!(p, Peer::Channel(_)),
                    post_messages: matches!(&p,Peer::Channel(c) if c.raw.creator||c.admin_rights().is_some_and(|r|r.post_messages)),
                    edit_messages: matches!(&p,Peer::Channel(c) if c.raw.creator||c.admin_rights().is_some_and(|r|r.edit_messages)),
                    bot: matches!(&p,Peer::User(u) if u.is_bot()),
                    verified: matches!(&p,Peer::User(u) if u.verified()),
                    own_dialog: matches!(&p,Peer::User(u) if u.is_self()),
                    contact: matches!(&p,Peer::User(u) if u.contact()),
                    presence: match &p {
                        Peer::User(u) => crate::profile::presence(u.status()),
                        _ => Default::default(),
                    },
                    ..Default::default()
                })))
            }
            Request::Devices => {
                let tl::enums::account::Authorizations::Authorizations(list) = self
                    .client()?
                    .invoke(&tl::functions::account::GetAuthorizations {})
                    .await?;
                Ok(Event::Devices(
                    list.authorizations
                        .into_iter()
                        .map(|tl::enums::Authorization::Authorization(a)| {
                            let when = DateTime::from_timestamp(a.date_active.into(), 0)
                                .unwrap_or_default()
                                .with_timezone(&Local)
                                .format("%d.%m.%y %H:%M");
                            (
                                format!("{}  {}", a.app_name, a.app_version),
                                format!(
                                    "{} · {} · {}",
                                    a.device_model,
                                    a.country,
                                    if a.current {
                                        crate::lang::t("This device", "Это устройство").into()
                                    } else {
                                        when.to_string()
                                    }
                                ),
                            )
                        })
                        .collect(),
                ))
            }
            Request::Stories(id, job) => {
                crate::stories::run(self.client()?, self.peer(id)?, id, job).await
            }
            Request::Tools(id, job) => {
                let dest = if let crate::suite::Job::Forward(target, ..) = &job {
                    Some(self.peer(*target)?)
                } else {
                    None
                };
                crate::suite::execute(self.client()?, self.peer(id)?, id, job, dest).await
            }
            Request::MessageAction(id, mid, action) => {
                let client = self.client()?;
                let peer = self.peer(id)?;
                match &action {
                    Action::Vote(options) => {
                        crate::polls::vote(client.clone(), peer, mid, options.clone()).await?
                    }
                    Action::Forward(dest) => {
                        client
                            .forward_messages(self.peer(*dest)?, &[mid], peer)
                            .await?;
                        return Ok(Event::Updated(id, mid, action, None));
                    }
                    Action::Translate(lang) => {
                        let tl::enums::messages::TranslatedText::TranslateResult(res) = client
                            .invoke(&tl::functions::messages::TranslateText {
                                peer: Some(peer.into()),
                                id: Some(vec![mid]),
                                text: None,
                                to_lang: (*lang).into(),
                                tone: None,
                            })
                            .await?;
                        let tl::enums::TextWithEntities::Entities(value) = res
                            .result
                            .into_iter()
                            .next()
                            .context(crate::lang::t("No translation", "Нет перевода"))?;
                        return Ok(Event::Translation(value.text));
                    }
                    Action::Reaction(Some(emoji)) => {
                        let messages = client.get_messages_by_id(peer, &[mid]).await?;
                        let m =
                            messages
                                .first()
                                .and_then(Option::as_ref)
                                .context(crate::lang::t(
                                    "Message unavailable",
                                    "Сообщение недоступно",
                                ))?;
                        let counts = match &m.raw {
                            tl::enums::Message::Message(raw) => raw
                                .reactions
                                .as_ref()
                                .map(|tl::enums::MessageReactions::Reactions(v)| {
                                    v.results.as_slice()
                                })
                                .unwrap_or_default(),
                            _ => &[][..],
                        };
                        let premium = counts
                            .iter()
                            .any(|tl::enums::ReactionCount::Count(c)| c.chosen_order.is_some())
                            && matches!(client.get_me().await?.raw,tl::enums::User::User(u) if u.premium);
                        client
                            .send_reactions(
                                peer,
                                mid,
                                crate::reactions::toggle(counts, emoji, premium),
                            )
                            .await?
                    }
                    Action::Reaction(None) => {
                        client
                            .send_reactions(peer, mid, Vec::<tl::enums::Reaction>::new())
                            .await?
                    }
                    Action::Pin(true) => client.pin_message(peer, mid).await?,
                    Action::Pin(false) => client.unpin_message(peer, mid).await?,
                    Action::Save => {
                        let me = client
                            .get_me()
                            .await?
                            .to_ref()
                            .await
                            .map_err(anyhow::Error::from_boxed)?
                            .context(crate::lang::t(
                                "Saved Messages unavailable",
                                "Нет доступа к Избранному",
                            ))?;
                        client.forward_messages(me, &[mid], peer).await?;
                        return Ok(Event::Updated(id, mid, action, None));
                    }
                }
                let row = client
                    .get_messages_by_id(peer, &[mid])
                    .await
                    .ok()
                    .and_then(|v| v.into_iter().flatten().next())
                    .as_ref()
                    .map(bubble);
                Ok(Event::Updated(id, mid, action, row))
            }
            Request::Offline | Request::Profile(_) | Request::Gallery(..) => unreachable!(),
            Request::Change(id, change) => {
                crate::profile::change(self.client()?, self.peer(id)?, &change).await?;
                Ok(Event::Changed(id, change))
            }
            Request::Folders(job) => {
                let data = crate::folder_editor::perform(self.client()?, &self.peers, job).await?;
                self.filter_time = None;
                Ok(Event::Folders(data))
            }
            Request::Manage(id, a) => {
                self.filter_time = None;
                crate::dialog::apply(self.client()?, self.peer(id)?, a).await
            }
            Request::Mark(id, read) => {
                let client = self.client()?;
                let peer = self.peer(id)?;
                if read {
                    client.mark_as_read(peer).await?;
                } else {
                    client
                        .invoke(&tl::functions::messages::MarkDialogUnread {
                            unread: true,
                            parent_peer: None,
                            peer: tl::types::InputDialogPeer { peer: peer.into() }.into(),
                        })
                        .await?;
                }
                Ok(Event::Marked(id, read))
            }
            Request::Qr => self.begin_qr().await,
            Request::CancelQr => {
                *self = Self::default();
                Ok(Event::Login)
            }
            Request::PollQr => {
                let expires = self.qr.context(crate::lang::t(
                    "Request a new QR code",
                    "Запросите новый QR-код",
                ))?;
                let mut refresh = Local::now().timestamp() >= i64::from(expires);
                let rx = self
                    .updates
                    .as_mut()
                    .context(crate::lang::t("Disconnected", "Соединение прервано"))?;
                loop {
                    use tokio::sync::mpsc::error::TryRecvError;
                    match rx.try_recv() {
                        Ok(update) => refresh |= login_update(&update),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => return self.begin_qr().await,
                    }
                }
                if refresh {
                    self.qr_token().await
                } else {
                    Ok(Event::Waiting)
                }
            }
            Request::Restore => {
                let Some((id, s)) = storage::load()? else {
                    return self.begin_qr().await;
                };
                let client = self.connect(id, s);
                if client.is_authorized().await? {
                    return self.ready().await;
                }
                storage::clear()?;
                self.begin_qr().await
            }
            Request::Login(phone) => {
                let (id, hash) = app_credentials()?;
                ensure!(
                    phone.starts_with('+')
                        && (8..=16).contains(&phone.len())
                        && phone[1..].bytes().all(|b| b.is_ascii_digit()),
                    crate::lang::t(
                        "Enter the number with country code, e.g. +12025550123",
                        "Введите номер с кодом страны, например +79991234567"
                    )
                );
                let client = self.connect(id, MemorySession::default());
                self.login = Some(client.request_login_code(&phone, &hash).await?);
                Ok(Event::Code)
            }
            Request::Code(code) => {
                match self
                    .client()?
                    .sign_in(
                        self.login.as_ref().context(crate::lang::t(
                            "Request another code",
                            "Запросите код ещё раз",
                        ))?,
                        &code,
                    )
                    .await
                {
                    Ok(_) => self.persist().await,
                    Err(SignInError::PasswordRequired(p)) => {
                        self.password = Some(p);
                        Ok(Event::Password)
                    }
                    Err(SignInError::InvalidCode) => bail!(crate::lang::t(
                        "Invalid or expired code",
                        "Неверный или устаревший код"
                    )),
                    Err(e) => Err(e.into()),
                }
            }
            Request::Password(pass) => {
                let p = self.password.take().context(crate::lang::t(
                    "Retry QR login",
                    "Повторите вход по QR-коду",
                ))?;
                match self.client()?.check_password(p, pass.as_bytes()).await {
                    Ok(_) => self.persist().await,
                    Err(SignInError::InvalidPassword(p)) => {
                        self.password = Some(p);
                        bail!(crate::lang::t("Incorrect password", "Неверный пароль"))
                    }
                    Err(e) => Err(e.into()),
                }
            }
            Request::Logout => {
                self.client()?.sign_out().await?;
                *self = Self::default();
                storage::clear()?;
                Ok(Event::SignedOut)
            }
            Request::Dialogs(next) => {
                if self.filter_time.is_none_or(|t| t.elapsed().as_secs() > 120) {
                    if let Ok(tl::enums::messages::DialogFilters::Filters(list)) = self
                        .client()?
                        .invoke(&tl::functions::messages::GetDialogFilters {})
                        .await
                    {
                        self.filters = list.filters;
                    }
                    let client = self.client()?;
                    use tl::enums::InputNotifyPeer as P;
                    let get = |peer| {
                        let c = client.clone();
                        async move {
                            let tl::enums::PeerNotifySettings::Settings(s) = c
                                .invoke(&tl::functions::account::GetNotifySettings { peer })
                                .await
                                .ok()?;
                            Some(s.mute_until.unwrap_or_default())
                        }
                    };
                    let (people, groups, channels) = tokio::join!(
                        get(P::InputNotifyUsers),
                        get(P::InputNotifyChats),
                        get(P::InputNotifyBroadcasts)
                    );
                    for (old, new) in self.default_mute.iter_mut().zip([people, groups, channels]) {
                        if new.is_some() {
                            *old = new;
                        }
                    }
                    self.filter_time = Some(std::time::Instant::now());
                }
                let mut dialogs = if next {
                    self.cursor.take().context(crate::lang::t(
                        "Refresh your chats",
                        "Обновите список чатов",
                    ))?
                } else {
                    self.client()?.iter_dialogs()
                };
                let mut more = true;
                let mut chats = Vec::new();
                for _ in 0..100 {
                    let Some(d) = dialogs.next().await? else {
                        more = false;
                        break;
                    };
                    let Some(id) = d.peer_id().bot_api_dialog_id() else {
                        continue;
                    };
                    let Some(peer) = d.peer().to_ref().await.map_err(anyhow::Error::from_boxed)?
                    else {
                        continue;
                    };
                    self.peers.insert(id, peer);
                    if let Some(tx) = &self.avatar_tx
                        && self.avatars.len() < 500
                        && self.avatars.insert(id)
                    {
                        let _ = tx.send((id, d.peer().clone()));
                    }
                    let (archived, mute_until) = match &d.raw {
                        tl::enums::Dialog::Dialog(x) => {
                            let tl::enums::PeerNotifySettings::Settings(s) = &x.notify_settings;
                            (
                                x.folder_id == Some(1),
                                s.mute_until
                                    .or(self.default_mute[match d.peer() {
                                        Peer::User(_) => 0,
                                        Peer::Group(_) | Peer::Community(_) => 1,
                                        Peer::Channel(_) => 2,
                                    }])
                                    .unwrap_or_default(),
                            )
                        }
                        _ => (false, 0),
                    };
                    let muted = i64::from(mute_until) > Local::now().timestamp();
                    let unread = match &d.raw {
                        tl::enums::Dialog::Dialog(x) => {
                            x.unread_count.max(i32::from(x.unread_mark))
                        }
                        _ => 0,
                    };
                    let name = match d.peer() {
                        Peer::User(u) if u.is_self() => {
                            crate::lang::t("Saved Messages", "Избранное").to_owned()
                        }
                        Peer::User(u) if !u.full_name().is_empty() => u.full_name(),
                        p => p
                            .name()
                            .unwrap_or(crate::lang::t("Unnamed", "Без имени"))
                            .to_owned(),
                    };
                    let last = d.last_message.as_ref().map(bubble).unwrap_or_default();
                    chats.push(Chat {
                        contact: matches!(d.peer(),Peer::User(u) if u.contact()),
                        display_name: match d.peer() {
                            Peer::User(u) if u.is_self() => u.full_name(),
                            _ => String::new(),
                        },
                        peer: Some(peer),
                        phone: match d.peer() {
                            Peer::User(u) => u.phone().unwrap_or_default().into(),
                            _ => String::new(),
                        },
                        mute_until,
                        username: d.peer().username().unwrap_or_default().into(),
                        verified: matches!(d.peer(),Peer::User(u) if u.verified()),
                        presence: match d.peer() {
                            Peer::User(u) => crate::profile::presence(u.status()),
                            _ => Default::default(),
                        },
                        own_dialog: matches!(d.peer(),Peer::User(u) if u.is_self()),
                        bot: matches!(d.peer(),Peer::User(u) if u.is_bot()),
                        pinned:matches!(&d.raw,tl::enums::Dialog::Dialog(x) if x.pinned), archived,
                        folders: self
                            .filters
                            .iter()
                            .filter_map(|f| {
                                crate::folders::matches(f, d.peer(), unread, archived, muted)
                            })
                            .collect(),
                        id,
                        name,
                        preview: crate::links::preview(&last.text,&last.entities),
                        read_through:match &d.raw{tl::enums::Dialog::Dialog(x)=>x.read_outbox_max_id,_=>0},
                        inbox_through:match &d.raw{tl::enums::Dialog::Dialog(x)=>x.read_inbox_max_id,_=>0},
                        last_id:last.id,
                        own: last.own,
                        time: last.time,
                        unread,
                        group: matches!(d.peer(), Peer::Group(_)),
                        channel: matches!(d.peer(), Peer::Channel(_)),
                        post_messages:matches!(d.peer(),Peer::Channel(c) if c.raw.creator||c.admin_rights().is_some_and(|r|r.post_messages)),
                        edit_messages:matches!(d.peer(),Peer::Channel(c) if c.raw.creator||c.admin_rights().is_some_and(|r|r.edit_messages)),
                    });
                }
                self.cursor = more.then_some(dialogs);
                Ok(Event::Dialogs(
                    chats,
                    crate::folders::names(&self.filters),
                    next,
                    more,
                ))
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
            Request::Send(id, draft, silent, no_preview) => {
                ensure!(
                    draft.valid(),
                    crate::lang::t("Check the message length", "Проверьте длину сообщения")
                );
                let client = self.client()?;
                let peer = self.peer(id)?;
                let posted = draft.delay == 0 && draft.edit.is_none();
                if draft.photos.len() > 1 {
                    crate::suite::album(client, peer, &draft, silent).await?;
                    return Ok(Event::Sent(id, posted));
                }
                let mut msg = InputMessage::new()
                    .fmt_entities(draft.marks.wire(&draft.text))
                    .text(draft.text)
                    .silent(silent || draft.silent_once)
                    .link_preview(!no_preview)
                    .reply_to(draft.reply);
                if draft.delay > 0 && draft.edit.is_none() {
                    msg = msg.schedule_date(Some(
                        std::time::SystemTime::now() + Duration::from_secs(u64::from(draft.delay)),
                    ));
                }
                if let Some(sticker) = draft.sticker {
                    msg = msg.media(sticker.doc.to_raw_input_media());
                } else if let Some(note) = draft.voice {
                    msg = msg.media(note.upload(&client).await?);
                } else if let Some(data) = draft.pasted {
                    let file = client
                        .upload_stream(&mut data.as_slice(), data.len(), "clipboard.png".into())
                        .await?;
                    msg = msg.media(crate::outbox::photo(file.raw, draft.spoiler));
                } else if let Some(path) = draft.photos.first() {
                    msg = msg.media(crate::outbox::photo(
                        client.upload_file(path).await?.raw,
                        draft.spoiler,
                    ));
                } else if let Some(path) = draft.file {
                    let file = client.upload_file(&path).await?;
                    msg = msg.file(file);
                }
                if let Some(edit) = draft.edit {
                    client.edit_message(peer, edit, msg).await?;
                } else {
                    client.send_message(peer, msg).await?;
                }
                Ok(Event::Sent(id, posted))
            }
            Request::Play(id, mid, title) => {
                let client = self.client()?;
                let rows = client.get_messages_by_id(self.peer(id)?, &[mid]).await?;
                let m = rows
                    .first()
                    .and_then(Option::as_ref)
                    .context(crate::lang::t("Recording unavailable", "Запись недоступна"))?;
                ensure!(
                    matches!(&m.raw,tl::enums::Message::Message(v) if !v.noforwards && v.ttl_period.is_none()),
                    crate::lang::t("Protected recording", "Запись защищена")
                );
                let media = m.media().context(crate::lang::t("No audio", "Нет аудио"))?;
                const MAX: usize = 32 * 1024 * 1024;
                ensure!(
                    media.size().is_some_and(|s| s <= MAX),
                    crate::lang::t(
                        "Playback supports recordings up to 32 MB",
                        "Плеер поддерживает записи до 32 МБ"
                    )
                );
                let mut stream = client.iter_download(&media);
                let mut data = Vec::new();
                while let Some(bytes) = stream.next().await? {
                    ensure!(
                        data.len() + bytes.len() <= MAX,
                        crate::lang::t("Recording too large", "Запись слишком большая")
                    );
                    data.extend_from_slice(&bytes);
                }
                ensure!(
                    media.size() == Some(data.len()),
                    crate::lang::t("Incomplete recording", "Неполная запись")
                );
                let track =
                    tokio::task::spawn_blocking(move || crate::gallery::track(data)).await??;
                Ok(Event::Audio(id, mid, track, title))
            }
            Request::Video(..)
            | Request::Global(..)
            | Request::Remember(..)
            | Request::Browse(..)
            | Request::Stickers(..)
            | Request::GiftMotion(..)
            | Request::Gifts(..)
            | Request::Download(..)
            | Request::Custom(_)
            | Request::ReactionIcon(..) => {
                unreachable!()
            }
            op @ (Request::Photo(id, mid) | Request::CopyPhoto(id, mid)) => {
                let copying = matches!(op, Request::CopyPhoto(..));
                let client = self.client()?;
                let msgs = client.get_messages_by_id(self.peer(id)?, &[mid]).await?;
                ensure!(
                    matches!(msgs.first().and_then(Option::as_ref).map(|m|&m.raw),Some(tl::enums::Message::Message(v)) if v.ttl_period.is_none()),
                    crate::lang::t("Photo unavailable", "Фото недоступно")
                );
                if copying {
                    ensure!(
                        matches!(msgs.first().and_then(Option::as_ref).map(|m|&m.raw),Some(tl::enums::Message::Message(v)) if !v.noforwards && v.ttl_period.is_none()),
                        crate::lang::t(
                            "This protected photo cannot be copied",
                            "Копирование защищённого фото недоступно"
                        )
                    );
                }
                let photo = msgs
                    .first()
                    .and_then(Option::as_ref)
                    .and_then(Message::media)
                    .filter(is_image)
                    .context(crate::lang::t("Photo unavailable", "Фото недоступно"))?;
                let mut stream = client.iter_download(&photo);
                let mut bytes = Vec::new();
                while let Some(chunk) = stream.next().await? {
                    ensure!(
                        bytes.len() + chunk.len() <= 12 * 1024 * 1024,
                        crate::lang::t("Photo exceeds 12 MB", "Фото больше 12 МБ")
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
                let img = {
                    let decoded = reader.decode()?;
                    if copying {
                        return Ok(Event::Clipboard(decoded.into_rgba8()));
                    }
                    if decoded.width().max(decoded.height()) > 3072 {
                        decoded.thumbnail(3072, 3072)
                    } else {
                        decoded
                    }
                }
                .into_rgba8();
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

fn is_image(media: &Media) -> bool {
    matches!(media, Media::Photo(p) if p.ttl_seconds().is_none())
        || matches!(media,Media::Document(d) if d.raw.ttl_seconds.is_none() && matches!(d.mime_type(),Some("image/png"|"image/jpeg"|"image/webp")))
}
async fn preview(client: Client, peer: PeerRef, mid: i32) -> Result<egui::ColorImage> {
    let rows = client.get_messages_by_id(peer, &[mid]).await?;
    let m = rows
        .first()
        .and_then(Option::as_ref)
        .context(crate::lang::t("Message missing", "Нет сообщения"))?;
    ensure!(
        matches!(&m.raw,tl::enums::Message::Message(raw) if raw.ttl_period.is_none()),
        "TTL"
    );
    let sizes = match m.media().filter(|v| {
        is_image(v)
            || crate::cinema::info(v).is_some()
                && matches!(&m.raw,tl::enums::Message::Message(raw) if !raw.noforwards)
    }) {
        Some(Media::Photo(p)) if !p.is_spoiler() && p.ttl_seconds().is_none() => p.thumbs(),
        Some(Media::Document(d)) if !d.is_spoiler() && d.raw.ttl_seconds.is_none() => d.thumbs(),
        _ => bail!(crate::lang::t("Hidden photo", "Скрытое фото")),
    };
    thumbnail(client, sizes).await
}
async fn thumbnail(
    client: Client,
    sizes: Vec<grammers_client::media::PhotoSize>,
) -> Result<egui::ColorImage> {
    sized_preview(client, sizes, false).await
}
pub async fn sized_preview(
    client: Client,
    sizes: Vec<grammers_client::media::PhotoSize>,
    large: bool,
) -> Result<egui::ColorImage> {
    let limit = if large { 4 * 1024 * 1024 } else { 384 * 1024 };
    let thumb = sizes
        .iter()
        .filter(|s| (1..=limit).contains(&s.size()))
        .min_by_key(|s| s.size().abs_diff(if large { limit } else { 64000 }))
        .context(crate::lang::t("No thumbnail", "Нет миниатюры"))?;
    let mut download = client.iter_download(thumb);
    let mut data = Vec::new();
    while let Some(chunk) = download.next().await? {
        ensure!(
            data.len() + chunk.len() <= limit,
            crate::lang::t("Size", "Размер")
        );
        data.extend(chunk);
        if data.len() >= thumb.size() {
            break;
        }
    }
    tokio::task::spawn_blocking(move || {
        let mut reader =
            image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 << 20);
        reader.limits(limits);
        let img = reader
            .decode()?
            .thumbnail(
                if large { 1440 } else { 600 },
                if large { 1920 } else { 520 },
            )
            .into_rgba8();
        Ok(egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        ))
    })
    .await?
}
async fn avatar_image(client: &Client, peer: Peer) -> Result<egui::ColorImage> {
    let photo = peer
        .photo(false)
        .await?
        .context(crate::lang::t("No avatar", "Нет аватара"))?;
    let mut download = client.iter_download(&photo);
    let mut bytes = Vec::new();
    while let Some(chunk) = download.next().await? {
        ensure!(
            bytes.len() + chunk.len() <= 1024 * 1024,
            crate::lang::t("Avatar too large", "Аватар слишком большой")
        );
        bytes.extend(chunk);
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    reader.limits(limits);
    let image = reader
        .decode()?
        .resize_to_fill(112, 112, image::imageops::FilterType::Triangle)
        .into_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [112, 112],
        image.as_raw(),
    ))
}
fn login_update(update: &UpdatesLike) -> bool {
    use tl::enums::{Update::LoginToken, Updates};
    match update {
        UpdatesLike::Updates(Updates::UpdateShort(u)) => matches!(u.update, LoginToken),
        UpdatesLike::Updates(Updates::Updates(u)) => {
            u.updates.iter().any(|e| matches!(e, LoginToken))
        }
        UpdatesLike::Updates(Updates::Combined(u)) => {
            u.updates.iter().any(|e| matches!(e, LoginToken))
        }
        _ => false,
    }
}
#[test]
fn recognizes_qr_confirmation() {
    assert!(login_update(&UpdatesLike::Updates(
        tl::enums::Updates::UpdateShort(tl::types::UpdateShort {
            update: tl::enums::Update::LoginToken,
            date: 0
        })
    )));
    assert!(!login_update(&UpdatesLike::Updates(
        tl::enums::Updates::TooLong
    )));
}
fn reaction_summary(counts: &[tl::enums::ReactionCount]) -> String {
    use tl::enums::{Reaction, ReactionCount::Count};
    counts
        .iter()
        .filter_map(|Count(c)| {
            if c.count <= 0 {
                return None;
            }
            let icon = match &c.reaction {
                Reaction::Empty => return None,
                Reaction::Emoji(e) => e.emoticon.as_str(),
                Reaction::CustomEmoji(_) => "✦",
                Reaction::Paid => "★",
            };
            Some(format!("{icon}  {}", c.count))
        })
        .collect::<Vec<_>>()
        .join("     ")
}
#[test]
fn reaction_counts() {
    use tl::enums::{Reaction, ReactionCount::Count};
    let row = |reaction, count| {
        Count(tl::types::ReactionCount {
            chosen_order: None,
            reaction,
            count,
        })
    };
    let counts = [
        row(Reaction::Empty, 1),
        row(
            Reaction::Emoji(tl::types::ReactionEmoji {
                emoticon: "❤".into(),
            }),
            3,
        ),
        row(Reaction::Paid, 0),
    ];
    assert_eq!(reaction_summary(&counts), "❤  3");
}
fn call_text(c: &tl::types::MessageActionPhoneCall, own: bool) -> String {
    use tl::enums::PhoneCallDiscardReason as End;
    let status = match (&c.reason, own) {
        (Some(End::Missed), true) => crate::lang::t("No answer", "Без ответа"),
        (Some(End::Missed), false) => crate::lang::t("Missed", "Пропущенный"),
        (Some(End::Busy), true) => crate::lang::t("Busy", "Занято"),
        (Some(End::Busy), false) => crate::lang::t("Declined", "Отклонён"),
        (Some(End::Disconnect), _) => crate::lang::t("Disconnected", "Соединение прервано"),
        (_, true) => crate::lang::t("Outgoing", "Исходящий"),
        (_, false) => crate::lang::t("Incoming", "Входящий"),
    };
    let kind = if c.video {
        crate::lang::t("Video call", "Видеозвонок")
    } else {
        crate::lang::t("Call", "Звонок")
    };
    let duration = c
        .duration
        .filter(|s| *s > 0)
        .map(|s| format!(" · {}:{:02}", s / 60, s % 60))
        .unwrap_or_default();
    format!("{kind} · {status}{duration}")
}
#[test]
fn call_history() {
    let mut c = tl::types::MessageActionPhoneCall {
        call_id: 1,
        video: false,
        reason: None,
        duration: Some(65),
    };
    assert_eq!(call_text(&c, true), "Звонок · Исходящий · 1:05");
    c.duration = None;
    c.reason = Some(tl::enums::PhoneCallDiscardReason::Missed);
    assert_eq!(call_text(&c, false), "Звонок · Пропущенный");
}
pub(crate) fn bubble(m: &Message) -> Bubble {
    let date = DateTime::from_timestamp(m.date().as_second(), 0)
        .unwrap_or_default()
        .with_timezone(&Local);
    let gift = crate::gifts::Gift::service(&m.raw);
    let poll = crate::polls::parse(m);
    let text = if let Some(p) = &poll {
        p.question.clone()
    } else if let Some(g) = &gift {
        g.caption()
    } else if let tl::enums::Message::Service(s) = &m.raw
        && let tl::enums::MessageAction::PhoneCall(c) = &s.action
    {
        call_text(c, m.outgoing())
    } else if !m.text().is_empty() {
        m.text().to_owned()
    } else {
        match m.media() {
            Some(Media::Photo(_)) => crate::lang::t("Photo", "Фотография"),
            Some(Media::Sticker(_)) => crate::lang::t("Sticker", "Стикер"),
            Some(Media::Document(_)) => crate::lang::t("File", "Файл"),
            Some(Media::Poll(_)) => crate::lang::t("Poll", "Опрос"),
            Some(_) => crate::lang::t("Attachment", "Вложение"),
            None => crate::lang::t("Service message", "Служебное сообщение"),
        }
        .into()
    };
    Bubble {
        poll,
        entities: crate::links::entities(m),
        meta: crate::details::Info::parse(m),
        sticker: m.media().and_then(crate::stickers::Card::from_media),
        audio: crate::audio::parse(m),
        selectable: matches!(&m.raw,tl::enums::Message::Message(raw) if !raw.noforwards&&raw.ttl_period.is_none()&&!matches!(raw.media.as_ref(),Some(tl::enums::MessageMedia::Photo(p)) if p.ttl_seconds.is_some())&&!matches!(raw.media.as_ref(),Some(tl::enums::MessageMedia::Document(d)) if d.ttl_seconds.is_some())),
        clip: if matches!(&m.raw,tl::enums::Message::Message(raw) if !raw.noforwards&&raw.ttl_period.is_none())
        {
            m.media().as_ref().and_then(crate::cinema::info)
        } else {
            None
        },
        gift,
        album: match &m.raw {
            tl::enums::Message::Message(v) => v.grouped_id,
            _ => None,
        },
        bytes: match m.media() {
            Some(Media::Document(d)) => d.size(),
            _ => None,
        },
        filename: if let Some(Media::Document(d)) = m.media() {
            Some(
                d.name()
                    .unwrap_or(crate::lang::t("Attachment", "Вложение"))
                    .to_owned(),
            )
        } else {
            None
        },
        seconds: date.format("%S").to_string(),
        pinned: m.pinned(),
        reactions: match &m.raw {
            tl::enums::Message::Message(raw) => raw
                .reactions
                .as_ref()
                .map(|tl::enums::MessageReactions::Reactions(r)| reaction_summary(&r.results))
                .unwrap_or_default(),
            _ => String::new(),
        },
        retainable: matches!(&m.raw,tl::enums::Message::Message(raw)
            if !raw.noforwards && raw.ttl_period.is_none() && raw.media.is_none() && !raw.message.is_empty()),
        deleted: false,
        id: m.id(),
        sender: m.sender().and_then(Peer::name).unwrap_or_default().into(),
        own: m.outgoing(),
        text,
        time: date.format("%H:%M").to_string(),
        day: date.format("%d.%m.%Y").to_string(),
        photo: m.media().as_ref().is_some_and(is_image),
        concealed: crate::outbox::concealed(m.media().as_ref()),
        edited: m.edit_date().is_some(),
        reply: m.reply_to_message_id(),
    }
}

#[cfg(test)]
mod login_tests {
    use super::*;
    #[test]
    fn config_validation() {
        let hash = "a".repeat(32);
        assert!(parse_app("0", &hash).is_err());
        assert!(parse_app("1", "").is_err());
        assert!(parse_app("1", &"z".repeat(32)).is_err());
        assert!(parse_app(" 1 ", &hash).is_ok());
    }
    #[tokio::test(flavor = "current_thread")]
    #[ignore = "requires explicit Telegram test configuration"]
    async fn qr_handshake() {
        app_credentials().expect("Telegram application configuration required");
        let mut w = Worker::default();
        let ghost = AtomicBool::new(true);
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            w.handle(Request::Qr, &ghost),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            matches!(response,Event::Qr(_,expires) if i64::from(expires)>Local::now().timestamp())
        );
        assert!(matches!(
            w.handle(Request::CancelQr, &ghost).await,
            Ok(Event::Login)
        ));
        assert!(w.qr.is_none());
    }
}
