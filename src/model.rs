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
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub opacity: u8,
    pub ghost: bool,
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
            opacity: 31,
            ghost: false,
            keep_deleted: false,
            keep_edits: false,
            silent: Silent::default(),
            size: 16.,
            streamer: false,
            pattern: String::new(),
            reversed: false,
        }
    }
}

#[derive(Clone, Default)]
pub struct Chat {
    pub id: i64,
    pub name: String,
    pub preview: String,
    pub own: bool,
    pub time: String,
    pub unread: i32,
    pub group: bool,
    pub channel: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Bubble {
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
    pub text: String,
    pub reply: Option<i32>,
    pub edit: Option<i32>,
    pub file: Option<PathBuf>,
}
impl Draft {
    pub fn valid(&self) -> bool {
        (!self.text.trim().is_empty() || self.file.is_some())
            && self.text.encode_utf16().count() <= if self.file.is_some() { 1024 } else { 4096 }
    }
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
        ("Избранное", "Идеи для поездки", "16:20", 0),
        ("Кино по пятницам", "Вера: Беру билеты", "15:07", 0),
        ("Даша Волкова", "Спасибо за плейлист!", "14:22", 0),
        ("Кирилл Орлов", "Фотография", "вчера", 0),
        ("Город в кадре", "Ночная съёмка на набережной", "вчера", 8),
    ];
    let chats = rows
        .iter()
        .enumerate()
        .map(|(i, &(name, preview, time, unread))| Chat {
            id: i as i64 + 1,
            name: name.into(),
            preview: preview.into(),
            own: false,
            time: time.into(),
            unread,
            group: i == 1 || i == 4,
            channel: i == 7,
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
        day: "Сегодня".into(),
        photo: i == 3,
        ..Default::default()
    })
    .collect();
    (chats, messages)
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
