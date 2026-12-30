#![windows_subsystem = "windows"]
mod accounts;
mod air;
mod apple;
mod archive;
mod art;
mod attachments;
mod audio;
mod backdrop;
mod browse;
mod calls;
mod devices;
mod dialog;
mod drafts;
mod emoji;
mod folders;
mod gallery;
mod gift_motion;
mod gifts;
mod global;
mod lang;
mod layout;
mod links;
mod message_menu;
mod model;
mod network;
mod notify;
mod polls;
mod present;
mod profile;
mod reactions;
mod settings;
mod storage;
mod stories;
mod suite;
mod thread;
mod updater;
mod viewer;
mod views;
mod wallpaper;

use art::*;
use eframe::egui::*;
use model::*;
use network::{Event, Link, Request, start};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

fn main() -> eframe::Result {
    let _lock = if cfg!(feature = "preview") || std::env::args().any(|a| a == "--demo") {
        None
    } else {
        match accounts::lock() {
            Ok(Some(f)) => Some(f),
            Ok(None) => return Ok(()),
            Err(e) => {
                eprintln!("{e}");
                return Ok(());
            }
        }
    };
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(accounts::title(accounts::slot()))
            .with_inner_size([1080., 740.])
            .with_min_inner_size([800., 600.])
            .with_transparent(true)
            .with_decorations(false)
            .with_drag_and_drop(true)
            .with_icon(app_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Glasem", opts, Box::new(|cc| Ok(Box::new(Glasem::new(cc)))))
}
fn app_icon() -> IconData {
    let mut rgba = Vec::new();
    for y in 0..64 {
        for x in 0..64 {
            let dx = (x as f32 - 31.5).abs();
            let dy = (y as f32 - 31.5).abs();
            let col = if (dx - 16.).max(0.).hypot((dy - 16.).max(0.)) > 15.5 {
                Color32::TRANSPARENT
            } else if x >= 8
                && y >= 10 + (54 - x) / 3
                && x <= 54 - (y - 10) / 4
                && y < 28 + (x - 8) * 2 / 3
            {
                if y < 10 + (54 - x) * 2 / 3 {
                    INK
                } else if y < 10 + (54 - x) {
                    Color32::from_rgb(63, 166, 162)
                } else {
                    MINT
                }
            } else {
                DEEP
            };
            rgba.extend_from_slice(&col.to_array());
        }
    }
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
#[derive(PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Restore,
    Login,
    Qr,
    Code,
    Password,
    Chats,
    Demo,
}
#[derive(Default)]
struct Account {
    deck: Option<stories::Deck>,
    tools: suite::Tools,
    journal: archive::Journal,
    post: Option<(String, i32)>,
    vault: drafts::Vault,
    tray: notify::Tray,
    dialog: dialog::State,
    global: global::State,
    browser: browse::Browser,
    gifts: Option<gifts::Gallery>,
    identity: Option<Box<profile::Details>>,
    picker: reactions::Picker,
    previews: HashMap<(i64, i32), Option<TextureHandle>>,
    loading: std::collections::HashSet<(i64, i32)>,
    viewer: Option<viewer::Viewer>,
    canceled_photo: bool,
    resolve: Option<String>,
    linked: Option<Chat>,
    translation: Option<String>,
    forward: Option<(i64, i32, String, Option<i64>)>,
    devices: Option<Vec<(String, String)>>,
    settings_search: String,
    player: Option<gallery::Player>,
    hidden: std::collections::HashSet<(i64, i32)>,
    notice: Option<(Instant, &'static str)>,
    voice: Option<calls::Control>,
    call: Option<calls::View>,
    dial: Option<Chat>,
    video_texture: Option<TextureHandle>,
    dial_video: bool,
    call_notice: Option<(Instant, String)>,
    profile: Option<profile::Card>,
    manual_unread: Option<i64>,
    dismissed: std::collections::HashSet<(i64, i32)>,
    folders: Vec<(usize, String)>,
    avatars: HashMap<i64, TextureHandle>,
    qr: Option<(qrcode::QrCode, i32)>,
    archive: archive::Archive,
    stage: Stage,
    phone: String,
    code: String,
    password: String,
    chats: Vec<Chat>,
    selected: Option<i64>,
    messages: HashMap<i64, Vec<Bubble>>,
    drafts: HashMap<i64, Draft>,
    photos: HashMap<(i64, i32), TextureHandle>,
    filter: usize,
    query: String,
    find: Option<String>,
    exhausted: bool,
    listed: bool,
    queued: Option<i64>,
    more: bool,
    revealed: std::collections::HashSet<i64>,
}
struct Glasem {
    emoji: emoji::Emoji,
    glass: wallpaper::Glass,
    updater: updater::Updater,
    compact: bool,
    system_blur: backdrop::Effect,
    tab: usize,
    link: Link,
    account: Account,
    prefs: Settings,
    pattern: Option<regex::Regex>,
    settings: bool,
    acrylic: bool,
    pending: Option<Request>,
    error: String,
    next_sync: Instant,
    ticks: usize,
    confirm_exit: bool,
}
impl Glasem {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup(&cc.egui_ctx);
        let acrylic = false;
        #[cfg(feature = "preview")]
        let mut prefs = Settings {
            wallpaper: true,
            ..Default::default()
        };
        #[cfg(not(feature = "preview"))]
        let mut prefs: Settings = storage::path("preferences.json")
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| {
                let mut p: Settings = serde_json::from_slice(&b).ok()?;
                if serde_json::from_slice::<serde_json::Value>(&b)
                    .ok()?
                    .get("static_wallpaper")
                    .and_then(|v| v.as_bool())
                    == Some(true)
                {
                    p.frost = true;
                    p.system_acrylic = false;
                    if p.blur <= 1 {
                        p.blur = Settings::default().blur;
                    }
                }
                Some(p)
            })
            .unwrap_or_default();
        lang::set(prefs.russian);
        if matches!(prefs.edit_label.as_str(), "edited  " | "изм.  ") {
            prefs.edit_label = lang::t("edited  ", "изм.  ").into();
        }
        devices::apply(&prefs.device);
        let mut this = Self {
            glass: Default::default(),
            updater: Default::default(),
            compact: false,
            emoji: Default::default(),
            system_blur: Default::default(),
            tab: 0,
            link: start(cc.egui_ctx.clone(), prefs.ghost),
            account: Account::default(),
            pattern: compile(&prefs.pattern),
            prefs,
            acrylic,
            settings: false,
            pending: None,
            error: String::new(),
            next_sync: Instant::now(),
            ticks: 0,
            confirm_exit: false,
        };
        if cfg!(feature = "preview") || std::env::args().any(|a| a == "--demo") {
            this.demo()
        } else {
            this.request(Request::Restore)
        }
        this
    }
    fn search_shortcut(&mut self, ctx: &Context) {
        let shortcut = ctx.input_mut(|i| {
            let mut shortcut = None;
            i.events.retain(|e| {
                if let eframe::egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } = e
                    && modifiers.ctrl
                    && !modifiers.alt
                    && (*key == Key::F || *physical_key == Some(Key::F))
                {
                    shortcut = Some(modifiers.shift);
                    return false;
                }
                true
            });
            shortcut
        });
        if shortcut == Some(false) && matches!(self.account.stage, Stage::Demo | Stage::Chats) {
            self.start_search(ctx);
        }

        if self.account.selected.is_some()
            && self.account.profile.is_none()
            && !self.settings
            && shortcut == Some(true)
        {
            self.account.browser = Default::default();
            self.close_search();
            self.account.find = Some(String::new());
            ctx.memory_mut(|m| m.request_focus(Id::new("thread-find")));
        }
    }
    fn save_prefs(&mut self) {
        let was_ghost = self.link.ghost.load(std::sync::atomic::Ordering::Acquire);
        self.link
            .ghost
            .store(self.prefs.ghost, std::sync::atomic::Ordering::Release);
        if !was_ghost
            && self.prefs.ghost
            && self.prefs.offline
            && self.account.stage == Stage::Chats
        {
            let _ = self.link.tx.send(Request::Offline);
        }
        if let Err(e) = storage::path("preferences.json")
            .and_then(|p| Ok(std::fs::write(p, serde_json::to_vec(&self.prefs)?)?))
        {
            self.error = crate::localized!(
                "Settings could not be saved. {e}",
                "Настройки не сохранены. {e}"
            );
        }
    }
    fn demo(&mut self) {
        let (chats, rows) = demo();
        self.account = Account {
            stage: Stage::Demo,
            filter: usize::from(self.prefs.hide_all),
            chats,
            selected: Some(1),
            messages: HashMap::from([(1, rows)]),
            ..Default::default()
        };
        self.error.clear();
    }
    fn request(&mut self, req: Request) {
        if self.pending.is_some() {
            return;
        }
        self.error.clear();
        // Keep only the chat and operation metadata while a request is running.
        if matches!(req, Request::Download(..)) {
            let _ = self.link.tx.send(req);
            return;
        }
        let tag = match &req {
            Request::Send(id, ..) => Request::Send(*id, Draft::default(), false, false),
            Request::History(id, b, r) => Request::History(*id, *b, *r),
            Request::Dialogs(n) => Request::Dialogs(*n),
            _ => Request::Restore,
        };
        if self.link.tx.send(req).is_ok() {
            self.pending = Some(tag)
        } else {
            self.error = crate::lang::t(
                "Network worker stopped. Restart Glasem.",
                "Сетевой модуль остановлен. Перезапустите Glasem.",
            )
            .into();
        }
    }
    fn refresh(&mut self) {
        self.next_sync = Instant::now() + Duration::from_secs(8);
        self.request(Request::Dialogs(false));
    }
    fn select(&mut self, id: i64) {
        if matches!(
            self.pending,
            Some(Request::Dialogs(_) | Request::History(..))
        ) {
            self.account.queued = Some(id);
            return;
        }
        if self.pending.is_some() {
            return;
        }
        if self.account.selected != Some(id) {
            self.account.tools = Default::default();
        }
        self.account.selected = Some(id);
        self.account.browser = Default::default();
        self.account.viewer = None;
        self.account.previews.clear();
        self.account.profile = None;
        self.account.manual_unread = None;
        self.error.clear();
        self.account.find = None;
        self.account.exhausted = false;
        if self.account.stage == Stage::Demo {
            if let Some(chat) = self.account.chats.iter_mut().find(|c| c.id == id) {
                if !self.prefs.ghost_for(id) {
                    chat.unread = 0;
                }
                self.account.messages.entry(id).or_insert_with(|| {
                    vec![Bubble {
                        id: 1,
                        text: chat.preview.clone(),
                        time: chat.time.clone(),
                        day: lang::t("Today", "Сегодня").into(),
                        ..Default::default()
                    }]
                });
            }
        } else {
            self.account.messages.clear();
            self.account.photos.clear();
            let jump = self.account.global.jump.is_some_and(|(peer, _)| peer == id);
            self.request(Request::History(id, 0, !self.prefs.ghost_for(id) && !jump));
            if let Some((peer, mid)) = self.account.global.jump.take()
                && peer == id
            {
                self.account
                    .browser
                    .request(id, browse::Mode::Around(mid), &self.link);
            }
        }
    }
    fn update_network(&mut self, ctx: &Context) {
        while let Ok(event) = self.link.rx.try_recv() {
            if !matches!(
                event,
                Event::MuteUpdate(..)
                    | Event::Live(..)
                    | Event::Preview(..)
                    | Event::SavedCounts(..)
                    | Event::Voice(..)
                    | Event::VoiceReady(..)
                    | Event::Removed(..)
                    | Event::StreamFailed
                    | Event::Avatar(..)
                    | Event::Status(_)
                    | Event::Presence(..)
                    | Event::Profile(..)
                    | Event::Identity(_)
                    | Event::Picker(_)
                    | Event::Custom(..)
                    | Event::Downloaded
                    | Event::DownloadFailed(_)
                    | Event::ReactionIcon(..)
                    | Event::Gifts(..)
                    | Event::Global(..)
                    | Event::Browse(..)
                    | Event::Gallery(..)
            ) {
                self.pending = None;
            }
            match event {
                Event::Global(q, page) => self.account.global.accept(q, page),
                Event::Stories(id, result) => {
                    if let Some(d) = &mut self.account.deck
                        && let Some(job) = d.accept(ctx, id, result)
                    {
                        self.request(Request::Stories(id, job));
                    }
                }
                Event::Tools(id, result) => self.finish_tools(id, result),
                Event::Managed(id, a) => self.managed(id, a),
                Event::Reader(id, rows) => {
                    if let Some((c, v)) = &mut self.account.dialog.reader
                        && c.id == id
                    {
                        *v = rows;
                    }
                }
                Event::Resolved(c) => {
                    let id = c.id;
                    if let Some((name, mid)) = self.account.post.take()
                        && name.eq_ignore_ascii_case(&c.username)
                    {
                        self.account.global.jump = Some((id, mid));
                    }
                    if let Some(old) = self.account.chats.iter_mut().find(|x| x.id == id) {
                        old.peer = c.peer;
                        old.post_messages = c.post_messages;
                        old.edit_messages = c.edit_messages;
                    } else {
                        self.account.linked = Some(*c.clone());
                        self.account.chats.insert(0, *c);
                    }
                    self.select(id);
                }
                Event::Preview(id, mid, img) => {
                    self.account.loading.remove(&(id, mid));
                    if self.account.selected == Some(id) {
                        if self.account.previews.len() >= 64
                            && let Some(key) = self
                                .account
                                .previews
                                .keys()
                                .copied()
                                .max_by_key(|(_, m)| m.abs_diff(mid))
                        {
                            self.account.previews.remove(&key);
                        }
                        self.account.previews.insert(
                            (id, mid),
                            img.map(|img| ctx.load_texture("preview", img, TextureOptions::LINEAR)),
                        );
                    }
                }
                Event::Browse(id, seq, rows) => {
                    if self.account.selected == Some(id) {
                        self.account.browser.accept(seq, rows);
                    }
                }
                Event::Translation(text) => self.account.translation = Some(text),
                Event::Devices(rows) => self.account.devices = Some(rows),
                Event::Updated(id, mid, action, row) => {
                    if self.account.selected == Some(id) {
                        self.account.browser.update(mid, |m| {
                            if let Some(updated) = &row {
                                m.reactions.clone_from(&updated.reactions);
                                m.poll.clone_from(&updated.poll);
                            }
                            if let network::Action::Pin(pin) = &action {
                                m.pinned = *pin;
                            }
                        });
                    }
                    if let Some(old) = self
                        .account
                        .messages
                        .get_mut(&id)
                        .and_then(|v| v.iter_mut().find(|r| r.id == mid && !r.deleted))
                    {
                        if let Some(row) = row {
                            old.reactions = row.reactions;
                            old.poll = row.poll;
                        }
                        if let network::Action::Pin(pin) = action {
                            old.pinned = pin;
                            self.account.dismissed.remove(&(id, mid));
                        }
                    }
                    self.account.notice = Some((
                        Instant::now(),
                        match action {
                            network::Action::Vote(ref v) if v.is_empty() => {
                                crate::lang::t("Vote withdrawn", "Голос отозван")
                            }
                            network::Action::Vote(_) => {
                                crate::lang::t("Vote submitted", "Голос принят")
                            }
                            network::Action::Save => {
                                crate::lang::t("Sent to Saved Messages", "Отправлено в Избранное")
                            }
                            network::Action::Forward(_) => {
                                crate::lang::t("Message forwarded", "Сообщение переслано")
                            }
                            network::Action::Translate(_) => crate::lang::t("Done", "Готово"),
                            network::Action::Pin(true) => {
                                crate::lang::t("Message pinned", "Сообщение закреплено")
                            }
                            network::Action::Pin(false) => {
                                crate::lang::t("Message unpinned", "Сообщение откреплено")
                            }
                            network::Action::Reaction(Some(_)) => {
                                crate::lang::t("Reaction sent", "Реакция отправлена")
                            }
                            network::Action::Reaction(None) => {
                                crate::lang::t("Reactions removed", "Реакции убраны")
                            }
                        },
                    ));
                }
                Event::VoiceReady(tx) => {
                    let _ = tx.send(calls::Command::Incoming(self.prefs.incoming_calls));
                    self.account.voice = Some(tx);
                }
                Event::Voice(call, message) => self.voice_event(ctx, call, message),
                Event::Audio(id, mid, data, title) => {
                    match gallery::Player::new(id, mid, data, title) {
                        Ok(player) => self.account.player = Some(player),
                        Err(_) => {
                            self.error = crate::lang::t(
                                "Playback failed. Check the format and device.",
                                "Не удалось воспроизвести запись. Проверьте формат и устройство.",
                            )
                            .into()
                        }
                    }
                }
                Event::Identity(info) => self.account.identity = Some(info),
                Event::Picker(c) => self.account.picker.catalog = c,
                Event::Custom(q, v) => {
                    if self.account.picker.matches(&q) {
                        self.account.picker.found = v;
                    }
                }
                Event::Gifts(serial, page) => {
                    if let Some(g) = &mut self.account.gifts {
                        g.accept(serial, page);
                    }
                }
                Event::ReactionIcon(id, img) => {
                    let p = &mut self.account.picker;
                    p.loading.remove(&id);
                    if p.icons.len() >= 512 {
                        p.icons.clear();
                    }
                    p.icons.insert(
                        id,
                        img.map(|i| ctx.load_texture("reaction", i, TextureOptions::LINEAR)),
                    );
                }
                Event::DownloadFailed(e) => self.error = e,
                Event::Downloaded => {
                    self.account.notice = Some((
                        Instant::now(),
                        crate::lang::t("File saved", "Файл сохранён"),
                    ));
                    if let Some(c) = self.account.profile.as_mut() {
                        c.saved = true;
                    }
                }
                Event::Gallery(id, tab, page) => {
                    if let Some(c) = self
                        .account
                        .profile
                        .as_mut()
                        .filter(|c| c.chat.id == id && c.tab == tab)
                    {
                        c.busy = false;
                        if let Some(items) = page {
                            c.more = items.len() == gallery::PAGE;
                            c.items.extend(items);
                        } else {
                            c.failed = true;
                        }
                    }
                }
                Event::SavedCounts(id, counts) => {
                    if let Some(c) = self.account.profile.as_mut().filter(|c| c.chat.id == id) {
                        c.counts = Some(counts);
                    }
                }
                Event::Changed(id, change) => {
                    if let Some(chat) = self.account.chats.iter_mut().find(|c| c.id == id) {
                        match change {
                            profile::Change::Schedule | profile::Change::Reminder(..) => {
                                if let Some(c) =
                                    self.account.profile.as_mut().filter(|c| c.chat.id == id)
                                {
                                    c.details = None;
                                    let _ = self.link.tx.send(Request::Profile(id));
                                }
                                self.account.notice = Some((
                                    Instant::now(),
                                    crate::lang::t(
                                        "Meeting settings updated",
                                        "Настройки встречи обновлены",
                                    ),
                                ));
                            }
                            profile::Change::Mute(muted) => chat.muted = muted,
                            profile::Change::Name(first, last) => {
                                if let Some(card) =
                                    self.account.profile.as_mut().filter(|c| c.chat.id == id)
                                {
                                    card.edit = None;
                                }
                                chat.name = format!("{first} {last}").trim().to_owned()
                            }
                        }
                    }
                }
                Event::Presence(id, status) => {
                    if let Some(chat) = self.account.chats.iter_mut().find(|c| c.id == id) {
                        chat.presence = status;
                    }
                }
                Event::Profile(id, info) => {
                    if let Some(card) = self.account.profile.as_mut().filter(|c| c.chat.id == id) {
                        card.details = Some(info);
                    }
                }
                Event::Status(ok) => {
                    if !ok {
                        self.error = crate::lang::t(
                            "Telegram could not update your status.",
                            "Telegram не подтвердил смену статуса.",
                        )
                        .into()
                    }
                }
                Event::Marked(id, read) => {
                    self.account.manual_unread = (!read).then_some(id);
                    if let Some(c) = self.account.chats.iter_mut().find(|c| c.id == id) {
                        c.unread = if read { 0 } else { c.unread.max(1) };
                    }
                }
                Event::Qr(code, expires) => {
                    self.account.stage = Stage::Qr;
                    self.account.qr = Some((code, expires));
                    self.next_sync = Instant::now() + Duration::from_millis(650);
                }
                Event::Waiting => self.next_sync = Instant::now() + Duration::from_millis(650),
                Event::Error(e) => {
                    self.account.post = None;
                    if self.account.stage == Stage::Qr {
                        self.account.qr = None;
                        self.account.stage = Stage::Restore;
                    }
                    self.error = e;
                    self.next_sync = Instant::now() + Duration::from_secs(30);
                }
                Event::SignedOut => {
                    if let Err(e) = self.account.vault.purge() {
                        self.error = e.to_string();
                    }
                    self.settings = false;
                    self.prefs.ghost_chats.clear();
                    self.prefs.archive_excluded.clear();
                    self.save_prefs();
                    self.account = Account::default();
                    self.request(Request::Qr);
                }
                Event::Login => {
                    self.account = Account {
                        stage: Stage::Login,
                        ..Default::default()
                    };
                    self.settings = false;
                }
                Event::Code => {
                    self.account.stage = Stage::Code;
                }
                Event::Password => {
                    self.account.qr = None;
                    self.account.code.clear();
                    self.account.stage = Stage::Password;
                }
                Event::StreamFailed => {
                    if let Some(call) = &self.account.call {
                        self.voice_command(calls::Command::End(call.id));
                    }
                    self.account.voice = None;
                    self.error = crate::lang::t(
                        "Update stream interrupted. Restart Glasem to record deletions.",
                        "Поток изменений прерван. Перезапустите Glasem для сохранения удалений.",
                    )
                    .into()
                }
                Event::MuteUpdate(id, mute) => {
                    if let Some(c) = self.account.chats.iter_mut().find(|c| c.id == id) {
                        c.muted = mute;
                    }
                }
                Event::Live(chat, m, alert) => {
                    if let Some(silent) = alert {
                        self.incoming(ctx, chat, &m, silent);
                    }
                    if self.prefs.save_bots
                        || self.account.chats.iter().any(|c| c.id == chat && !c.bot)
                    {
                        self.account.archive.observe(chat, &m, &self.prefs);
                    }
                    if self.account.selected == Some(chat) {
                        self.account.browser.update(m.id, |old| old.clone_from(&m));
                    }
                    if let Some(rows) = self.account.messages.get_mut(&chat) {
                        if let Some(old) = rows.iter_mut().find(|r| r.id == m.id) {
                            if !old.deleted {
                                *old = m;
                            }
                        } else if rows.last().is_none_or(|last| last.id < m.id) {
                            rows.push(m);
                        }
                    }
                }
                Event::Removed(scope, ids) => {
                    if self
                        .account
                        .selected
                        .is_some_and(|chat| archive::Archive::matches(chat, scope))
                    {
                        self.account.browser.remove(&ids);
                        self.account.tools.remove_ids(&ids);
                    }
                    self.account
                        .archive
                        .remove(scope, &ids, self.prefs.keep_deleted);
                    for (&chat, rows) in &mut self.account.messages {
                        if archive::Archive::matches(chat, scope) {
                            rows.retain(|m| !ids.contains(&m.id));
                            self.account
                                .archive
                                .decorate(chat, rows, self.account.exhausted);
                        }
                    }
                }
                Event::Ready(uid) => {
                    if self.prefs.ghost && self.prefs.offline {
                        let _ = self.link.tx.send(Request::Offline);
                    }
                    let restored = drafts::Vault::open(uid, self.prefs.local_drafts);
                    if let Err(e) = &restored {
                        self.error = format!(
                            "{} · {e}",
                            lang::t(
                                "Could not restore drafts",
                                "Не удалось восстановить черновики"
                            )
                        );
                    }
                    let (vault, drafts) = restored.unwrap_or_default();
                    let mut archive = archive::Archive::open(uid);
                    let unavailable = archive.is_err();
                    if let Ok(ref mut history) = archive {
                        history.apply(&self.prefs);
                    }
                    self.account = Account {
                        vault,
                        drafts,
                        archive: archive.unwrap_or_default(),
                        filter: usize::from(self.prefs.hide_all),
                        stage: Stage::Chats,

                        ..Default::default()
                    };
                    self.refresh();
                    if unavailable {
                        self.error = crate::lang::t(
                            "Local archive unavailable. New copies will stay in memory only.",
                            "Локальный архив не прочитан. Новые копии останутся только в памяти.",
                        )
                        .into();
                    }
                }
                Event::Avatar(id, img) => {
                    self.account
                        .avatars
                        .insert(id, ctx.load_texture("avatar", img, TextureOptions::LINEAR));
                }
                Event::Dialogs(mut chats, folders, next, more) => {
                    let mut ids = std::collections::HashSet::new();
                    if next {
                        ids.extend(self.account.chats.iter().map(|c| c.id));
                        chats.retain(|c| ids.insert(c.id));
                        self.account.more = more && !chats.is_empty();
                        self.account.listed = !self.account.more;
                        self.account.chats.extend(chats);
                        if let Some(id) = self.account.queued.take() {
                            self.select(id);
                        }
                        continue;
                    }
                    if self.account.filter >= 100
                        && !folders.iter().any(|(id, _)| *id == self.account.filter)
                    {
                        self.account.filter = 0;
                    }
                    if !self.prefs.streamer
                        && let Some(me) = chats.iter().find(|c| c.own_dialog)
                        && !me.display_name.is_empty()
                    {
                        accounts::label(&me.display_name);
                    }
                    self.account.folders = folders;
                    chats.retain(|c| ids.insert(c.id));
                    self.account.more = more && !self.account.listed;
                    if !more {
                        self.account.listed = true;
                    }
                    if more {
                        chats.extend(self.account.chats.drain(..).filter(|c| ids.insert(c.id)));
                    }
                    if let Some(c) = &self.account.linked
                        && self.account.selected == Some(c.id)
                        && !chats.iter().any(|x| x.id == c.id)
                    {
                        chats.insert(0, c.clone());
                    }
                    self.account.chats = chats;
                    if let Some(id) = self.account.queued.take() {
                        self.select(id);
                        continue;
                    }
                    if let Some(id) = self.account.selected {
                        if self.account.chats.iter().any(|c| c.id == id) {
                            let read = self
                                .account
                                .chats
                                .iter()
                                .any(|c| c.id == id && c.unread > 0)
                                && !self.prefs.ghost_for(id)
                                && !self.account.browser.active()
                                && self.account.find.is_none()
                                && self.account.manual_unread != Some(id)
                                && ctx.input(|i| i.focused)
                                && !self.settings;
                            self.request(Request::History(id, 0, read));
                        } else {
                            self.account.selected = None;
                        }
                    }
                }
                Event::History(id, before, rows, receipt) => {
                    if self.account.selected != Some(id) {
                        continue;
                    }
                    if receipt
                        && let Some(chat) = self.account.chats.iter_mut().find(|c| c.id == id)
                    {
                        chat.unread = 0;
                    }
                    if let Some(next) = self.account.queued.take() {
                        self.select(next);
                        continue;
                    }
                    let msgs = self.account.messages.entry(id).or_default();
                    if before != 0 || msgs.is_empty() {
                        self.account.exhausted = rows.len() < 50;
                    }
                    if self.prefs.save_bots
                        || self.account.chats.iter().any(|c| c.id == id && !c.bot)
                    {
                        for m in &rows {
                            self.account.archive.observe(id, m, &self.prefs);
                        }
                    }
                    merge(msgs, rows, before);
                    self.account
                        .archive
                        .decorate(id, msgs, self.account.exhausted);
                }
                Event::Sent(id) => {
                    self.account.finish_edit(id);
                    self.checkpoint(None);
                    if self.prefs.ghost
                        && !self.prefs.ghost_chats.contains(&id)
                        && self.prefs.mark_after_send
                    {
                        self.request(Request::Mark(id, true));
                    } else {
                        self.refresh();
                    }
                }
                Event::Clipboard(img) => {
                    let data = arboard::ImageData {
                        width: img.width() as usize,
                        height: img.height() as usize,
                        bytes: std::borrow::Cow::Owned(img.into_raw()),
                    };
                    match arboard::Clipboard::new().and_then(|mut c| c.set_image(data)) {
                        Ok(()) => {
                            self.account.notice = Some((
                                Instant::now(),
                                crate::lang::t("Photo copied", "Фото скопировано"),
                            ))
                        }
                        Err(_) => {
                            self.error = crate::lang::t(
                                "Clipboard busy. Try copying again.",
                                "Буфер обмена занят. Повторите копирование.",
                            )
                            .into()
                        }
                    }
                }
                Event::Photo(id, mid, img) => {
                    if std::mem::take(&mut self.account.canceled_photo)
                        || (self.account.selected != Some(id)
                            && self
                                .account
                                .profile
                                .as_ref()
                                .is_none_or(|c| c.chat.id != id))
                    {
                        continue;
                    }
                    if self.account.photos.len() >= 4 {
                        self.account.photos.clear();
                    }
                    self.account.photos.insert(
                        (id, mid),
                        ctx.load_texture(format!("{id}-{mid}"), img, TextureOptions::LINEAR),
                    );
                    self.open_photo(id, mid);
                }
            }
        }
        if self.account.stage == Stage::Qr && self.pending.is_none() {
            if self.account.dialog.choice.is_none() && Instant::now() >= self.next_sync {
                self.request(Request::PollQr);
            }
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if let Err(e) = self.account.archive.flush() {
            self.error = crate::localized!(
                "Could not save history. {e}",
                "Ошибка сохранения истории. {e}"
            );
        }
        if self.account.stage == Stage::Chats && self.account.viewer.is_none() {
            if self.pending.is_none()
                && let Some(name) = self.account.resolve.take()
            {
                self.request(Request::Resolve(name));
            }
            if self.account.dialog.choice.is_none()
                && self.account.more
                && self.pending.is_none()
                && self.error.is_empty()
            {
                self.account.more = false;
                self.request(Request::Dialogs(true));
            }
            if Instant::now() >= self.next_sync
                && self.pending.is_none()
                && self.error.is_empty()
                && !self.settings
            {
                self.ticks += 1;
                self.next_sync = Instant::now() + Duration::from_secs(8);
                if let Some(id) = self.account.selected
                    && !self.ticks.is_multiple_of(3)
                {
                    self.request(Request::History(
                        id,
                        0,
                        !self.prefs.ghost_for(id)
                            && !self.account.browser.active()
                            && self.account.find.is_none()
                            && self.account.manual_unread != Some(id)
                            && ctx.input(|i| i.focused)
                            && self
                                .account
                                .chats
                                .iter()
                                .any(|c| c.id == id && c.unread > 0),
                    ));
                } else {
                    self.refresh();
                }
            }
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
    fn send(&mut self, id: i64) {
        let d = self.account.drafts.entry(id).or_default();
        if self.pending.is_some() {
            self.error = crate::lang::t(
                "Wait for the upload to finish, then send again.",
                "Дождитесь завершения загрузки и повторите отправку.",
            )
            .into();
            return;
        }
        if !d.valid() {
            if !d.text.trim().is_empty() {
                self.error =
                    crate::lang::t("Message too long.", "Слишком длинное сообщение.").into();
            }
            return;
        }
        let draft = d.clone();
        if self.account.stage == Stage::Demo {
            let rows = self.account.messages.entry(id).or_default();
            if let Some(edit) = draft.edit {
                if let Some(m) = rows.iter_mut().find(|m| m.id == edit) {
                    m.text = draft.text;
                    m.edited = true;
                }
            } else {
                let time = chrono::Local::now().format("%H:%M").to_string();
                let text = if draft.has_attachment() {
                    crate::localized!("File  {}", "Файл  {}", draft.text)
                } else {
                    draft.text
                };
                rows.push(Bubble {
                    id: rows.last().map_or(1, |m| m.id + 1),
                    own: true,
                    text,
                    time,
                    day: lang::t("Today", "Сегодня").into(),
                    reply: draft.reply,
                    ..Default::default()
                });
            }
            if let Some(c) = self.account.chats.iter_mut().find(|c| c.id == id)
                && let Some(m) = rows.last()
            {
                c.preview = links::preview(&m.text, &m.entities);
                c.own = true;
                c.time = m.time.clone();
            }
            self.account.finish_edit(id);
        } else {
            self.request(Request::Send(
                id,
                draft,
                self.prefs.silent.enabled(self.prefs.ghost_for(id)),
                self.prefs.no_webpage,
            ));
        }
    }
}
fn merge(old: &mut Vec<Bubble>, mut new: Vec<Bubble>, before: i32) {
    if before != 0 {
        new.retain(|m| m.id < before);
        new.append(old);
        *old = new;
    } else {
        if new.len() == 50 {
            old.retain(|m| m.id < new[0].id)
        } else {
            old.clear()
        }
        old.append(&mut new);
    }
}

impl eframe::App for Glasem {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.checkpoint(None);
        if let Some(v) = &self.account.call {
            self.voice_command(calls::Command::End(v.id));
            let until = Instant::now() + Duration::from_secs(1);
            while Instant::now() < until {
                match self.link.rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(Event::Voice(None, _))
                    | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    _ => {}
                }
            }
        }
        if self.prefs.auto {
            let _ = self.updater.install();
        }
    }
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        present::begin(ctx);
        self.update_network(ctx);
        self.account
            .tray
            .tick(frame, self.prefs.notifications.enabled);
        let dest = notify::clicked();
        if dest != 0 {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            self.select(dest);
        }
        if ctx.style().visuals.hyperlink_color != self.prefs.accent() {
            ctx.style_mut(|s| {
                s.visuals.hyperlink_color = self.prefs.accent();
                s.visuals.selection.bg_fill = self.prefs.accent().gamma_multiply(0.4);
            });
        }
        #[cfg(feature = "preview")]
        if matches!(self.account.stage, Stage::Demo | Stage::Login) {
            self.preview(ctx);
        }
        self.updater.tick(ctx, self.prefs.auto);
        if self.account.viewer.is_some() {
            self.system_blur
                .update(frame, &[], 0, 0., ctx.pixels_per_point());
            present::shape(ctx, frame, &[], Rect::NOTHING, None, 0.);
            self.photo_view(ctx);
            present::schedule(ctx, frame, ctx.content_rect());
            return;
        }
        self.search_shortcut(ctx);
        let manual=ctx.input_mut(|i| i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::B)||i.events.iter().any(|e|matches!(e,eframe::egui::Event::Key{physical_key:Some(Key::B),pressed:true,repeat:false,modifiers,..} if modifiers.ctrl && modifiers.shift)));
        let key = Id::new("layer-ready");
        let start = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(key, Instant::now));
        let split_ready = matches!(self.account.stage, Stage::Demo | Stage::Chats);
        let startup = Id::new(("layer-initialized", split_ready));
        if manual {
            self.prefs.system_acrylic =
                self.prefs.frost && !self.prefs.wallpaper && !self.prefs.system_acrylic;
            self.prefs.frost = true;
            self.prefs.wallpaper = false;
            if self.prefs.blur == 0 {
                self.prefs.blur = 18;
            }
            self.account.notice = Some((
                Instant::now(),
                if self.prefs.system_acrylic {
                    crate::lang::t("System Acrylic", "Системный Acrylic")
                } else {
                    crate::lang::t("Live background · Air", "Живой фон · Air")
                },
            ));
            self.save_prefs();
        }
        let rebuild = self.system_blur.set_compat(self.prefs.system_acrylic) || manual;
        let mut reset = rebuild;
        if ctx.data(|d| d.get_temp::<bool>(startup)).is_none() {
            if start.elapsed() >= Duration::from_millis(850) {
                ctx.data_mut(|d| d.insert_temp(startup, true));
                reset = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
        if reset {
            present::reset(frame);
        }

        if reset
            || ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, eframe::egui::Event::WindowFocused(true)))
            })
        {
            self.system_blur.restore(frame, rebuild);
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        self.glass.panels.borrow_mut().clear();
        if ctx.input(|i| i.modifiers.alt && i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Comma)) {
            self.settings = !self.settings;
            if self.settings {
                self.tab = 3;
            }
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            let zoom = self.prefs.zoom.clamp(70, 130) as f32 / 100.;
            if (ctx.zoom_factor() - zoom).abs() > 0.001 {
                ctx.set_zoom_factor(zoom);
            }
        }
        let rect = ctx.content_rect();
        let p = ctx.layer_painter(LayerId::background());
        let split = matches!(self.account.stage, Stage::Demo | Stage::Chats);
        self.glass.background(ctx, &self.prefs, self.acrylic, split);
        let controls = Rect::from_min_size(rect.right_top() - vec2(281., 0.), vec2(281., 38.));
        p.rect_filled(
            controls,
            12,
            tint(12, 21, 34, if split { 194 } else { 236 }),
        );
        if self.account.deck.is_none()
            && self.account.tools.panel.is_none()
            && self.account.gifts.is_none()
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            if !self.account.tools.selected.is_empty()
                && self.account.profile.is_none()
                && !self.settings
                && self.account.viewer.is_none()
            {
                self.account.tools.clear_selection();
            } else if self.account.dial.is_some() {
                self.account.dial = None;
            } else if self.account.profile.is_some() {
                self.account.profile = None;
            } else if self.settings {
                self.settings = false;
                self.confirm_exit = false;
            } else if self.account.global.open || !self.account.query.is_empty() {
                self.close_search();
            } else {
                self.account.browser.back(&mut self.account.find);
            }
        }
        TopBottomPanel::top("title")
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(8, 2)))
            .show(ctx, |ui| self.title(ui));
        if self.account.call.is_some()
            && let Some(p) = &self.account.player
        {
            p.sink.pause();
        }
        let mut player_rect = None;
        if let Some(player) = &self.account.player {
            let mut stop = player.sink.empty();
            TopBottomPanel::top("player")
                .frame(Frame::NONE.fill(tint(16, 23, 36, 232)).inner_margin(6))
                .show(ctx, |ui| {
                    stop |= player.bar(ui, self.account.call.is_none());
                    player_rect = Some(ui.max_rect().expand(6.));
                });
            if stop {
                self.account.player = None;
            }
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if !self.error.is_empty() {
            Area::new(Id::new("error"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, vec2(0., -50.))
                .show(ctx, |ui| {
                    ui.set_max_width(430.);
                    Frame::NONE
                        .fill(tint(110, 40, 52, 244))
                        .corner_radius(14)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if icon(ui, "close", crate::lang::t("Close", "Закрыть"), false)
                                {
                                    self.error.clear();
                                }
                                ui.label(&self.error);
                            });
                        });
                });
        }
        if matches!(self.account.stage, Stage::Demo | Stage::Chats) {
            self.workspace(ctx);
            self.profile_view(ctx);
            self.dialogs_ui(ctx);
        } else {
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| self.login(ui));
        }
        if self.settings {
            self.preferences(ctx);
        }
        self.checkpoint(Some(ctx));
        self.call_panel(ctx);
        self.message_panels(ctx);
        self.tools_ui(ctx);
        self.stories_ui(ctx);
        links::confirmation(ctx);
        if let Some(g) = &mut self.account.gifts
            && (self.prefs.streamer || g.show(ctx, &mut self.account.picker, &self.link))
        {
            self.account.gifts = None;
        }
        if let Some((at, text)) = self.account.notice {
            if at.elapsed().as_secs() < 3 {
                Area::new(Id::new("notice"))
                    .order(Order::Tooltip)
                    .anchor(Align2::CENTER_BOTTOM, vec2(0., -95.))
                    .interactable(false)
                    .show(ctx, |ui| {
                        Frame::NONE
                            .fill(tint(14, 32, 45, 245))
                            .corner_radius(12)
                            .inner_margin(10)
                            .show(ui, |ui| {
                                ui.label(RichText::new(text).color(MINT));
                            });
                    });
                ctx.request_repaint_after(Duration::from_secs(1));
            } else {
                self.account.notice = None;
            }
        }
        let mut panels = self.glass.panels.borrow_mut();
        if !split {
            panels.push(rect);
        }
        self.acrylic = if start.elapsed() < Duration::from_millis(300)
            || self.account.stage == Stage::Restore
        {
            false
        } else {
            self.system_blur.update(
                frame,
                &panels,
                if !self.prefs.wallpaper && self.prefs.frost {
                    self.prefs.blur.clamp(1, 48)
                } else {
                    0
                },
                self.prefs.curve as f32,
                ctx.pixels_per_point(),
            )
        };
        self.emoji.paint(ctx);
        present::shape(
            ctx,
            frame,
            if split { &panels } else { &[] },
            controls,
            player_rect,
            self.prefs.curve.min(40) as f32,
        );
        present::schedule(ctx, frame, rect);
        if split {
            return;
        }
        let overlay = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("edge")));
        overlay.rect_stroke(
            rect,
            12,
            Stroke::new(1.0_f32, white(49)),
            StrokeKind::Inside,
        );
    }
}

#[test]
fn pagination_and_refresh() {
    let rows = |start: i32, end: i32| {
        (start..end)
            .map(|id| Bubble {
                id,
                ..Default::default()
            })
            .collect::<Vec<_>>()
    };
    let mut old = rows(51, 101);
    merge(&mut old, rows(1, 51), 51);
    merge(&mut old, rows(52, 102), 0);
    assert_eq!(
        old.iter().map(|m| m.id).collect::<Vec<_>>(),
        (1..102).collect::<Vec<_>>()
    );
    merge(&mut old, vec![], 0);
    assert!(old.is_empty());
}

#[cfg(feature = "preview")]
impl Glasem {
    fn preview(&mut self, ctx: &Context) {
        let n = self.ticks / 12;
        if n >= 24 {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        self.prefs.layout = LayoutMode::all()[n.min(5)].0;
        self.settings = (6..9).contains(&n);
        if n >= 14 {
            self.account.call = None;
            self.settings = n == 14;
            self.prefs.layout = LayoutMode::Glasem;
            if n >= 22 {
                self.account.viewer = None;
                self.account.gifts.get_or_insert_with(gifts::Gallery::demo);
                if n == 23
                    && let Some(g) = &mut self.account.gifts
                {
                    g.preview_detail();
                }
            } else if n == 21 && self.account.viewer.is_none() {
                let picture = ColorImage::filled([960, 540], Color32::from_rgb(59, 92, 139));
                self.account.photos.insert(
                    (8, 2),
                    ctx.load_texture("sample", picture, TextureOptions::LINEAR),
                );
                self.open_photo(8, 2);
            } else if n == 20 {
                self.account.profile = None;
                self.account.selected = Some(8);
                self.account.chats[7].post_messages = true;
                for (mid, color) in [
                    (1, [63, 130, 148]),
                    (3, [175, 106, 82]),
                    (4, [100, 85, 144]),
                ] {
                    self.account.photos.entry((8, mid)).or_insert_with(|| {
                        ctx.load_texture(
                            "sample",
                            ColorImage::filled(
                                [80, 60],
                                Color32::from_rgb(color[0], color[1], color[2]),
                            ),
                            TextureOptions::LINEAR,
                        )
                    });
                }
                self.account.messages.insert(
                    8,
                    vec![
                        Bubble {
                            id: 1,
                            album: Some(1),
                            photo: true,
                            day: lang::t("Today", "Сегодня").into(),
                            time: "11:12".into(),
                            ..Default::default()
                        },
                        Bubble {
                            id: 3,
                            album: Some(1),
                            photo: true,
                            day: lang::t("Today", "Сегодня").into(),
                            ..Default::default()
                        },
                        Bubble {
                            id: 4,
                            album: Some(1),
                            photo: true,
                            day: lang::t("Today", "Сегодня").into(),
                            ..Default::default()
                        },
                        Bubble {
                            id: 2,
                            filename: Some("IMG_0321.PNG".into()),
                            bytes: Some(2138000),
                            photo: true,
                            own: true,
                            day: lang::t("Today", "Сегодня").into(),
                            time: "12:20".into(),
                            text: crate::lang::t("New channel post", "Новая публикация в канале")
                                .into(),
                            ..Default::default()
                        },
                    ],
                );
            } else if n == 19 {
                if let Some(card) = &mut self.account.profile {
                    card.expanded = false;
                }
            } else if (16..19).contains(&n) {
                if self.account.profile.is_none() {
                    self.open_profile(&self.account.chats[3].clone());
                }
                if let Some(card) = &mut self.account.profile {
                    card.expanded = true;
                    card.tab = [
                        gallery::Tab::Files,
                        gallery::Tab::Links,
                        gallery::Tab::Music,
                    ][n - 16];
                    card.items = gallery::samples(card.tab);
                }
            }
        } else if n >= 12 {
            self.account.profile = None;
            self.prefs.layout = LayoutMode::Glasem;
            self.account.call = Some(calls::preview(self.account.chats[0].id, n == 12));
        } else if n == 11 {
            self.account.qr = None;
            self.account.stage = Stage::Demo;
            if self.account.profile.is_none() {
                self.open_profile(&self.account.chats[0].clone());
            }
            if let Some(card) = &mut self.account.profile {
                card.edit = Some(("Алиса".into(), "Ким".into()));
            }
        } else if n >= 9 {
            self.account.stage = Stage::Login;
        }
        if n == 10 && self.account.qr.is_none() {
            self.account.qr = Some((
                qrcode::QrCode::new("GLASEM-OFFLINE-QR-PREVIEW-ONLY").unwrap(),
                i32::MAX,
            ));
        }
        self.tab = if n == 14 { 3 } else { n.saturating_sub(6) };
        if self.ticks % 12 == 9 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let eframe::egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(img) = image {
            let bytes = img
                .pixels
                .iter()
                .flat_map(|p| p.to_array())
                .collect::<Vec<_>>();
            image::save_buffer(
                format!("layout-{n}.png"),
                &bytes,
                img.width() as u32,
                img.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        self.ticks += 1;
        ctx.request_repaint_after(Duration::from_millis(32));
    }
}
#[cfg(test)]
fn test_app() -> Glasem {
    Glasem {
        emoji: Default::default(),
        link: Link {
            tx: tokio::sync::mpsc::unbounded_channel().0,
            rx: std::sync::mpsc::channel().1,
            ghost: Default::default(),
        },
        prefs: Settings::default(),
        account: Account::default(),
        glass: Default::default(),
        updater: Default::default(),
        compact: false,
        system_blur: Default::default(),
        tab: 0,
        pattern: None,
        settings: false,
        acrylic: true,
        pending: None,
        error: String::new(),
        next_sync: Instant::now(),
        ticks: 0,
        confirm_exit: false,
    }
}
#[test]
fn all_dialog_pages() {
    let ctx = Context::default();
    let mut app = test_app();
    let (send, recv) = std::sync::mpsc::channel();
    let (requests, mut responses) = tokio::sync::mpsc::unbounded_channel();
    app.link.rx = recv;
    app.link.tx = requests;
    app.account.stage = Stage::Chats;
    app.next_sync = Instant::now() + Duration::from_secs(60);
    let page = |a, b| {
        (a..=b)
            .map(|id| Chat {
                id,
                ..Default::default()
            })
            .collect::<Vec<_>>()
    };
    for (a, b, next, more) in [
        (1, 100, false, true),
        (100, 199, true, true),
        (200, 228, true, false),
    ] {
        send.send(Event::Dialogs(page(a, b), vec![], next, more))
            .unwrap();
        app.update_network(&ctx);
        assert_eq!(
            matches!(responses.try_recv(), Ok(Request::Dialogs(true))),
            more
        );
    }
    assert_eq!(app.account.chats.len(), 228);
    send.send(Event::Dialogs(page(1, 100), vec![], false, true))
        .unwrap();
    app.update_network(&ctx);
    assert_eq!(app.account.chats.len(), 228);
    assert!(responses.try_recv().is_err());
}
#[test]
fn profile_from_thread_header() {
    let ctx = Context::default();
    setup(&ctx);
    let mut app = test_app();
    app.demo();
    let pos = pos2(860., 111.);
    let button = |pressed| eframe::egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for events in [
        vec![],
        vec![],
        vec![eframe::egui::Event::PointerMoved(pos)],
        vec![button(true)],
        vec![button(false)],
        vec![],
    ] {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 822.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            TopBottomPanel::top("title")
                .show_separator_line(false)
                .frame(Frame::NONE.inner_margin(Margin::symmetric(8, 2)))
                .show(ctx, |ui| app.title(ui));
            app.workspace(ctx);
            app.profile_view(ctx);
        });
    }
    assert_eq!(app.account.profile.unwrap().chat.id, 1);
}

#[test]
fn channel_composer_and_own_posts() {
    let ctx = Context::default();
    setup(&ctx);
    let mut app = test_app();
    app.demo();
    app.account.selected = Some(8);
    app.account.messages.insert(
        8,
        vec![Bubble {
            id: 1,
            own: true,
            text: crate::lang::t("Admin post", "Пост администратора").into(),
            ..Default::default()
        }],
    );
    for allowed in [false, true] {
        app.account.chats[7].post_messages = allowed;
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.))),
                ..Default::default()
            },
            |ctx| app.thread(ctx),
        );
        let text = out
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Text(t) = &s.shape {
                    Some(t)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(
            text.iter()
                .any(|t| t.galley.text() == crate::lang::t("Post…", "Публикация…")),
            allowed
        );
        assert!(text.iter().any(|t| t.galley.text()
            == crate::lang::t("Admin post", "Пост администратора")
            && t.pos.x < 640.));
    }
}
#[test]
fn click_mention_and_load_visible_thumbnail() {
    let ctx = Context::default();
    setup(&ctx);
    let mut app = test_app();
    app.demo();
    app.account.stage = Stage::Chats;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.link.tx = tx;
    app.account.messages.insert(
        1,
        vec![Bubble {
            id: 31,
            text: "@televensi".into(),
            photo: true,
            ..Default::default()
        }],
    );
    let mut found = None;
    for step in 0..7 {
        let mut events = vec![];
        if let Some(pos) = found {
            events.push(eframe::egui::Event::PointerMoved(pos));
            if matches!(step, 4 | 5) {
                events.push(eframe::egui::Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: step == 4,
                    modifiers: Default::default(),
                });
            }
        }
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 822.))),
                events,
                ..Default::default()
            },
            |ctx| app.workspace(ctx),
        );
        for shape in out.shapes {
            if let Shape::Text(t) = shape.shape
                && t.galley.text() == "@televensi"
            {
                found = Some(t.pos + vec2(12., 8.));
            }
        }
    }
    assert!(matches!(rx.try_recv(), Ok(Request::Preview(1, 31))));
    assert!(rx.try_recv().is_err());
    assert_eq!(app.account.resolve.as_deref(), Some("televensi"));
}

#[test]
fn jumping_to_post_does_not_read_dialog() {
    let mut app = test_app();
    app.account.stage = Stage::Chats;
    app.prefs.ghost = false;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.link.tx = tx;
    app.account.global.jump = Some((53, 98));
    app.select(53);
    assert!(matches!(rx.try_recv(), Ok(Request::History(53, 0, false))));
    assert!(matches!(
        rx.try_recv(),
        Ok(Request::Browse(53, _, browse::Mode::Around(98)))
    ));
}
#[test]
fn render_compose_and_local_history() {
    let ctx = Context::default();
    setup(&ctx);
    let mut app = test_app();
    app.demo();
    app.prefs.keep_edits = true;
    app.prefs.keep_deleted = true;
    let mut m = Bubble {
        id: 5,
        text: "demo one".into(),
        retainable: true,
        ..Default::default()
    };
    app.account.archive.observe(1, &m, &app.prefs);
    m.text = "demo two".into();
    app.account.archive.observe(1, &m, &app.prefs);
    app.account.drafts.insert(
        1,
        Draft {
            text: "draft".into(),
            reply: Some(5),
            file: Some("text.txt".into()),
            ..Default::default()
        },
    );
    for (layout, _) in LayoutMode::all() {
        app.prefs.layout = layout;
        for size in [vec2(820., 615.), vec2(1200., 826.)] {
            for settings in [false, true] {
                app.settings = settings;
                if settings {
                    app.open_settings(11);
                }
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ctx| {
                        app.workspace(ctx);
                        if app.settings {
                            app.preferences(ctx);
                        }
                    },
                );
            }
        }
    }
    assert_eq!(app.account.drafts[&1].text, "draft");
}
