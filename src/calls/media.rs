use super::{audio::Audio, *};
use crangram_voip::tgcalls::{TgCallsConfig, TgCallsOutput, TgCallsSession, WebRtcIceServer};
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use tokio::sync::mpsc::{Sender, channel};

// Never probe local network services on the strength of a candidate supplied by a peer.
fn public(addr: SocketAddr) -> bool {
    let SocketAddr::V4(v) = addr else {
        return false;
    };
    let ip = v.ip();
    let [a, b, c, _] = ip.octets();
    v.port() != 0
        && !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && a != 0
        && a < 224
        && !matches!(
            (a, b, c),
            (100, 64..=127, _) | (192, 0, 0) | (192, 88, 99) | (198, 18..=19, _)
        )
}
fn config(
    call_key: [u8; 256],
    is_outgoing: bool,
    ice_servers: Vec<WebRtcIceServer>,
) -> Result<TgCallsConfig> {
    let mut entropy = [0; 32];
    getrandom::fill(&mut entropy).map_err(|_| {
        anyhow::anyhow!(crate::lang::t(
            "System entropy unavailable",
            "Нет системной энтропии"
        ))
    })?;
    Ok(TgCallsConfig {
        call_key,
        is_outgoing,
        entropy,
        ice_servers,
        video_enabled: false,
        rx_video_codecs: vec![],
        now_unix_secs: chrono::Utc::now().timestamp() as u64,
        now_ms: 0,
    })
}
pub(super) struct Media {
    pub failed: bool,
    video: Option<video::Video>,
    socket: UdpSocket,
    local: SocketAddr,
    tg: TgCallsSession,
    audio: Option<Audio>,
    signal: Sender<Vec<u8>>,
    sender: tokio::task::JoinHandle<()>,
    epoch: Instant,
    last_rx: Instant,
    muted: bool,
}
impl Drop for Media {
    fn drop(&mut self) {
        self.sender.abort();
    }
}
impl Media {
    pub fn new(
        client: Client,
        pc: tl::types::PhoneCall,
        key: [u8; 256],
        outgoing: bool,
        muted: bool,
        screen: Option<&video::Screen>,
    ) -> Result<Self> {
        // This engine advertises its mapped address even with TURN. Fail closed when Telegram forbids P2P.
        ensure!(
            pc.p2p_allowed,
            crate::lang::t(
                "Telegram blocked direct connections. Relay-only calls are not supported yet.",
                "Telegram запретил прямое соединение. Звонки только через ретранслятор пока недоступны."
            )
        );
        let peer = handle(pc.id, pc.access_hash);
        let servers: Vec<_> = pc
            .connections
            .into_iter()
            .filter_map(|c| {
                let e::PhoneConnection::Webrtc(c) = c else {
                    return None;
                };
                let addr = SocketAddr::new(c.ip.parse().ok()?, c.port.try_into().ok()?);
                public(addr).then_some(WebRtcIceServer {
                    addr,
                    username: Some(c.username),
                    password: Some(c.password),
                    is_stun: c.stun,
                    is_turn: c.turn,
                })
            })
            .collect();
        ensure!(
            !servers.is_empty(),
            crate::lang::t(
                "No compatible Telegram WebRTC servers",
                "Нет совместимых серверов Telegram WebRTC"
            )
        );
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.set_nonblocking(true)?;
        let local = socket.local_addr()?;
        let mut cfg = config(key, outgoing, servers)?;
        if screen.is_some() {
            cfg.video_enabled = true;
            cfg.rx_video_codecs
                .push(crangram_voip::tgcalls::VideoRxCodec::H264);
        }
        let mut tg = TgCallsSession::new(cfg)?;
        tg.set_local_video_active(false);
        tg.add_local_candidate(local);
        tg.start_initial_setup(0);
        tg.set_muted(muted);
        let (signal, mut rx) = channel(96);
        let sender = tokio::spawn(async move {
            while let Some(data) = rx.recv().await {
                let rpc = phone::SendSignalingData {
                    peer: peer.clone(),
                    data,
                };
                if !matches!(
                    tokio::time::timeout(Duration::from_secs(8), client.invoke(&rpc)).await,
                    Ok(Ok(true))
                ) {
                    break;
                }
            }
        });
        Ok(Self {
            failed: false,
            video: screen.map(video::Video::new),
            tg,
            socket,
            local,
            signal,
            sender,
            epoch: Instant::now(),
            last_rx: Instant::now(),
            muted,
            audio: None,
        })
    }
    pub fn receive(&mut self, data: &[u8]) -> Result<()> {
        self.tg
            .handle_signaling(data, self.epoch.elapsed().as_millis() as u64)?;
        Ok(())
    }
    pub fn camera(&mut self, on: bool) {
        if let Some(v) = &mut self.video {
            self.failed = false;
            v.toggle(on);
            self.tg.set_local_video_active(on);
        }
    }
    pub fn mute(&mut self, mute: bool) {
        if let Some(io) = &self.audio {
            io.mute(mute);
        }
        self.tg.set_muted(mute);
        self.muted = mute;
    }
    pub fn pump(&mut self) -> Result<bool> {
        let now = self.epoch.elapsed().as_millis() as u64;
        let mut buf = [0; 8192];
        for _ in 0..64 {
            match self.socket.recv_from(&mut buf) {
                Ok((size, addr)) if public(addr) => {
                    if self
                        .tg
                        .handle_udp(addr, self.local, &buf[..size], now)
                        .is_ok()
                    {
                        self.last_rx = Instant::now();
                    }
                }
                Ok(_) => continue,
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::ConnectionReset => continue,
                Err(err) => return Err(err.into()),
            }
        }
        self.tg.tick(now);
        if self
            .tg
            .drain_events()
            .iter()
            .any(|e| matches!(e, TgCallsOutput::Disconnected(_)))
        {
            bail!(crate::lang::t("Call interrupted", "Звонок прерван"))
        }
        ensure!(
            !self.signal.is_closed(),
            crate::lang::t("Telegram connection error", "Ошибка связи с Telegram")
        );
        ensure!(
            self.last_rx.elapsed().as_secs() < 30,
            crate::lang::t("No response from peer", "Нет ответа от собеседника")
        );
        let connected = self.tg.is_connected();
        if connected {
            if let Some(v) = &mut self.video
                && !v.pump(&mut self.tg, now)?
            {
                self.failed = true;
            }
            if self.audio.is_none() {
                self.audio = Some(Audio::open(self.muted)?);
            }
            if let Some(audio) = &mut self.audio {
                audio.pump(&mut self.tg, now)?;
            }
        } else {
            self.audio = None;
        }
        for data in self.tg.drain_signaling() {
            self.signal.try_send(data).map_err(|_| {
                anyhow::anyhow!(crate::lang::t(
                    "Connection overloaded",
                    "Канал связи перегружен"
                ))
            })?;
        }
        for (addr, bytes) in self.tg.drain_udp() {
            if public(addr) {
                let _ = self.socket.send_to(&bytes, addr);
            }
        }
        Ok(connected)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_public_udp() {
        for dest in [
            "127.0.0.1:80",
            "169.254.169.254:80",
            "192.168.1.1:80",
            "[::1]:80",
            "10.0.0.1:9000",
            "100.64.0.1:9000",
        ] {
            assert!(!public(dest.parse().unwrap()));
        }
        assert!(public("149.154.167.50:443".parse().unwrap()));
    }
    #[test]
    fn two_rust_peers_carry_voice_without_hardware() -> Result<()> {
        use crangram_voip::tgcalls::{BaselineH264Encoder, VideoRxCodec};
        let endpoint = |outgoing| -> Result<TgCallsSession> {
            let mut cfg = config([5; 256], outgoing, vec![])?;
            cfg.video_enabled = true;
            cfg.rx_video_codecs.push(VideoRxCodec::H264);
            Ok(TgCallsSession::new(cfg)?)
        };
        let mut a = endpoint(true)?;
        let mut b = endpoint(false)?;
        let mut encoded = BaselineH264Encoder::new();
        let frame = encoded.encode_rgba(&[90; 64 * 48 * 4], 64, 48);
        let mut got_video = false;
        let x = "192.0.2.1:23001".parse()?;
        let y = "192.0.2.2:23002".parse()?;
        a.add_local_candidate(x);
        b.add_local_candidate(y);
        a.start_initial_setup(0);
        b.start_initial_setup(0);
        let mut audible = 0;
        let mut reply = 0;
        for i in 0..600 {
            let time = i * 20;
            a.tick(time);
            b.tick(time);
            for s in a.drain_signaling() {
                b.handle_signaling(&s, time)?;
            }
            for s in b.drain_signaling() {
                a.handle_signaling(&s, time)?;
            }
            for (_, data) in a.drain_udp() {
                b.handle_udp(x, y, &data, time)?;
            }
            for (_, data) in b.drain_udp() {
                a.handle_udp(y, x, &data, time)?;
            }
            if a.is_connected() && b.is_connected() {
                if !got_video && i % 5 == 0 {
                    a.set_local_video_active(true);
                    a.push_video_annex_b(&frame, (time * 90) as u32, time)?;
                }
                for v in b.drain_video_access_units() {
                    let mut d = rust_h264::decoder::Decoder::new();
                    for nal in rust_h264::nal::parse_annex_b(&v.data) {
                        d.decode_nal(&nal)?;
                    }
                    got_video |= d.flush().is_some();
                }
                let tone: [i16; 960] = std::array::from_fn(|j| {
                    ((j as f32 * std::f32::consts::TAU / 96.).sin() * 12000.) as i16
                });
                a.push_mic_pcm(&tone, time)?;
                b.push_mic_pcm(&tone, time)?;
                let mut out = [0i16; 960];
                b.pull_speaker_pcm(&mut out, time);
                if out.iter().any(|v| v.unsigned_abs() > 100) {
                    audible += 1;
                }
                a.pull_speaker_pcm(&mut out, time);
                if out.iter().any(|v| v.unsigned_abs() > 100) {
                    reply += 1;
                }
                if audible >= 5 && reply >= 5 && got_video {
                    a.set_muted(true);
                    a.tick(time + 20);
                    for s in a.drain_signaling() {
                        b.handle_signaling(&s, time + 20)?;
                    }
                    ensure!(a.is_muted() && b.is_peer_muted(), "Mute");
                    break;
                }
            }
        }
        ensure!(a.is_connected() && b.is_connected(), "ICE / DTLS");
        ensure!(audible >= 5 && reply >= 5, "Opus / SRTP");
        ensure!(got_video, "H264 over SRTP");
        Ok(())
    }
}
