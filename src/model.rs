use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// Adapted from AyuGram Desktop, ayu/ayu_settings.cpp
// GhostModeAccountSettings::shouldSendWithoutSound (GPLv3).
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Silent {
    Never,
    #[default]
    InGhostMode,
    Always,
}
impl Silent {
    pub fn enabled(self, ghost: bool) -> bool {
        match self {
            Self::Never => false,
            Self::InGhostMode => ghost,
            Self::Always => true,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutMode {
    #[default]
    Glasem,
    Telegram,
    Mirror,
    Middle,
    Studio,
    Compact,
}
impl LayoutMode {
    pub fn all() -> [(Self, &'static str); 6] {
        [
            (Self::Glasem, "Glasem"),
            (Self::Telegram, "Telegram"),
            (Self::Mirror, crate::lang::t("Mirror", "Зеркало")),
            (Self::Middle, crate::lang::t("Center", "Центр")),
            (Self::Studio, crate::lang::t("Studio", "Студия")),
            (Self::Compact, crate::lang::t("Compact", "Компакт")),
        ]
    }
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub local_drafts: bool,
    pub notifications: crate::notify::Options,
    pub russian: bool,
    pub device: crate::devices::Choice,
    pub accent_rgb: [u8; 3],
    pub accent_alpha: u8,
    pub menu_color: [u8; 3],
    pub menu_alpha: u8,
    pub menu_blur: u8,
    pub edit_label: String,
    pub deleted_label: String,
    pub hide_stories: bool,
    pub incoming_calls: bool,
    pub filter_zalgo: bool,
    pub private_reactions: bool,
    pub group_reactions: bool,
    pub channel_reactions: bool,
    pub layout: LayoutMode,
    pub zoom: u8,
    pub curve: u8,
    pub column_width: u16,
    pub blur: u8,
    pub frost: bool,
    #[serde(rename = "static_wallpaper_opt_in")]
    pub wallpaper: bool,
    pub system_acrylic: bool,
    pub color: [u8; 3],
    pub tint: u8,
    pub auto: bool,
    pub beta_updates: bool,
    pub show_id: bool,
    pub seconds: bool,
    pub dim_deleted: bool,
    pub show_attach: bool,
    pub hide_all: bool,
    pub offline: bool,
    pub save_bots: bool,
    pub mark_after_send: bool,
    pub hide_unread: bool,
    pub no_webpage: bool,
    pub message_radius: u8,
    pub avatar_radius: u8,
    pub opacity: u8,
    pub ghost: bool,
    pub archive_excluded: std::collections::BTreeSet<i64>,
    pub ghost_chats: std::collections::BTreeSet<i64>,
    pub keep_deleted: bool,
    pub keep_edits: bool,
    pub silent: Silent,
    pub size: f32,
    pub streamer: bool,
    pub pattern: String,
    pub reversed: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            layout: LayoutMode::Glasem,
            column_width: 840,
            deleted_label: String::new(),
            hide_stories: false,
            menu_color: [21, 24, 32],
            menu_alpha: 204,
            menu_blur: 10,
            local_drafts: true,
            notifications: Default::default(),
            russian: false,
            device: Default::default(),
            accent_rgb: [115, 190, 255],
            accent_alpha: 90,
            edit_label: crate::lang::t("edited  ", "изм.  ").into(),
            incoming_calls: false,
            zoom: 90,
            curve: 16,
            blur: 14,
            frost: true,
            wallpaper: false,
            system_acrylic: false,
            color: [36, 72, 105],
            tint: 4,
            auto: false,
            beta_updates: false,
            show_id: false,
            seconds: false,
            dim_deleted: true,
            show_attach: true,
            hide_all: false,
            filter_zalgo: false,
            private_reactions: true,
            group_reactions: true,
            channel_reactions: true,
            offline: false,
            save_bots: false,
            mark_after_send: false,
            hide_unread: false,
            no_webpage: false,
            message_radius: 10,
            avatar_radius: 22,
            opacity: 40,
            ghost: false,
            ghost_chats: Default::default(),
            archive_excluded: Default::default(),
            keep_deleted: false,
            keep_edits: false,
            silent: Silent::default(),
            size: 15.,
            streamer: false,
            pattern: String::new(),
            reversed: false,
        }
    }
}

impl Chat {
    pub fn muted_at(&self, now: i64) -> bool {
        self.mute_until == i32::MAX || i64::from(self.mute_until) > now
    }
    pub fn muted(&self) -> bool {
        self.muted_at(chrono::Utc::now().timestamp())
    }
    pub fn toggle_mute(&self) -> i32 {
        if self.muted() { 0 } else { i32::MAX }
    }
}
#[derive(Clone, Default)]
pub struct Chat {
    pub read_through: i32,
    pub inbox_through: i32,
    pub last_id: i32,
    pub contact: bool,
    pub display_name: String,
    pub peer: Option<grammers_session::types::PeerRef>,
    pub phone: String,
    pub mute_until: i32,
    pub username: String,
    pub presence: crate::profile::Presence,
    pub verified: bool,
    pub own_dialog: bool,
    pub bot: bool,
    pub folders: Vec<usize>,
    pub pinned: bool,
    pub archived: bool,
    pub id: i64,
    pub name: String,
    pub preview: String,
    pub own: bool,
    pub time: String,
    pub unread: i32,
    pub group: bool,
    pub channel: bool,
    pub post_messages: bool,
    pub edit_messages: bool,
}
impl Chat {
    pub fn writable(&self) -> bool {
        !self.channel || self.post_messages
    }
    pub fn right_aligned(&self, own: bool) -> bool {
        own && !self.channel
    }
}
#[test]
fn channel_permissions_and_alignment() {
    let mut c = Chat {
        channel: true,
        ..Default::default()
    };
    assert!(!c.writable());
    c.edit_messages = true;
    assert!(!c.writable());
    c.post_messages = true;
    assert!(c.writable() && !c.right_aligned(true));
    assert!(Chat::default().right_aligned(true));
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Bubble {
    #[serde(skip)]
    pub concealed: bool,
    #[serde(skip)]
    pub meta: Option<Box<crate::details::Info>>,
    #[serde(skip)]
    pub sticker: Option<std::sync::Arc<crate::stickers::Card>>,
    #[serde(skip)]
    pub clip: Option<crate::cinema::Clip>,
    #[serde(skip)]
    pub selectable: bool,
    #[serde(skip)]
    pub entities: Vec<crate::links::Entity>,
    #[serde(skip)]
    pub poll: Option<Box<crate::polls::Poll>>,
    #[serde(skip)]
    pub audio: Option<Box<crate::audio::Audio>>,
    #[serde(skip)]
    pub gift: Option<Box<crate::gifts::Gift>>,
    #[serde(skip)]
    pub album: Option<i64>,
    #[serde(skip)]
    pub bytes: Option<usize>,
    #[serde(skip)]
    pub filename: Option<String>,
    #[serde(skip)]
    pub reactions: String,
    #[serde(default)]
    pub seconds: String,
    #[serde(default)]
    pub pinned: bool,
    pub retainable: bool,
    pub deleted: bool,
    pub id: i32,
    pub sender: String,
    pub own: bool,
    pub text: String,
    pub time: String,
    pub day: String,
    pub photo: bool,
    pub edited: bool,
    pub reply: Option<i32>,
}
#[derive(Default, Clone)]
pub struct Draft {
    pub spoiler: bool,
    pub sticker: Option<std::sync::Arc<crate::stickers::Card>>,
    pub marks: crate::rich::Marks,
    pub voice: Option<std::sync::Arc<crate::voice::Note>>,
    pub photos: Vec<PathBuf>,
    pub pasted: Option<std::sync::Arc<Vec<u8>>>,
    pub delay: u32,
    pub silent_once: bool,
    pub text: String,
    pub reply: Option<i32>,
    pub edit: Option<i32>,
    pub file: Option<PathBuf>,
}
impl Draft {
    pub fn has_attachment(&self) -> bool {
        self.sticker.is_some()
            || self.voice.is_some()
            || self.file.is_some()
            || !self.photos.is_empty()
            || self.pasted.is_some()
    }
    pub fn detach(&mut self) {
        self.file = None;
        self.photos.clear();
        self.spoiler = false;
        self.pasted = None;
        self.voice = None;
        self.sticker = None;
    }
    pub fn valid(&self) -> bool {
        (self.sticker.is_none()
            || (self.text.is_empty()
                && self.edit.is_none()
                && self.voice.is_none()
                && self.file.is_none()
                && self.photos.is_empty()
                && self.pasted.is_none()))
            && self.photos.len() <= 10
            && (self.photos.is_empty() || self.pasted.is_none())
            && (!self.spoiler || !self.photos.is_empty() || self.pasted.is_some())
            && self.marks.valid()
            && (!self.text.trim().is_empty() || self.has_attachment())
            && self.text.encode_utf16().count() <= if self.has_attachment() { 1024 } else { 4096 }
    }
}
impl Settings {
    pub fn ghost_for(&self, id: i64) -> bool {
        self.ghost || self.ghost_chats.contains(&id)
    }
    pub fn accent(&self) -> eframe::egui::Color32 {
        let [r, g, b] = self.accent_rgb;
        eframe::egui::Color32::from_rgba_unmultiplied(
            r,
            g,
            b,
            (self.accent_alpha.min(100) as u16 * 255 / 100) as u8,
        )
    }
    pub fn show_reactions(&self, chat: &Chat) -> bool {
        if chat.channel {
            self.channel_reactions
        } else if chat.group {
            self.group_reactions
        } else {
            self.private_reactions
        }
    }
    pub fn display<'a>(&self, text: &'a str) -> std::borrow::Cow<'a, str> {
        use std::sync::LazyLock;
        static STACK: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(r"[\p{Mn}\p{Me}&&[^\u{fe00}-\u{fe0f}]]{4,}").unwrap()
        });
        if self.filter_zalgo {
            STACK.replace_all(text, "")
        } else {
            text.into()
        }
    }
}
#[test]
fn display_preferences() {
    let mut prefs = Settings {
        filter_zalgo: true,
        group_reactions: false,
        ..Default::default()
    };
    let text = "Й и\u{306} ❤️ 👨‍👧 a\u{301}\u{301}\u{302}\u{303}";
    assert_eq!(prefs.display(text), "Й и\u{306} ❤️ 👨‍👧 a");
    prefs.filter_zalgo = false;
    assert_eq!(prefs.display(text), text);
    assert!(prefs.show_reactions(&Chat::default()));
    assert!(!prefs.show_reactions(&Chat {
        group: true,
        ..Default::default()
    }));
    assert!(prefs.show_reactions(&Chat {
        channel: true,
        ..Default::default()
    }));
}
pub fn snippet(text: &str, n: usize) -> String {
    let mut chars = text.chars();
    let mut line = chars
        .by_ref()
        .take(n)
        .collect::<String>()
        .replace(['\r', '\n'], " ");
    if chars.next().is_some() {
        line.push('…')
    }
    line
}

pub fn demo() -> (Vec<Chat>, Vec<Bubble>) {
    let rows = [
        ("Алиса Ким", "Тогда до встречи у воды!", "18:42", 0),
        ("Студия Север", "Лёша: Посмотрите свежий макет", "18:36", 3),
        ("Марк Серов", "Где брали эти объективы?", "17:58", 1),
        (
            crate::lang::t("Saved Messages", "Избранное"),
            "Идеи для поездки",
            "16:20",
            0,
        ),
        ("Кино по пятницам", "Вера: Беру билеты", "15:07", 0),
        ("Даша Волкова", "Спасибо за плейлист!", "14:22", 0),
        (
            "Кирилл Орлов",
            crate::lang::t("Photo", "Фотография"),
            crate::lang::t("yesterday", "вчера"),
            0,
        ),
        (
            "Город в кадре",
            "Ночная съёмка на набережной",
            crate::lang::t("yesterday", "вчера"),
            8,
        ),
    ];
    let chats = rows
        .iter()
        .enumerate()
        .map(|(i, &(name, preview, time, unread))| Chat {
            id: i as i64 + 1,
            read_through: if i == 0 { 5 } else { 0 },
            name: name.into(),
            preview: preview.into(),
            own: false,
            time: time.into(),
            unread,
            group: i == 1 || i == 4,
            channel: i == 7,
            own_dialog: i == 3,
            username: format!("demo_{}", i + 1),
            phone: if i == 0 {
                "12025550146".into()
            } else {
                String::new()
            },
            presence: if i == 0 {
                crate::profile::Presence::Online(i32::MAX)
            } else {
                crate::profile::Presence::Recently
            },
            ..Default::default()
        })
        .collect();
    let messages = [
        (false, "Привет! Ты сегодня с камерой?", "18:34"),
        (true, "Да, хочу поймать закат. А что?", "18:35"),
        (
            false,
            "Нашла место над заливом. Смотри, какой вид!",
            "18:36",
        ),
        (false, "", "18:37"),
        (true, "Красота! Буду там к семи.", "18:41"),
        (false, "Тогда до встречи у воды!", "18:42"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (own, text, time))| Bubble {
        id: i as i32 + 1,
        own,
        text: text.into(),
        time: time.into(),
        day: crate::lang::t("Today", "Сегодня").into(),
        photo: i == 3,
        reactions: if i == 3 {
            "❤  2     👍  1".into()
        } else {
            String::new()
        },
        ..Default::default()
    })
    .collect();
    (chats, messages)
}

#[test]
fn theme_settings_round_trip() {
    for (layout, _) in LayoutMode::all() {
        let prefs = Settings {
            layout,
            blur: 48,
            zoom: 70,
            tint: 80,
            curve: 0,
            ghost: true,
            ..Default::default()
        };
        let data = serde_json::to_vec(&prefs).unwrap();
        let loaded: Settings = serde_json::from_slice(&data).unwrap();
        assert_eq!(
            (
                loaded.layout,
                loaded.blur,
                loaded.zoom,
                loaded.tint,
                loaded.curve,
                loaded.ghost
            ),
            (layout, 48, 70, 80, 0, true)
        );
    }
    let old: Settings = serde_json::from_str(r#"{"ghost":true,"wallpaper":true}"#).unwrap();
    assert!(!old.wallpaper && old.frost);
    let previous: Settings = serde_json::from_str(r#"{"static_wallpaper":true,"blur":1}"#).unwrap();
    assert!(!previous.wallpaper);
    let selected: Settings = serde_json::from_str(r#"{"static_wallpaper_opt_in":true}"#).unwrap();
    assert!(selected.wallpaper);
    assert!(old.ghost && !old.auto && !old.keep_deleted);
}
#[test]
fn silent_policy() {
    for (mode, normal, ghost) in [
        (Silent::Never, false, false),
        (Silent::InGhostMode, false, true),
        (Silent::Always, true, true),
    ] {
        assert_eq!(mode.enabled(false), normal);
        assert_eq!(mode.enabled(true), ghost);
    }
}
#[test]
fn draft_limits() {
    assert!(!Draft::default().valid());
    let mut d = Draft {
        text: "😄".repeat(2048),
        ..Default::default()
    };
    assert!(d.valid());
    d.text.push('я');
    assert!(!d.valid());
    assert_eq!(snippet("Привет\nмир", 7), "Привет …");
}

// Adapted from Radolyn's AyuGram Desktop filters_controller.cpp (2026).
// Empty messages and outgoing messages are always visible.
pub fn compile(pattern: &str) -> Option<regex::Regex> {
    if pattern.is_empty() {
        return None;
    }
    regex::RegexBuilder::new(pattern)
        .case_insensitive(true)
        .size_limit(1024 * 1024)
        .build()
        .ok()
}
pub fn filtered(pattern: Option<&regex::Regex>, reversed: bool, own: bool, text: &str) -> bool {
    !own && !text.is_empty() && pattern.is_some_and(|p| p.is_match(text) != reversed)
}
#[test]
fn filter_semantics() {
    let re = compile("реклама|акция");
    let hide = |reverse, own, text| filtered(re.as_ref(), reverse, own, text);
    assert!(hide(false, false, "Реклама"));
    assert!(!hide(false, true, "Акция"));
    assert!(hide(true, false, "Привет"));
    assert!(!hide(true, false, ""));
    assert!(!filtered(compile("[").as_ref(), true, false, "текст"));
}
