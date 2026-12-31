use super::*;
use grammers_client::{Client, tl};
use grammers_session::types::PeerRef;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Archive(bool),
    Pin(bool),
    Folder(usize),
    Clear,
    Own,
    Leave,
    Window,
    Mute(i32),
    Read(bool),
    Profile,
}
use Action::*;
impl Action {
    fn confirmation(self) -> Option<&'static str> {
        match self {
            Clear => Some(crate::lang::t(
                "Clear history for yourself?",
                "Очистить историю для себя?",
            )),
            Own => Some(crate::lang::t(
                "Delete your own messages for everyone? This cannot be undone. If something fails, some messages may already have been deleted.",
                "Удалить свои сообщения для всех участников? Это необратимо. При ошибке часть сообщений уже может быть удалена.",
            )),
            Leave => Some(crate::lang::t(
                "Leave this chat? You may need an invitation to return.",
                "Покинуть чат? Для возвращения может понадобиться приглашение.",
            )),
            _ => None,
        }
    }
}
pub fn menu(ui: &mut Ui, c: &Chat, folders: &[(usize, String)]) -> Option<Action> {
    let mut out = None;
    let mut item = |ui: &mut Ui, kind: &str, label: &str, a: Action| {
        if message_menu::row(ui, kind, label).clicked() {
            out = Some(a);
            ui.close();
        }
    };
    item(
        ui,
        "device",
        crate::lang::t("Open in new window", "Открыть в новом окне"),
        Window,
    );
    item(ui, "user", crate::lang::t("Profile", "Профиль"), Profile);
    ui.separator();
    item(
        ui,
        "archive",
        if c.archived {
            crate::lang::t("Unarchive", "Вернуть из архива")
        } else {
            crate::lang::t("Archive", "В архив")
        },
        Archive(!c.archived),
    );
    item(
        ui,
        "pin",
        if c.pinned {
            crate::lang::t("Unpin", "Открепить")
        } else {
            crate::lang::t("Pin", "Закрепить")
        },
        Pin(!c.pinned),
    );
    if !c.own_dialog {
        item(
            ui,
            if c.muted() { "bell" } else { "muted" },
            if c.muted() {
                crate::lang::t("Unmute", "Включить звук")
            } else {
                crate::lang::t("Mute", "Выключить звук")
            },
            Mute(c.toggle_mute()),
        );
        message_menu::sub(
            ui,
            "muted",
            lang::t("Mute for…", "Отключить на…"),
            |ui| {
                if c.muted()
                    && c.mute_until != i32::MAX
                    && let Some(time) = chrono::DateTime::from_timestamp(i64::from(c.mute_until), 0)
                {
                    ui.weak(format!(
                        "{} {}",
                        lang::t("Until", "До"),
                        time.with_timezone(&chrono::Local).format("%d.%m %H:%M")
                    ));
                }
                for (name, seconds) in [
                    (lang::t("15 minutes", "15 минут"), 900),
                    (lang::t("1 hour", "1 час"), 3600),
                    (lang::t("8 hours", "8 часов"), 8 * 3600),
                    (lang::t("1 day", "1 день"), 86400),
                    (lang::t("1 week", "1 неделю"), 7 * 86400),
                ] {
                    let until =
                        (chrono::Utc::now().timestamp() + seconds).min(i64::from(i32::MAX)) as i32;
                    item(ui, "muted", name, Mute(until));
                }
                item(ui, "muted", lang::t("Forever", "Навсегда"), Mute(i32::MAX));
            },
        );
    }
    item(
        ui,
        "read",
        if c.unread > 0 {
            crate::lang::t("Mark as read", "Отметить прочитанным")
        } else {
            crate::lang::t("Mark as unread", "Пометить непрочитанным")
        },
        Read(c.unread > 0),
    );
    if folders.iter().any(|(id, _)| !c.folders.contains(id)) {
        message_menu::sub(
            ui,
            "folder",
            crate::lang::t("Add to folder", "Добавить в папку"),
            |ui| {
                for (id, name) in folders {
                    if !c.folders.contains(id) {
                        item(ui, "folder", name, Folder(*id));
                    }
                }
            },
        );
    }
    ui.separator();
    if !c.channel {
        item(
            ui,
            "clear",
            crate::lang::t("Clear history", "Очистить историю"),
            Clear,
        );
    }
    if c.group {
        item(
            ui,
            "hide",
            crate::lang::t("Delete my messages", "Удалить свои сообщения"),
            Own,
        );
    }
    if c.group || c.channel {
        ui.visuals_mut().override_text_color = Some(Color32::from_rgb(255, 111, 118));
        item(
            ui,
            "leave",
            if c.channel {
                crate::lang::t("Leave channel", "Покинуть канал")
            } else {
                crate::lang::t("Leave group", "Покинуть группу")
            },
            Leave,
        );
    }
    out
}
pub async fn apply(c: Client, p: PeerRef, a: Action) -> anyhow::Result<Event> {
    let id =
        p.id.bot_api_dialog_id()
            .ok_or_else(|| anyhow::anyhow!(crate::lang::t("Chat unavailable", "Чат недоступен")))?;
    match a {
        Window => {
            let mut it = c.iter_messages(p).limit(60);
            let mut rows = vec![];
            while let Some(m) = it.next().await? {
                rows.push(network::bubble(&m));
            }
            rows.reverse();
            return Ok(Event::Reader(id, rows));
        }
        Archive(value) => {
            c.invoke(&tl::functions::folders::EditPeerFolders {
                folder_peers: vec![
                    tl::types::InputFolderPeer {
                        peer: p.into(),
                        folder_id: value.into(),
                    }
                    .into(),
                ],
            })
            .await?;
        }
        Pin(pinned) => {
            anyhow::ensure!(
                c.invoke(&tl::functions::messages::ToggleDialogPin {
                    pinned,
                    peer: tl::types::InputDialogPeer { peer: p.into() }.into()
                })
                .await?
            );
        }
        Folder(key) => {
            let id = i32::try_from(
                key.checked_sub(100)
                    .ok_or_else(|| anyhow::anyhow!(crate::lang::t("No folder", "Нет папки")))?,
            )?;
            let tl::enums::messages::DialogFilters::Filters(list) = c
                .invoke(&tl::functions::messages::GetDialogFilters {})
                .await?;
            let mut filter = list
                .filters
                .into_iter()
                .find(|f| match f {
                    tl::enums::DialogFilter::Filter(x) => x.id == id,
                    tl::enums::DialogFilter::Chatlist(x) => x.id == id,
                    _ => false,
                })
                .ok_or_else(|| {
                    anyhow::anyhow!(crate::lang::t("Folder removed", "Папка удалена"))
                })?;
            let same = |x: &tl::enums::InputPeer| {
                !matches!(
                    x,
                    tl::enums::InputPeer::Empty | tl::enums::InputPeer::PeerSelf
                ) && PeerRef::from(x).id == p.id
            };
            let (items, pinned) = match &mut filter {
                tl::enums::DialogFilter::Filter(x) => {
                    x.exclude_peers.retain(|v| !same(v));
                    (&mut x.include_peers, &x.pinned_peers)
                }
                tl::enums::DialogFilter::Chatlist(x) => (&mut x.include_peers, &x.pinned_peers),
                _ => unreachable!(),
            };
            if !items.iter().chain(pinned).any(same) {
                items.push(p.into());
            }
            anyhow::ensure!(
                c.invoke(&tl::functions::messages::UpdateDialogFilter {
                    id,
                    filter: Some(filter)
                })
                .await?
            );
        }
        Clear => loop {
            let tl::enums::messages::AffectedHistory::History(h) = c
                .invoke(&tl::functions::messages::DeleteHistory {
                    just_clear: true,
                    revoke: false,
                    peer: p.into(),
                    max_id: 0,
                    min_date: None,
                    max_date: None,
                })
                .await?;
            if h.offset == 0 {
                break;
            }
        },
        Own => {
            let me = c.get_me().await?.id();
            let mut it = c.search_messages(p).sent_by_self();
            let mut ids = Vec::new();
            while let Some(m) = it.next().await? {
                if m.sender_id() == Some(me) && m.outgoing() {
                    ids.push(m.id());
                }
            }
            for batch in ids.chunks(100) {
                c.delete_messages(p, batch).await?;
            }
        }
        Leave => c.delete_dialog(p).await?,
        _ => anyhow::bail!(crate::lang::t("Unavailable", "Недоступно")),
    }
    Ok(Event::Managed(id, a))
}
#[derive(Default)]
pub struct State {
    pub choice: Option<(Chat, Action)>,
    confirm: Option<(Chat, Action)>,
    pub reader: Option<(Chat, Vec<Bubble>)>,
}
impl Glasem {
    pub fn dialogs_ui(&mut self, ctx: &Context) {
        if let Some((c, a)) = self.account.dialog.confirm.clone() {
            let mut dismiss = false;
            let modal = Modal::new(Id::new("confirm-chat")).show(ctx, |ui| {
                ui.set_width(325.);
                ui.heading(&c.name);
                ui.label(a.confirmation().unwrap_or_default());
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    if ui.button(crate::lang::t("Cancel", "Отмена")).clicked() {
                        dismiss = true;
                    }
                    if ui
                        .add_enabled(
                            self.pending.is_none(),
                            Button::new(
                                RichText::new(crate::lang::t("Confirm", "Подтвердить"))
                                    .color(Color32::LIGHT_RED),
                            ),
                        )
                        .clicked()
                    {
                        dismiss = true;
                        self.request(Request::Manage(c.id, a));
                    }
                });
            });
            if dismiss || modal.should_close() {
                self.account.dialog.confirm = None;
            }
        }
        if self.pending.is_none()
            && let Some((c, a)) = self.account.dialog.choice.take()
        {
            match a {
                Profile => self.open_profile(&c),
                Window => {
                    self.account.dialog.reader = Some((
                        c.clone(),
                        self.account
                            .messages
                            .get(&c.id)
                            .cloned()
                            .unwrap_or_default(),
                    ));
                    if self.account.stage == Stage::Chats {
                        self.request(Request::Manage(c.id, a));
                    }
                }
                _ if self.account.stage == Stage::Demo => {
                    self.error = crate::lang::t(
                        "Sign in to use this action",
                        "Действие доступно после входа",
                    )
                    .into()
                }
                _ if a.confirmation().is_some() => self.account.dialog.confirm = Some((c, a)),
                Read(v) => self.request(Request::Mark(c.id, v)),
                Mute(v) => self.request(Request::Change(c.id, profile::Change::Mute(v))),
                _ => self.request(Request::Manage(c.id, a)),
            }
        }
        if let Some((c, rows)) = &self.account.dialog.reader {
            let mut close = false;
            let mut open = false;
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of(("reader", c.id)),
                ViewportBuilder::default()
                    .with_title(&c.name)
                    .with_inner_size([460., 640.]),
                |ctx, _| {
                    close =
                        ctx.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape));
                    CentralPanel::default()
                        .frame(
                            Frame::NONE
                                .fill(Color32::from_rgb(21, 32, 46))
                                .inner_margin(16),
                        )
                        .show(ctx, |ui| {
                            ui.heading(&c.name);
                            open = ui
                                .button(crate::lang::t(
                                    "Open in main window",
                                    "Открыть в основном окне",
                                ))
                                .clicked();
                            ui.separator();
                            ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                                for m in rows {
                                    if filtered(
                                        self.pattern.as_ref(),
                                        self.prefs.reversed,
                                        m.own,
                                        &m.text,
                                    ) {
                                        continue;
                                    }
                                    ui.small(format!("{}  {}", m.day, m.time));
                                    ui.label(if self.prefs.streamer {
                                        "••••••".into()
                                    } else if m.text.is_empty() {
                                        crate::lang::t("Attachment", "Вложение").into()
                                    } else {
                                        self.prefs.display(&m.text)
                                    });
                                    ui.add_space(8.);
                                }
                            });
                        });
                },
            );
            let id = c.id;
            if close || open {
                self.account.dialog.reader = None;
            }
            if open {
                self.select(id);
            }
        }
    }
    pub fn managed(&mut self, id: i64, a: Action) {
        if let Some(c) = self.account.chats.iter_mut().find(|c| c.id == id) {
            match a {
                Pin(v) => c.pinned = v,
                Archive(v) => c.archived = v,
                Folder(k) => c.folders.push(k),
                Clear | Own => {
                    self.account.messages.remove(&id);
                    c.preview.clear();
                }
                Leave => {
                    self.account.chats.retain(|x| x.id != id);
                    if self.account.selected == Some(id) {
                        self.account.selected = None;
                        self.account.profile = None;
                    }
                }
                _ => {}
            }
        }
        if matches!(a, Clear | Own | Leave) {
            self.account.dialog.reader = None;
            self.account.browser = Default::default();
        }
        self.next_sync = Instant::now();
        self.refresh();
    }
}
#[test]
fn confirmation_required() {
    for a in [Own, Leave, Clear] {
        assert!(a.confirmation().is_some());
    }
    assert!(Window.confirmation().is_none());
}
