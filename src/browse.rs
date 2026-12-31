//! Independent, read-only message windows. Never merge partial search pages into live history.
use super::*;
use grammers_client::{Client, tl::enums::MessagesFilter as F};
use grammers_session::types::PeerRef;
use std::sync::atomic::{AtomicU64, Ordering};
const PAGE: usize = 40;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    All,
    Mine,
    Author(i64, i32),
    Pins,
    Polls,
    Links,
    Files,
    Photos,
    Music,
    Voice,
    Videos,
    Animations,
    Round,
}
impl Kind {
    fn title(self) -> &'static str {
        match self {
            Self::All => crate::lang::t("All", "Все"),
            Self::Mine => crate::lang::t("From me", "От меня"),
            Self::Author(..) => lang::t("Author", "Автор"),
            Self::Pins => crate::lang::t("Pinned", "Закреплённые"),
            Self::Polls => crate::lang::t("Polls", "Опросы"),
            Self::Links => crate::lang::t("Links", "Ссылки"),
            Self::Files => crate::lang::t("Files", "Файлы"),
            Self::Photos => crate::lang::t("Photos and videos", "Фото и видео"),
            Self::Music => crate::lang::t("Music", "Музыка"),
            Self::Voice => crate::lang::t("Voice", "Голосовые"),
            Self::Videos => lang::t("Videos", "Видео"),
            Self::Animations => "GIF",
            Self::Round => lang::t("Video messages", "Кружки"),
        }
    }
    fn filter(self) -> F {
        match self {
            Self::All | Self::Mine | Self::Author(..) => F::InputMessagesFilterEmpty,
            Self::Pins => F::InputMessagesFilterPinned,
            Self::Polls => F::InputMessagesFilterPoll,
            Self::Links => F::InputMessagesFilterUrl,
            Self::Files => F::InputMessagesFilterDocument,
            Self::Photos => F::InputMessagesFilterPhotoVideo,
            Self::Music => F::InputMessagesFilterMusic,
            Self::Voice => F::InputMessagesFilterVoice,
            Self::Videos => F::InputMessagesFilterVideo,
            Self::Animations => F::InputMessagesFilterGif,
            Self::Round => F::InputMessagesFilterRoundVideo,
        }
    }
}
#[derive(Clone)]
pub enum Mode {
    Search(String, Kind, i32),
    Around(i32),
    Before(i32),
    After(i32),
}
pub async fn fetch(c: Client, peer: PeerRef, mode: Mode) -> anyhow::Result<Vec<Bubble>> {
    let mut result = Vec::new();
    match mode {
        Mode::Search(q, Kind::Author(sender, mid), offset) => {
            use grammers_client::tl;
            use tl::enums::messages::Messages;
            anyhow::ensure!(sender > 0 && mid > 0, "Invalid message author");
            let r = c
                .invoke(&tl::functions::messages::Search {
                    peer: peer.into(),
                    q,
                    from_id: Some(
                        tl::types::InputPeerUserFromMessage {
                            peer: peer.into(),
                            msg_id: mid,
                            user_id: sender,
                        }
                        .into(),
                    ),
                    saved_peer_id: None,
                    saved_reaction: None,
                    top_msg_id: None,
                    filter: F::InputMessagesFilterEmpty,
                    min_date: 0,
                    max_date: 0,
                    offset_id: offset,
                    add_offset: 0,
                    limit: PAGE as i32,
                    max_id: 0,
                    min_id: 0,
                    hash: 0,
                })
                .await?;
            let rows = match r {
                Messages::Messages(v) => v.messages,
                Messages::Slice(v) => v.messages,
                Messages::ChannelMessages(v) => v.messages,
                _ => vec![],
            };
            let ids = rows
                .iter()
                .filter_map(|m| match m {
                    tl::enums::Message::Message(v) => Some(v.id),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if !ids.is_empty() {
                for msg in c
                    .get_messages_by_id(peer, &ids)
                    .await?
                    .into_iter()
                    .flatten()
                {
                    if msg.peer_id() == peer.id
                        && msg.sender_id().and_then(|p| p.bot_api_dialog_id()) == Some(sender)
                    {
                        result.push(network::bubble(&msg));
                    }
                }
            }
        }
        Mode::Search(q, kind, offset) => {
            let mut it = c
                .search_messages(peer)
                .query(&q)
                .filter(kind.filter())
                .offset_id(offset)
                .limit(PAGE);
            if kind == Kind::Mine {
                it = it.sent_by_self();
            }
            while let Some(m) = it.next().await? {
                result.push(network::bubble(&m));
            }
        }
        Mode::Around(mid) => {
            let mut older = c
                .iter_messages(peer)
                .offset_id(mid.saturating_add(1))
                .limit(PAGE / 2);
            let mut newer = c
                .iter_messages(peer)
                .reverse(true)
                .offset_id(mid)
                .limit(PAGE / 2);
            while let Some(m) = older.next().await? {
                result.push(network::bubble(&m));
            }
            anyhow::ensure!(
                result.iter().any(|m| m.id == mid),
                crate::lang::t("Message unavailable", "Сообщение недоступно")
            );
            while let Some(m) = newer.next().await? {
                result.push(network::bubble(&m));
            }
        }
        Mode::Before(mid) | Mode::After(mid) => {
            let mut it = c
                .iter_messages(peer)
                .reverse(matches!(mode, Mode::After(_)))
                .offset_id(mid)
                .limit(PAGE);
            while let Some(m) = it.next().await? {
                result.push(network::bubble(&m));
            }
        }
    }
    result.sort_by_key(|m| m.id);
    result.dedup_by_key(|m| m.id);
    Ok(result)
}
#[derive(Default)]
pub struct Browser {
    kind: Kind,
    author: String,
    serial: u64,
    pending: Option<Mode>,
    results: Option<Vec<Bubble>>,
    context: Option<Vec<Bubble>>,
    more_hits: bool,
    more_old: bool,
    pub newer: bool,
    pub center: Option<i32>,
    pub flash: Option<(i32, Instant)>,
    failed: bool,
}
impl Browser {
    pub fn by_author(&mut self, chat: i64, sender: i64, mid: i32, name: String, link: &Link) {
        let kind = Kind::Author(sender, mid);
        *self = Self {
            kind,
            author: name,
            results: Some(Vec::new()),
            ..Default::default()
        };
        self.request(chat, Mode::Search(String::new(), kind, 0), link);
    }
    pub fn active(&self) -> bool {
        self.context.is_some() || self.results.is_some() || self.pending.is_some()
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn context(&self) -> bool {
        self.context.is_some()
    }
    pub fn older(&self) -> bool {
        if self.context() {
            self.more_old
        } else {
            self.more_hits
        }
    }
    pub fn rows(&self) -> Option<&Vec<Bubble>> {
        self.context.as_ref().or(self.results.as_ref())
    }
    pub fn update(&mut self, mid: i32, mut f: impl FnMut(&mut Bubble)) {
        for page in [&mut self.results, &mut self.context].into_iter().flatten() {
            if let Some(row) = page.iter_mut().find(|r| r.id == mid) {
                f(row);
            }
        }
    }
    pub fn remove(&mut self, ids: &[i32]) {
        for page in [&mut self.results, &mut self.context].into_iter().flatten() {
            page.retain(|m| !ids.contains(&m.id));
        }
    }
    pub fn back(&mut self, q: &mut Option<String>) {
        if self.context.take().is_some() || matches!(self.pending, Some(Mode::Around(_))) {
            self.pending = None;
            self.center = None;
            self.flash = None;
            self.newer = false;
            self.failed = false;
        } else {
            *self = Self::default();
            *q = None;
        }
    }
    pub fn request(&mut self, id: i64, mode: Mode, link: &Link) {
        static SEQ: AtomicU64 = AtomicU64::new(1);
        self.serial = SEQ.fetch_add(1, Ordering::Relaxed);
        self.failed = link
            .tx
            .send(Request::Browse(id, self.serial, mode.clone()))
            .is_err();
        self.pending = (!self.failed).then_some(mode);
    }
    pub fn accept(&mut self, serial: u64, page: Option<Vec<Bubble>>) {
        if serial != self.serial {
            return;
        }
        let Some(mode) = self.pending.take() else {
            return;
        };
        let Some(mut page) = page else {
            self.failed = true;
            return;
        };
        match mode {
            Mode::Search(_, _, offset) => {
                self.more_hits = page.len() == PAGE;
                if offset != 0
                    && let Some(hits) = self.results.take()
                {
                    page.retain(|m| m.id < offset);
                    self.more_hits &= !page.is_empty();
                    page.extend(hits);
                }
                self.results = Some(page);
            }
            Mode::Around(mid) => {
                self.more_old = page.iter().filter(|m| m.id <= mid).count() >= PAGE / 2;
                self.newer = page.iter().filter(|m| m.id > mid).count() >= PAGE / 2;
                self.context = Some(page);
                self.center = Some(mid);
            }
            Mode::Before(mid) => {
                page.retain(|m| m.id < mid);
                self.more_old = page.len() == PAGE;
                if let Some(rows) = self.context.as_mut() {
                    page.append(rows);
                    *rows = page;
                    self.center = Some(mid);
                }
            }
            Mode::After(mid) => {
                page.retain(|m| m.id > mid);
                self.newer = page.len() == PAGE;
                if let Some(rows) = self.context.as_mut() {
                    rows.append(&mut page);
                    self.center = Some(mid);
                }
            }
        }
    }
    pub fn earlier(&mut self, id: i64, mid: i32, q: &str, link: &Link) {
        let mode = if self.context() {
            Mode::Before(mid)
        } else {
            Mode::Search(q.trim().into(), self.kind, mid)
        };
        self.request(id, mode, link);
    }
    pub fn header(
        &mut self,
        ui: &mut Ui,
        id: i64,
        find: &mut Option<String>,
        link: &Link,
        demo: bool,
    ) {
        if self.context() {
            ui.horizontal(|ui| {
                if icon(ui, "left", crate::lang::t("Back", "Вернуться"), false) {
                    self.back(find);
                }
                ui.label(crate::lang::t("Conversation excerpt", "Фрагмент переписки"));
                if ui.button(crate::lang::t("Newer", "К новым")).clicked() {
                    *self = Self::default();
                    *find = None;
                }
            });
        } else if let Some(q) = find {
            let mut close = false;
            ui.horizontal(|ui| {
                let editor = Id::new("thread-find");
                let enter = ui.memory(|m| m.has_focus(editor))
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                let w = (ui.available_width() - if demo { 48. } else { 90. }).max(60.);
                if ui
                    .add(
                        TextEdit::singleline(q)
                            .id(editor)
                            .hint_text(if demo {
                                crate::lang::t("Search messages", "Поиск в переписке")
                            } else {
                                crate::lang::t(
                                    "Search · Enter for full history",
                                    "Поиск · Enter по всему чату",
                                )
                            })
                            .desired_width(w)
                            .margin(Margin::symmetric(8, 6)),
                    )
                    .changed()
                {
                    let kind = self.kind;
                    *self = Self {
                        kind,
                        author: std::mem::take(&mut self.author),
                        ..Default::default()
                    };
                }
                if !demo
                    && (icon(
                        ui,
                        "search",
                        crate::lang::t("Search Telegram", "Искать в Telegram"),
                        false,
                    ) || enter)
                    && (!q.trim().is_empty() || self.kind != Kind::All)
                {
                    self.request(id, Mode::Search(q.trim().into(), self.kind, 0), link);
                }
                close = icon(
                    ui,
                    "close",
                    crate::lang::t("Close search", "Закрыть поиск"),
                    false,
                );
            });
            if !demo {
                ScrollArea::horizontal()
                    .id_salt(("filters", id))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.;
                            if matches!(self.kind, Kind::Author(..)) {
                                ui.selectable_label(
                                    true,
                                    format!(
                                        "{} · {}",
                                        self.kind.title(),
                                        snippet(&self.author, 24)
                                    ),
                                )
                                .on_hover_text(&self.author);
                            }
                            for k in [
                                Kind::All,
                                Kind::Mine,
                                Kind::Pins,
                                Kind::Polls,
                                Kind::Photos,
                                Kind::Files,
                                Kind::Links,
                                Kind::Music,
                                Kind::Voice,
                                Kind::Videos,
                                Kind::Animations,
                                Kind::Round,
                            ] {
                                if ui.selectable_label(k == self.kind, k.title()).clicked() {
                                    *self = Self {
                                        kind: k,
                                        ..Default::default()
                                    };
                                    if k != Kind::All || !q.trim().is_empty() {
                                        self.request(id, Mode::Search(q.trim().into(), k, 0), link);
                                    }
                                }
                            }
                        });
                    });
            }
            if close {
                *self = Self::default();
                *find = None;
            }
        }
        if self.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak(crate::lang::t(
                    "Loading from Telegram…",
                    "Загрузка из Telegram…",
                ));
            });
        }
        if self.failed {
            ui.horizontal(|ui| {
                ui.weak(crate::lang::t(
                    "Could not load messages",
                    "Не удалось загрузить сообщения",
                ));
                if ui.button(crate::lang::t("Close", "Закрыть")).clicked() {
                    self.failed = false;
                }
            });
        }
    }
}
#[test]
fn separate_pages() {
    let row = |id| Bubble {
        id,
        ..Default::default()
    };
    let mut b = Browser {
        serial: 9,
        pending: Some(Mode::Search("a".into(), Kind::All, 0)),
        ..Default::default()
    };
    b.accept(8, Some(vec![row(7)]));
    assert!(b.busy());
    b.accept(9, Some(vec![row(12)]));
    b.pending = Some(Mode::Around(12));
    b.accept(9, Some(vec![row(11), row(12)]));
    assert_eq!(b.center, Some(12));
    b.remove(&[11]);
    assert_eq!(b.rows().unwrap().len(), 1);
    let mut q = Some("a".into());
    b.back(&mut q);
    assert_eq!(b.rows().unwrap()[0].id, 12);
    assert!(q.is_some());
    b.back(&mut q);
    assert!(!b.active() && q.is_none());
}
