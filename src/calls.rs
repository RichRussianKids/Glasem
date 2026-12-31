mod audio;
mod group;
mod media;
mod panel;
pub(crate) mod video;

use crate::network::Event;
use anyhow::{Context, Result, bail, ensure};
use crangram_voip::protocol::{
    CallAction, CallMedia, DhParams, VOIP_MAX_LAYER, VOIP_MIN_LAYER, VoipCallSession,
};
use e::{PhoneCall as Call, PhoneCallDiscardReason as End};
use grammers_client::{
    Client,
    tl::{self, enums as e, functions::phone},
};
use grammers_session::types::PeerRef;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use zeroize::Zeroizing;

pub enum Command {
    Join(i64, e::InputGroupCall),
    Start(i64, PeerRef, bool),
    Camera(i64, bool),
    Accept(i64),
    Mute(i64, bool),
    End(i64),
    Update(Box<Call>),
    Signal(i64, Vec<u8>),
    Incoming(bool),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Incoming,
    Dialing,
    Ringing,
    Connecting,
    Talking,
}
#[derive(Clone)]
pub struct View {
    screen: Option<video::Screen>,
    peer: i64,
    pub(crate) id: i64,
    phase: Phase,
    muted: bool,
    started: Option<Instant>,
    emoji: String,
}
struct Active {
    group: Option<group::Group>,
    view: View,
    hash: i64,
    since: Instant,
    offer: Option<Vec<u8>>,
    outgoing: bool,
    session: Option<VoipCallSession>,
    early: Vec<Vec<u8>>,
    media: Option<media::Media>,
}
fn handle(id: i64, access_hash: i64) -> e::InputPhoneCall {
    tl::types::InputPhoneCall { id, access_hash }.into()
}
fn protocol() -> e::PhoneCallProtocol {
    tl::types::PhoneCallProtocol {
        udp_p2p: true,
        udp_reflector: true,
        min_layer: VOIP_MIN_LAYER,
        max_layer: VOIP_MAX_LAYER,
        library_versions: vec!["9.0.0".into(), "8.0.0".into()],
    }
    .into()
}
fn supports(p: &e::PhoneCallProtocol) -> bool {
    let e::PhoneCallProtocol::Protocol(p) = p;
    p.library_versions
        .iter()
        .any(|v| matches!(v.as_str(), "8.0.0" | "9.0.0"))
}
async fn params(client: &Client) -> Result<(tl::types::messages::DhConfig, Zeroizing<[u8; 256]>)> {
    let e::messages::DhConfig::Config(dh) = client
        .invoke(&tl::functions::messages::GetDhConfig {
            version: 0,
            random_length: 256,
        })
        .await?
    else {
        bail!(crate::lang::t(
            "Missing call settings",
            "Нет настроек звонков"
        ))
    };
    ensure!(
        dh.random.len() == 256 && dh.p.len() == 256 && dh.g > 0,
        crate::lang::t("Invalid call parameters", "Неверные параметры звонка")
    );
    let mut secret = Zeroizing::new([0u8; 256]);
    getrandom::fill(&mut secret[..])
        .map_err(|_| anyhow::anyhow!(crate::lang::t("Windows RNG error", "Ошибка Windows RNG")))?;
    for (a, b) in secret.iter_mut().zip(&dh.random) {
        *a ^= *b;
    }
    Ok((dh, secret))
}

impl Active {
    fn new(peer: i64, id: i64, hash: i64, offer: Option<Vec<u8>>, video: bool) -> Self {
        let outgoing = offer.is_none();
        let phase = if outgoing {
            Phase::Dialing
        } else {
            Phase::Incoming
        };
        Self {
            view: View {
                screen: video.then(video::Screen::default),
                peer,
                id,
                phase,
                muted: false,
                started: None,
                emoji: String::new(),
            },
            hash,
            since: Instant::now(),
            offer,
            outgoing,
            group: None,
            session: None,
            early: vec![],
            media: None,
        }
    }
    fn peer(&self) -> e::InputPhoneCall {
        handle(self.view.id, self.hash)
    }
    async fn start(&mut self, client: &Client, peer: PeerRef) -> Result<()> {
        let (dh, secret) = params(client).await?;
        let (session, action) = VoipCallSession::new_outgoing(
            self.view.peer,
            getrandom::u32().map_err(|_| {
                anyhow::anyhow!(crate::lang::t("Windows RNG error", "Ошибка Windows RNG"))
            })? as i32,
            DhParams {
                p: &dh.p,
                g: dh.g as u32,
            },
            &secret,
            if self.view.screen.is_some() {
                CallMedia::Video
            } else {
                CallMedia::Audio
            },
        )?;
        let CallAction::RequestCall {
            g_a_hash,
            random_id,
            ..
        } = action
        else {
            bail!(crate::lang::t(
                "Could not create call",
                "Не удалось создать вызов"
            ))
        };
        let e::phone::PhoneCall::Call(res) = client
            .invoke(&phone::RequestCall {
                user_id: (&peer).into(),
                video: self.view.screen.is_some(),
                protocol: protocol(),
                g_a_hash: g_a_hash.to_vec(),
                random_id,
            })
            .await?;
        let Call::Waiting(w) = res.phone_call else {
            bail!(crate::lang::t("Call unavailable", "Звонок недоступен"))
        };
        self.view.id = w.id;
        self.hash = w.access_hash;
        self.session = Some(session);
        self.update(client, Call::Waiting(w)).await
    }
    async fn accept(&mut self, client: &Client) -> Result<()> {
        let hash = self
            .offer
            .take()
            .context(crate::lang::t("Call already ended", "Вызов уже завершён"))?
            .try_into()
            .ok()
            .context(crate::lang::t("Invitation failed", "Ошибка приглашения"))?;
        let (dh, secret) = params(client).await?;
        let (mut session, _) = VoipCallSession::new_incoming(
            self.view.id,
            self.hash,
            self.view.peer,
            DhParams {
                p: &dh.p,
                g: dh.g as u32,
            },
            hash,
            &secret,
            if self.view.screen.is_some() {
                CallMedia::Video
            } else {
                CallMedia::Audio
            },
        )?;
        let CallAction::AcceptCall { g_b, .. } = session.accept()? else {
            bail!(crate::lang::t("Call unavailable", "Вызов недоступен"))
        };
        let e::phone::PhoneCall::Call(res) = client
            .invoke(&phone::AcceptCall {
                peer: self.peer(),
                g_b,
                protocol: protocol(),
            })
            .await?;
        self.session = Some(session);
        self.update(client, res.phone_call).await
    }
    async fn update(&mut self, client: &Client, mut call: Call) -> Result<()> {
        if call.id() != self.view.id {
            return Ok(());
        }
        if let Call::Accepted(ref accepted) = call
            && self.outgoing
            && self.media.is_none()
        {
            ensure!(
                accepted.participant_id == self.view.peer && supports(&accepted.protocol),
                crate::lang::t(
                    "Unsupported call version",
                    "Версия звонка не поддерживается"
                )
            );
            self.view.phase = Phase::Connecting;
            let session = self
                .session
                .as_mut()
                .context(crate::lang::t("No session", "Нет сеанса"))?;
            let CallAction::ConfirmCall {
                g_a,
                key_fingerprint,
                ..
            } = session.on_call_accepted(
                &accepted.g_b,
                accepted.id,
                accepted.access_hash,
                vec![],
            )?
            else {
                bail!(crate::lang::t(
                    "Call not confirmed",
                    "Нет подтверждения вызова"
                ))
            };
            let e::phone::PhoneCall::Call(res) = client
                .invoke(&phone::ConfirmCall {
                    peer: self.peer(),
                    g_a,
                    key_fingerprint,
                    protocol: protocol(),
                })
                .await?;
            call = res.phone_call;
        }
        match call {
            Call::Waiting(w) if self.outgoing && self.media.is_none() => {
                ensure!(
                    w.participant_id == self.view.peer,
                    crate::lang::t("Invalid recipient", "Неверный адресат")
                );
                if let Some(s) = &mut self.session {
                    s.set_call_handle(w.id, w.access_hash);
                }
                if w.receive_date.is_some() {
                    self.view.phase = Phase::Ringing;
                }
            }
            Call::Call(pc) if self.media.is_none() => {
                ensure!(
                    pc.id == self.view.id
                        && pc.video == self.view.screen.is_some()
                        && supports(&pc.protocol),
                    crate::lang::t("Incompatible call version", "Несовместимая версия звонка")
                );
                ensure!(
                    (if self.outgoing {
                        pc.participant_id
                    } else {
                        pc.admin_id
                    }) == self.view.peer,
                    crate::lang::t("Invalid peer", "Неверный собеседник")
                );
                let session = self.session.as_mut().context(crate::lang::t(
                    "Answered on another device",
                    "Звонок принят на другом устройстве",
                ))?;
                if !self.outgoing {
                    session.on_call_confirmed(&pc.g_a_or_b, pc.key_fingerprint, vec![])?;
                }
                let key = session
                    .shared_key()
                    .copied()
                    .context(crate::lang::t("Missing call key", "Нет ключа звонка"))?;
                self.view.emoji = session
                    .metrics(0)
                    .emojis
                    .map(|v| v.join("  "))
                    .unwrap_or_default();
                let mut media = media::Media::new(
                    client.clone(),
                    pc,
                    key,
                    self.outgoing,
                    self.view.muted,
                    self.view.screen.as_ref(),
                )?;
                for data in self.early.drain(..) {
                    media.receive(&data)?;
                }
                self.media = Some(media);
                self.since = Instant::now();
                self.view.phase = Phase::Connecting;
            }
            Call::Discarded(_) | Call::Empty(_) => {
                bail!(crate::lang::t("Call ended", "Вызов завершён"))
            }
            _ => {}
        }
        Ok(())
    }
    fn pump(&mut self) -> Result<bool> {
        if let Some(media) = &mut self.media {
            let online = media.pump()?;
            if media.failed
                && let Some(s) = &mut self.view.screen
                && !s.failed
            {
                s.failed = true;
                s.camera = false;
                return Ok(true);
            }
            if online && self.view.phase != Phase::Talking {
                self.view.started.get_or_insert_with(Instant::now);
                self.view.phase = Phase::Talking;
                return Ok(true);
            }
            if !online && self.view.phase == Phase::Talking {
                self.view.phase = Phase::Connecting;
                self.since = Instant::now();
                return Ok(true);
            }
        }
        ensure!(
            self.view.phase == Phase::Talking || self.since.elapsed().as_secs() < 55,
            crate::lang::t("No answer", "Нет ответа")
        );
        Ok(false)
    }
    fn discard(&self, client: Client, reason: End) {
        if self.view.id == 0 || self.view.peer < 0 {
            return;
        }
        let peer = self.peer();
        let video = self.view.screen.is_some();
        let duration = self
            .view
            .started
            .map_or(0, |t| t.elapsed().as_secs() as i32);
        tokio::spawn(async move {
            let _ = client
                .invoke(&phone::DiscardCall {
                    video,
                    peer,
                    duration,
                    reason,
                    connection_id: 0,
                })
                .await;
        });
    }
}
struct Controller {
    client: Client,
    active: Option<Active>,
    incoming: bool,
    events: std::sync::mpsc::Sender<Event>,
    ctx: eframe::egui::Context,
}
impl Controller {
    fn emit(&self, message: &str) {
        let _ = self.events.send(Event::Voice(
            self.active.as_ref().map(|a| a.view.clone()),
            message.into(),
        ));
        self.ctx.request_repaint();
    }
    fn finish(&mut self, reason: Option<End>, message: &str) {
        if let Some(a) = self.active.take()
            && let Some(reason) = reason
        {
            a.discard(self.client.clone(), reason);
        }
        self.emit(message);
    }
    async fn command(&mut self, cmd: Command) -> Result<()> {
        match cmd {
            Command::Join(peer, call) if peer < 0 && self.active.is_none() => {
                let e::InputGroupCall::Call(ref room) = call else {
                    bail!(crate::lang::t("No meeting ID", "Нет ID встречи"))
                };
                let mut a = Active::new(peer, room.id, 0, None, false);
                a.view.phase = Phase::Connecting;
                a.view.muted = true;
                self.active = Some(a);
                self.emit("");
                let group = group::Group::join(self.client.clone(), call).await?;
                let active = self.active.as_mut().unwrap();
                active.group = Some(group);
                active.view.phase = Phase::Talking;
                active.view.started = Some(Instant::now());
            }
            Command::Incoming(enabled) => {
                self.incoming = enabled;
                return Ok(());
            }
            Command::Start(id, peer, video)
                if self.active.is_none() && id > 0 && peer.id.bare_id() == Some(id) =>
            {
                self.active = Some(Active::new(id, 0, 0, None, video));
                self.emit("");
                self.active
                    .as_mut()
                    .unwrap()
                    .start(&self.client, peer)
                    .await?;
            }
            Command::Update(call) => {
                if let Call::Requested(r) = *call {
                    if !self.incoming
                        || self.active.is_some()
                        || !supports(&r.protocol)
                        || r.g_a_hash.len() != 32
                        || !(-5..=45)
                            .contains(&(chrono::Utc::now().timestamp() - i64::from(r.date)))
                    {
                        return Ok(());
                    }
                    let active =
                        Active::new(r.admin_id, r.id, r.access_hash, Some(r.g_a_hash), r.video);
                    let peer = active.peer();
                    self.active = Some(active);
                    let client = self.client.clone();
                    tokio::spawn(async move {
                        let _ = client.invoke(&phone::ReceivedCall { peer }).await;
                    });
                } else if let Some(a) = &mut self.active
                    && call.id() == a.view.id
                {
                    if let Call::Discarded(d) = *call {
                        self.finish(
                            None,
                            match d.reason {
                                Some(End::Busy) => crate::lang::t("Busy", "Занято"),
                                Some(End::Missed) => crate::lang::t("No answer", "Нет ответа"),
                                _ => crate::lang::t("Call ended", "Звонок завершён"),
                            },
                        );
                        return Ok(());
                    }
                    if a.view.phase == Phase::Incoming
                        && matches!(*call, Call::Call(_) | Call::Accepted(_))
                    {
                        self.finish(
                            None,
                            crate::lang::t(
                                "Answered on another device",
                                "Звонок принят на другом устройстве",
                            ),
                        );
                        return Ok(());
                    }
                    a.update(&self.client, *call).await?;
                } else {
                    return Ok(());
                }
            }
            Command::Start(..) => return Ok(()),
            other => {
                let Some(a) = &mut self.active else {
                    return Ok(());
                };
                match other {
                    Command::Signal(id, data) if id == a.view.id && data.len() <= 16384 => {
                        if let Some(media) = &mut a.media {
                            media.receive(&data)?;
                        } else if a.early.len() < 64 {
                            a.early.push(data);
                        }
                        return Ok(());
                    }
                    Command::Camera(id, on)
                        if id == a.view.id && a.view.phase == Phase::Talking =>
                    {
                        if let (Some(m), Some(screen)) = (&mut a.media, &mut a.view.screen) {
                            m.camera(on);
                            screen.camera = on;
                            screen.failed = false;
                        }
                    }
                    Command::Accept(id) if a.view.id == id && a.view.phase == Phase::Incoming => {
                        a.view.phase = Phase::Connecting;
                        a.since = Instant::now();
                        self.emit("");
                        self.active.as_mut().unwrap().accept(&self.client).await?;
                    }
                    Command::End(id) if id == a.view.id || (id == 0 && a.outgoing) => {
                        let reason = if a.view.phase == Phase::Incoming {
                            End::Busy
                        } else {
                            End::Hangup
                        };
                        self.finish(
                            Some(reason),
                            crate::lang::t("Call ended", "Звонок завершён"),
                        );
                        return Ok(());
                    }
                    Command::Mute(id, off) if id == a.view.id => {
                        if let Some(group) = &mut a.group {
                            group.mute(off).await?;
                        }
                        a.view.muted = off;
                        if let Some(media) = &mut a.media {
                            media.mute(off);
                        }
                    }
                    _ => return Ok(()),
                }
            }
        }
        self.emit("");
        Ok(())
    }
}
pub type Control = UnboundedSender<Command>;
pub async fn run(
    client: Client,
    events: std::sync::mpsc::Sender<Event>,
    ctx: eframe::egui::Context,
    mut rx: UnboundedReceiver<Command>,
) {
    let mut actor = Controller {
        client,
        events,
        ctx,
        active: None,
        incoming: false,
    };
    let mut timer = tokio::time::interval(Duration::from_millis(8));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let result = tokio::select! {
            cmd=rx.recv()=>{
                let Some(cmd)=cmd else{break};
                tokio::time::timeout(Duration::from_secs(16),actor.command(cmd)).await.unwrap_or_else(|_|Err(anyhow::anyhow!(crate::lang::t("Telegram did not respond","Telegram не ответил"))))
            }
            _=timer.tick(),if actor.active.is_some()=>{
                let a=actor.active.as_mut().unwrap();
                let progress=if let Some(group)=&mut a.group{
                    tokio::time::timeout(Duration::from_secs(6),group.pump()).await.unwrap_or_else(|_| Err(anyhow::anyhow!(crate::lang::t("Group connection lost","Потеряно соединение с группой")))).map(|muted|{
                        let changed=a.view.muted!=muted;a.view.muted=muted;changed
                    })
                }else{a.pump()};
                match progress{
                    Ok(true)=>{actor.emit("");Ok(())}
                    Ok(false)=>Ok(()),
                    Err(err)=>Err(err)
                }
            }
        };
        if let Err(e) = result {
            actor.finish(
                Some(End::Disconnect),
                &crate::localized!(
                    "Could not resume call. {e}",
                    "Не удалось продолжить звонок. {e}"
                ),
            );
        }
    }
}

#[cfg(any(test, feature = "preview"))]
pub fn preview(peer: i64, incoming: bool) -> View {
    View {
        peer,
        id: 42,
        screen: None,
        phase: if incoming {
            Phase::Incoming
        } else {
            Phase::Talking
        },
        muted: false,
        started: (!incoming).then(Instant::now),
        emoji: if incoming {
            String::new()
        } else {
            "🍎  🐈  🌍  🌙".into()
        },
    }
}

#[test]
fn supported_versions_only() {
    assert!(supports(&protocol()));
    let e::PhoneCallProtocol::Protocol(mut other) = protocol();
    other.library_versions = vec!["2.4.4".into()];
    assert!(!supports(&other.into()));
}

#[test]
fn call_state_does_not_finish_pending_chat_fetch() {
    let mut app = crate::test_app();
    app.demo();
    let ctx = eframe::egui::Context::default();
    let (events, rx) = std::sync::mpsc::channel();
    app.link.rx = rx;
    let (tx, mut commands) = tokio::sync::mpsc::unbounded_channel();
    app.pending = Some(crate::Request::History(1, 0, false));
    events.send(Event::VoiceReady(tx)).unwrap();
    events
        .send(Event::Voice(Some(preview(1, false)), String::new()))
        .unwrap();
    app.update_network(&ctx);
    assert!(app.account.call.is_some());
    assert!(matches!(commands.try_recv(), Ok(Command::Incoming(false))));
    events.send(Event::Voice(None, String::new())).unwrap();
    app.update_network(&ctx);
    assert!(app.account.call.is_none());
    assert!(matches!(
        app.pending,
        Some(crate::Request::History(1, 0, false))
    ));
}
