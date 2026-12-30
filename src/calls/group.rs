use super::*;
use std::collections::{HashMap, VecDeque};
use tgcalls_core::session::Session;

pub(super) struct Group {
    client: Client,
    call: e::InputGroupCall,
    session: std::sync::Arc<Session>,
    streams: HashMap<u32, VecDeque<Vec<u8>>>,
    audio: Option<audio::Audio>,
    source: u32,
    joined: bool,
    next: Instant,
    check: Instant,
    muted: bool,
}
impl Drop for Group {
    fn drop(&mut self) {
        let session = self.session.clone();
        let client = self.client.clone();
        let req = phone::LeaveGroupCall {
            call: self.call.clone(),
            source: self.source as i32,
        };
        let joined = self.joined;
        tokio::spawn(async move {
            if joined {
                let _ = tokio::time::timeout(Duration::from_secs(5), client.invoke(&req)).await;
            }
            let _ = session.close().await;
        });
    }
}
impl Group {
    pub async fn join(client: Client, call: e::InputGroupCall) -> Result<Self> {
        let source = getrandom::u32()
            .map_err(|_| {
                anyhow::anyhow!(crate::lang::t(
                    "Could not generate stream ID",
                    "Ошибка генерации номера потока"
                ))
            })?
            .max(1);
        let session = std::sync::Arc::new(Session::group("0.0.0.0", None, source).await.context(
            crate::lang::t(
                "Could not open audio stream",
                "Не удалось создать аудиопоток",
            ),
        )?);
        let mut group = Self {
            client,
            session,
            source,
            call,
            streams: HashMap::new(),
            audio: None,
            muted: true,
            joined: false,
            next: Instant::now(),
            check: Instant::now(),
        };
        let params = tl::types::DataJson {
            data: group.session.join_payload().await?,
        }
        .into();
        let result = group
            .client
            .invoke(&phone::JoinGroupCall {
                call: group.call.clone(),
                muted: true,
                video_stopped: true,
                join_as: e::InputPeer::PeerSelf,
                invite_hash: None,
                public_key: None,
                block: None,
                params,
            })
            .await?;
        group.joined = true;
        let updates = match result {
            e::Updates::Updates(u) => u.updates,
            e::Updates::Combined(u) => u.updates,
            e::Updates::UpdateShort(u) => vec![u.update],
            _ => vec![],
        };
        let response = updates
            .into_iter()
            .find_map(|u| {
                if let e::Update::GroupCallConnection(c) = u
                    && !c.presentation
                {
                    let e::DataJson::Json(data) = c.params;
                    Some(data.data)
                } else {
                    None
                }
            })
            .context(crate::lang::t(
                "Missing meeting audio settings",
                "Встреча не вернула параметры звука",
            ))?;
        group
            .session
            .connect_telegram(&response)
            .await
            .map_err(|_| {
                anyhow::anyhow!(crate::lang::t(
                    "Could not join voice chat",
                    "Не удалось подключиться к голосовому чату"
                ))
            })?;
        group.sync().await?;
        group.audio = Some(audio::Audio::open(true)?);
        Ok(group)
    }
    async fn sync(&mut self) -> Result<()> {
        let e::phone::GroupCall::Call(data) = self
            .client
            .invoke(&phone::GetGroupCall {
                call: self.call.clone(),
                limit: 64,
            })
            .await?;
        ensure!(
            matches!(data.call, e::GroupCall::Call(_)),
            crate::lang::t("Meeting ended", "Встреча завершена")
        );
        let mut sources = vec![];
        for e::GroupCallParticipant::Participant(p) in data.participants {
            if p.left || p.source == 0 {
                continue;
            }
            if p.source as u32 == self.source {
                if p.muted {
                    self.muted = true;
                    if let Some(a) = &self.audio {
                        a.mute(true);
                    }
                }
            } else {
                sources.push(p.source as u32);
            }
        }
        self.streams.retain(|id, _| sources.contains(id));
        self.session.set_sources(sources).await?;
        self.check = Instant::now() + Duration::from_secs(8);
        Ok(())
    }
    pub async fn mute(&mut self, muted: bool) -> Result<()> {
        if muted && let Some(audio) = &self.audio {
            audio.mute(true);
        }
        self.client
            .invoke(&phone::EditGroupCallParticipant {
                call: self.call.clone(),
                participant: e::InputPeer::PeerSelf,
                muted: Some(muted),
                raise_hand: None,
                volume: None,
                video_stopped: None,
                video_paused: None,
                presentation_paused: None,
            })
            .await?;
        if let Some(audio) = &self.audio {
            audio.mute(muted);
        }
        self.muted = muted;
        Ok(())
    }
    pub async fn pump(&mut self) -> Result<bool> {
        if self.check <= Instant::now() {
            self.sync().await?;
        }
        let audio = self
            .audio
            .as_mut()
            .context(crate::lang::t("No sound", "Нет звука"))?;
        if !self.muted
            && let Some(samples) = audio.take_frame()?
        {
            let mut pcm = [0u8; 3840];
            for (dst, s) in pcm.as_chunks_mut::<4>().0.iter_mut().zip(samples) {
                let [lo, hi] = s.to_le_bytes();
                dst.copy_from_slice(&[lo, hi, lo, hi]);
            }
            self.session.send_pcm(&pcm).await?;
        }
        for _ in 0..32 {
            match self.session.receive(Duration::ZERO).await {
                Ok(f) if f.pcm.len() == 3840 => {
                    if self.streams.len() >= 64 && !self.streams.contains_key(&f.ssrc) {
                        continue;
                    }
                    let queue = self.streams.entry(f.ssrc).or_default();
                    if queue.len() >= 5 {
                        queue.pop_front();
                    }
                    queue.push_back(f.pcm);
                }
                Ok(_) => continue,
                Err(tgcalls_core::Error::Timeout) => break,
                Err(_) => bail!(crate::lang::t(
                    "Voice chat interrupted",
                    "Голосовой чат прерван"
                )),
            }
        }
        if Instant::now() >= self.next {
            self.next = Instant::now() + Duration::from_millis(20);
            let mut mix = [0i32; 960];
            for q in self.streams.values_mut() {
                if let Some(data) = q.pop_front() {
                    for (dst, v) in mix.iter_mut().zip(data.as_chunks::<4>().0) {
                        *dst += (i16::from_le_bytes([v[0], v[1]]) as i32
                            + i16::from_le_bytes([v[2], v[3]]) as i32)
                            / 2;
                    }
                }
            }
            audio.play_frame(mix.map(|s| s.clamp(-32768, 32767) as i16));
        }
        Ok(self.muted)
    }
}

#[tokio::test(flavor = "current_thread")]
async fn group_offer_without_devices() -> Result<()> {
    let session = Session::group("127.0.0.1", None, 42).await?;
    let offer: serde_json::Value = serde_json::from_str(&session.join_payload().await?)?;
    assert_eq!(offer["ssrc"], 42);
    assert!(
        offer["fingerprints"]
            .as_array()
            .is_some_and(|fps| !fps.is_empty())
    );
    assert_eq!(offer["ssrc-groups"], serde_json::json!([]));
    session.close().await?;
    Ok(())
}
