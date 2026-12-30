use super::*;
use grammers_client::{
    Client,
    peer::{Peer, User},
    tl,
};
use std::collections::HashSet;
#[derive(Default)]
pub struct State {
    pub open: bool,
    query: String,
    due: Option<Instant>,
    pending: bool,
    pub page: Option<Page>,
    pub jump: Option<(i64, i32)>,
}
#[derive(Default)]
pub struct Page {
    chats: Vec<Chat>,
    messages: Vec<(Chat, i32, String)>,
    total: usize,
    failed: bool,
}
async fn chat(p: &Peer) -> Option<Chat> {
    let peer = p.to_ref().await.ok()??;
    Some(Chat {
        id: p.id().bot_api_dialog_id()?,
        peer: Some(peer),
        name: p.name()?.into(),
        username: p.username().unwrap_or_default().into(),
        group: matches!(p, Peer::Group(_)),
        channel: matches!(p, Peer::Channel(_)),
        post_messages: matches!(p,Peer::Channel(c) if c.raw.creator||c.admin_rights().is_some_and(|r|r.post_messages)),
        edit_messages: matches!(p,Peer::Channel(c) if c.raw.creator||c.admin_rights().is_some_and(|r|r.edit_messages)),
        bot: matches!(p,Peer::User(u) if u.is_bot()),
        own_dialog: matches!(p,Peer::User(u) if u.is_self()),
        ..Default::default()
    })
}
pub async fn fetch(
    c: Client,
    q: &str,
    avatars: Option<tokio::sync::mpsc::UnboundedSender<(i64, Peer)>>,
) -> Page {
    let mut page = Page::default();
    let mut seen = HashSet::new();
    let people = async {
        c.invoke(&tl::functions::contacts::Search {
            broadcasts: false,
            bots: false,
            q: q.trim_start_matches('@').into(),
            limit: 35,
        })
        .await
    };
    let messages = async {
        let mut it = c.search_all_messages().query(q).limit(40);
        let total = it.total().await?;
        let mut rows = vec![];
        while let Some(m) = it.next().await? {
            if let Some(p) = m.peer()
                && let Some(ch) = chat(p).await
            {
                let msg = network::bubble(&m);
                rows.push((
                    ch,
                    m.id(),
                    links::preview(&msg.text, &msg.entities),
                    p.clone(),
                ));
            }
        }
        Ok::<_, anyhow::Error>((total, rows))
    };
    let (peers, hits) = tokio::join!(people, messages);
    if let Ok(tl::enums::contacts::Found::Found(found)) = peers {
        let mut index = std::collections::HashMap::new();
        for p in found
            .users
            .into_iter()
            .filter(|u| matches!(u, tl::enums::User::User(_)))
            .map(|u| Peer::User(User::from_raw(&c, u)))
            .chain(
                found
                    .chats
                    .into_iter()
                    .filter(|ch| {
                        matches!(ch, tl::enums::Chat::Channel(_) | tl::enums::Chat::Chat(_))
                    })
                    .map(|ch| Peer::from_raw(&c, ch)),
            )
        {
            if let Some(ch) = chat(&p).await {
                index.insert(ch.id, (ch, p));
            }
        }
        for raw in found.my_results.into_iter().chain(found.results) {
            let id = match raw {
                tl::enums::Peer::User(x) => x.user_id,
                tl::enums::Peer::Chat(x) => -x.chat_id,
                tl::enums::Peer::Channel(x) => -1000000000000 - x.channel_id,
            };
            if let Some((ch, p)) = index.remove(&id) {
                seen.insert(id);
                if let Some(tx) = &avatars {
                    let _ = tx.send((id, p));
                }
                page.chats.push(ch);
            }
        }
    } else if q.chars().count() >= 5 {
        page.failed = true;
    }
    if let Ok((total, rows)) = hits {
        page.total = total;
        for (ch, mid, text, p) in rows {
            if seen.insert(ch.id)
                && let Some(tx) = &avatars
            {
                let _ = tx.send((ch.id, p));
            }
            page.messages.push((ch, mid, text));
        }
    } else {
        page.failed = true;
    }
    page
}
impl State {
    pub fn accept(&mut self, q: String, page: Page) {
        if self.query == q {
            self.page = Some(page);
            self.pending = false;
        }
    }
}
pub fn matches(c: &Chat, q: &str) -> bool {
    c.name.to_lowercase().contains(q)
        || (!c.username.is_empty()
            && c.username
                .to_lowercase()
                .contains(q.trim_start_matches('@')))
}
impl Glasem {
    pub fn start_search(&mut self, ctx: &Context) {
        self.account.global.open = true;
        self.account.profile = None;
        self.settings = false;
        ctx.memory_mut(|m| m.request_focus(Id::new("query")));
    }
    pub fn close_search(&mut self) {
        self.account.query.clear();
        self.account.global = State::default();
        let _ = self.link.tx.send(Request::Global(String::new()));
    }
    pub fn search_tick(&mut self, ui: &Ui) {
        let s = &mut self.account.global;
        let q = self.account.query.trim();
        if s.query != q {
            s.query = q.into();
            s.page = None;
            s.pending = false;
            s.due = None;
            if self.account.stage == Stage::Chats {
                let _ = self.link.tx.send(Request::Global(String::new()));
                if !q.is_empty() {
                    s.due = Some(Instant::now() + Duration::from_millis(330));
                }
            }
        }
        if let Some(t) = s.due {
            if Instant::now() >= t {
                s.due = None;
                s.pending = true;
                let _ = self.link.tx.send(Request::Global(q.into()));
            } else {
                ui.ctx()
                    .request_repaint_after(t.saturating_duration_since(Instant::now()));
            }
        }
    }
    pub fn results(&self, ui: &mut Ui) -> Option<(Chat, i32)> {
        let s = &self.account.global;
        let mut clicked = None;
        if s.pending || s.due.is_some() {
            ui.weak(crate::lang::t("Searching Telegram…", "Поиск в Telegram…"));
        }
        let page = s.page.as_ref()?;
        let mut row = |ui: &mut Ui, ch: &Chat, mid: i32, sub: String| {
            let (r, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::click());
            if !ui.is_rect_visible(r) {
                return;
            }
            if response.hovered() {
                ui.painter().rect_filled(r, 12, white(20));
            }
            self.portrait(ui, r.left_center() + vec2(25., 0.), 21., ch);
            let p = ui.painter().with_clip_rect(r.shrink(2.));
            clipped_line(&p, r.min + vec2(55., 17.), &ch.name, 15., true, INK);
            clipped_line(
                &p,
                r.min + vec2(55., 38.),
                &sub,
                13.,
                false,
                if mid == 0 { self.prefs.accent() } else { DIM },
            );
            if response.clicked() {
                clicked = Some((ch.clone(), mid));
            }
        };
        let mut header = false;
        let q = s.query.to_lowercase();
        for ch in &page.chats {
            if self
                .account
                .chats
                .iter()
                .any(|c| c.id == ch.id && matches(c, &q))
            {
                continue;
            }
            if !header {
                ui.separator();
                ui.weak(crate::lang::t("Global search", "Глобальный поиск"));
                header = true;
            }
            row(
                ui,
                ch,
                0,
                if ch.username.is_empty() {
                    "Telegram".into()
                } else {
                    format!("@{}", ch.username)
                },
            );
        }
        ui.separator();
        ui.weak(crate::localized!(
            "Messages · {}    All chats",
            "Сообщения · {}    Все чаты",
            page.total
        ));
        for (ch, mid, text) in &page.messages {
            row(
                ui,
                ch,
                *mid,
                if self.prefs.streamer
                    || filtered(self.pattern.as_ref(), self.prefs.reversed, false, text)
                {
                    "••••••".into()
                } else {
                    snippet(&self.prefs.display(text), 100)
                },
            );
        }
        if page.failed {
            ui.weak(crate::lang::t(
                "Some results are unavailable",
                "Часть результатов недоступна",
            ));
        }
        clicked
    }
    pub fn open_hit(&mut self, ch: Chat, mid: i32) {
        let id = ch.id;
        if self.pending.is_some()
            && !matches!(
                self.pending,
                Some(Request::Dialogs(_) | Request::History(..))
            )
        {
            return;
        }
        if let Some(peer) = ch.peer {
            let _ = self.link.tx.send(Request::Remember(id, peer));
        }
        if !self.account.chats.iter().any(|c| c.id == id) {
            self.account.linked = Some(ch.clone());
            self.account.chats.insert(0, ch);
        }
        self.close_search();
        if mid > 0 {
            self.account.global.jump = Some((id, mid));
        }
        self.select(id);
    }
}
#[test]
fn search_username_and_stale_reply() {
    let c = Chat {
        name: "Рецепты".into(),
        username: "CookNow".into(),
        ..Default::default()
    };
    assert!(matches(&c, "рец") && matches(&c, "@cook"));
    let mut s = State {
        query: "new".into(),
        ..Default::default()
    };
    s.accept("old".into(), Page::default());
    assert!(s.page.is_none());
}
#[test]
fn shortcuts_and_compact_sidebar() {
    let ctx = Context::default();
    setup(&ctx);
    let mut app = test_app();
    app.demo();
    app.prefs.layout = LayoutMode::Compact;
    for shift in [false, true] {
        let modifiers = Modifiers {
            ctrl: true,
            shift,
            ..Default::default()
        };
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 760.))),
            events: vec![eframe::egui::Event::Key {
                key: Key::F,
                physical_key: Some(Key::F),
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.search_shortcut(ctx);
            app.workspace(ctx);
        });
        assert_eq!(app.account.global.open, !shift);
        assert_eq!(app.compact, shift);
        assert_eq!(app.account.find.is_some(), shift);
    }
}
#[test]
fn right_click_shows_chat_actions() {
    let ctx = Context::default();
    setup(&ctx);
    let mut app = test_app();
    app.demo();
    let pos = pos2(130., 95.);
    let button = |pressed| eframe::egui::Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Secondary,
        modifiers: Default::default(),
    };
    let mut visible = false;
    for events in [
        vec![],
        vec![],
        vec![eframe::egui::Event::PointerMoved(pos)],
        vec![button(true)],
        vec![button(false)],
        vec![],
        vec![],
        vec![],
    ] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 760.))),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| app.sidebar(ui));
        });
        visible=out.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t) if t.galley.text().contains(crate::lang::t("Open in new window","Открыть в новом окне"))));
    }
    assert!(visible);
}
