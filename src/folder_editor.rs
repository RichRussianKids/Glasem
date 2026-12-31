//! Personal Telegram folders. Compare the server copy before saving to avoid
//! overwriting changes from another device. Shared lists stay read-only here.
use super::*;
use crate::lang::t;
use anyhow::{Context as _, Result, ensure};
use grammers_client::{Client, tl};
use grammers_session::types::PeerRef;
use std::collections::BTreeMap;
use tl::{
    enums::{DialogFilter as Entry, InputPeer},
    types::DialogFilter as Filter,
};

pub enum Job {
    Load(usize),
    Save(Box<Editor>),
    Delete(Box<Filter>),
}
pub enum Reply {
    Loaded(Box<Editor>),
    Updated,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Auto,
    Include,
    Exclude,
}
#[derive(Clone)]
pub struct Editor {
    original: Option<Filter>,
    filter: Filter,
    name: String,
    query: String,
    overrides: BTreeMap<i64, Rule>,
    confirm: bool,
}
fn title(s: String) -> tl::enums::TextWithEntities {
    tl::types::TextWithEntities {
        text: s,
        entities: vec![],
    }
    .into()
}
fn label_of(f: &Filter) -> &str {
    let tl::enums::TextWithEntities::Entities(value) = &f.title;
    &value.text
}
fn has_entries(f: &Filter) -> bool {
    f.contacts
        || f.non_contacts
        || f.bots
        || f.groups
        || f.broadcasts
        || !f.pinned_peers.is_empty()
        || !f.include_peers.is_empty()
}
fn key(p: &InputPeer) -> Option<i64> {
    if matches!(p, InputPeer::Empty | InputPeer::PeerSelf) {
        None
    } else {
        PeerRef::from(p).id.bot_api_dialog_id()
    }
}
fn next_id(filters: &[Entry]) -> Option<i32> {
    (2..=255).find(|id| {
        !filters.iter().any(|entry| match entry {
            Entry::Filter(f) => f.id == *id,
            Entry::Chatlist(f) => f.id == *id,
            Entry::Default => false,
        })
    })
}
fn existing(filters: &[Entry], id: i32) -> Result<&Filter> {
    filters
        .iter()
        .find_map(|e| match e {
            Entry::Filter(f) if f.id == id => Some(f),
            _ => None,
        })
        .context(t(
            "Only your personal folders can be edited. Check that the folder still exists.",
            "Доступны только личные папки. Проверьте, что папка ещё существует.",
        ))
}
fn unchanged(filters: &[Entry], original: &Filter) -> Result<()> {
    ensure!(
        existing(filters, original.id)? == original,
        t(
            "This folder changed elsewhere. Reopen it before saving.",
            "Папка изменилась на другом устройстве. Откройте её заново."
        )
    );
    Ok(())
}
impl Editor {
    pub(crate) fn new() -> Self {
        Self {
            original: None,
            name: String::new(),
            query: String::new(),
            confirm: false,
            overrides: Default::default(),
            filter: Filter {
                id: 0,
                title: title(String::new()),
                emoticon: None,
                color: None,
                title_noanimate: false,
                contacts: false,
                non_contacts: false,
                groups: false,
                broadcasts: false,
                bots: false,
                exclude_muted: false,
                exclude_read: false,
                exclude_archived: false,
                pinned_peers: vec![],
                include_peers: vec![],
                exclude_peers: vec![],
            },
        }
    }
    fn edit(f: &Filter) -> Self {
        Self {
            original: Some(f.clone()),
            filter: f.clone(),
            name: label_of(f).to_owned(),
            ..Self::new()
        }
    }
    fn initial(&self, id: i64) -> Rule {
        if self.filter.include_peers.iter().any(|p| key(p) == Some(id)) {
            Rule::Include
        } else if self.filter.exclude_peers.iter().any(|p| key(p) == Some(id)) {
            Rule::Exclude
        } else {
            Rule::Auto
        }
    }
    fn valid(&self) -> bool {
        let text = self.name.trim();
        let same = self.original.is_some() && text == label_of(&self.filter);
        !text.is_empty()
            && (same || text.encode_utf16().count() <= 12)
            && !text.contains(char::is_control)
            && (has_entries(&self.filter) || self.overrides.values().any(|r| *r == Rule::Include))
    }
    fn build(mut self, filters: &[Entry], peers: &HashMap<i64, PeerRef>) -> Result<Filter> {
        ensure!(
            self.valid(),
            t(
                "Give this folder a name and at least one chat or category.",
                "Укажите название и выберите хотя бы один чат или категорию."
            )
        );
        if let Some(old) = &self.original {
            unchanged(filters, old)?;
        } else {
            self.filter.id =
                next_id(filters).context(t("No free folder ID", "Нет свободного ID папки"))?;
        }
        let name = self.name.trim();
        if name != label_of(&self.filter) {
            self.filter.title = title(name.to_string());
        }
        for (id, rule) in self.overrides {
            let peer = peers.get(&id).context(t(
                "Refresh chats and try again",
                "Обновите список чатов и повторите",
            ))?;
            ensure!(
                !self.filter.pinned_peers.iter().any(|p| key(p) == Some(id)),
                "Pinned peer"
            );
            self.filter.include_peers.retain(|p| key(p) != Some(id));
            self.filter.exclude_peers.retain(|p| key(p) != Some(id));
            match rule {
                Rule::Auto => {}
                Rule::Include => self.filter.include_peers.push((*peer).into()),
                Rule::Exclude => self.filter.exclude_peers.push((*peer).into()),
            }
        }
        ensure!(
            has_entries(&self.filter),
            t(
                "Choose at least one chat or category",
                "Выберите хотя бы один чат или категорию"
            )
        );
        Ok(self.filter)
    }
}
pub async fn perform(c: Client, peers: &HashMap<i64, PeerRef>, job: Job) -> Result<Reply> {
    let tl::enums::messages::DialogFilters::Filters(list) = c
        .invoke(&tl::functions::messages::GetDialogFilters {})
        .await?;
    let (id, filter) = match job {
        Job::Load(key) => {
            let id = i32::try_from(key.checked_sub(100).context("Folder ID")?)?;
            let old = existing(&list.filters, id)?;
            return Ok(Reply::Loaded(Box::new(Editor::edit(old))));
        }
        Job::Delete(old) => {
            unchanged(&list.filters, &old)?;
            (old.id, None)
        }
        Job::Save(editor) => {
            let f = editor.build(&list.filters, peers)?;
            (f.id, Some(Entry::Filter(f)))
        }
    };
    ensure!(
        c.invoke(&tl::functions::messages::UpdateDialogFilter { id, filter })
            .await?,
        t(
            "Telegram did not confirm the change",
            "Telegram не подтвердил изменение"
        )
    );
    Ok(Reply::Updated)
}
fn draw(editor: &mut Editor, ui: &mut Ui, chats: &[Chat], close: &mut bool) -> Option<Job> {
    let mut job = None;
    if editor.confirm
        && let Some(f) = &editor.original
    {
        ui.heading(t("Delete this folder?", "Удалить папку?"));
        ui.strong(label_of(f));
        ui.label(t(
            "This removes the folder on every device. Chats and messages stay in Telegram.",
            "Папка исчезнет на всех устройствах. Чаты и сообщения останутся в Telegram.",
        ));
        ui.horizontal(|ui| {
            if ui.button(t("Cancel", "Отмена")).clicked() {
                editor.confirm = false;
            }
            if ui
                .button(
                    RichText::new(t("Delete folder", "Удалить папку")).color(Color32::LIGHT_RED),
                )
                .clicked()
            {
                job = Some(Job::Delete(Box::new(f.clone())));
            }
        });
        return job;
    }
    ui.horizontal(|ui| {
        if icon(ui, "left", t("Back", "Назад"), false) {
            *close = true;
        }
        ui.strong(if editor.original.is_none() {
            t("New folder", "Новая папка")
        } else {
            t("Edit folder", "Изменить папку")
        });
    });
    ui.add(
        TextEdit::singleline(&mut editor.name)
            .hint_text(t("Name", "Название"))
            .char_limit(12)
            .desired_width(f32::INFINITY),
    );
    if editor.name.encode_utf16().count() > 12 && editor.name != label_of(&editor.filter) {
        ui.weak(t(
            "Shorten the name. Some emoji take two positions.",
            "Сократите название. Некоторые эмодзи занимают две позиции.",
        ));
    }
    let f = &mut editor.filter;
    ui.strong(t("Include", "Включить"));
    ui.horizontal_wrapped(|ui| {
        for (value, name) in [
            (&mut f.contacts, t("Contacts", "Контакты")),
            (&mut f.non_contacts, t("Non-contacts", "Не контакты")),
            (&mut f.groups, t("Groups", "Группы")),
            (&mut f.broadcasts, t("Channels", "Каналы")),
            (&mut f.bots, t("Bots", "Боты")),
        ] {
            if ui.selectable_label(*value, name).clicked() {
                *value = !*value;
            }
        }
    });
    ui.strong(t("Exclude", "Исключить"));
    ui.horizontal_wrapped(|ui| {
        for (value, name) in [
            (&mut f.exclude_muted, t("Muted", "Без звука")),
            (&mut f.exclude_read, t("Read", "Прочитанные")),
            (&mut f.exclude_archived, t("Archived", "Архив")),
        ] {
            if ui.selectable_label(*value, name).clicked() {
                *value = !*value;
            }
        }
    });
    ui.separator();
    ui.strong(t("Exceptions", "Исключения"));
    ui.add(
        TextEdit::singleline(&mut editor.query)
            .hint_text(t("Search chats", "Поиск чатов"))
            .desired_width(f32::INFINITY),
    );
    let query = editor.query.trim().to_lowercase();
    ScrollArea::vertical()
        .id_salt("folder-exceptions")
        .max_height(163.)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for c in chats
                .iter()
                .filter(|c| !c.own_dialog && (query.is_empty() || global::matches(c, &query)))
            {
                let id = c.id;
                let pinned = editor
                    .filter
                    .pinned_peers
                    .iter()
                    .any(|p| key(p) == Some(id));
                let original = editor.initial(id);
                let mode = editor.overrides.get(&id).copied().unwrap_or(original);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        vec2((ui.available_width() - 118.).max(60.), 25.),
                        Label::new(&c.name).truncate(),
                    );
                    if pinned {
                        ui.weak(t("Pinned", "Закреплён"));
                        return;
                    }
                    let mut after = mode;
                    ComboBox::from_id_salt(("rule", id))
                        .width(95.)
                        .selected_text(mode.name())
                        .show_ui(ui, |ui| {
                            for option in [Rule::Auto, Rule::Include, Rule::Exclude] {
                                ui.selectable_value(&mut after, option, option.name());
                            }
                        });
                    if mode != after {
                        if original == after {
                            editor.overrides.remove(&id);
                        } else {
                            editor.overrides.insert(id, after);
                        }
                    }
                });
            }
        });
    ui.weak(t(
        "Auto follows the categories above. Changes sync via Telegram.",
        "Авто следует правилам выше. Изменения синхронизируются через Telegram.",
    ));
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                editor.valid(),
                Button::new(t("Save folder", "Сохранить папку")).corner_radius(10),
            )
            .clicked()
        {
            job = Some(Job::Save(Box::new(editor.clone())));
        }
        if editor.original.is_some()
            && ui
                .button(RichText::new(t("Delete…", "Удалить…")).color(Color32::LIGHT_RED))
                .clicked()
        {
            editor.confirm = true;
        }
    });
    job
}
impl Rule {
    fn name(self) -> &'static str {
        match self {
            Self::Auto => t("Auto", "Авто"),
            Self::Include => t("Always", "Всегда"),
            Self::Exclude => t("Never", "Никогда"),
        }
    }
}
impl Glasem {
    pub fn folder_editor(&mut self, ui: &mut Ui) {
        let enabled = self.pending.is_none() && self.account.stage == Stage::Chats;
        let mut job = None;
        let mut close = false;
        if let Some(editor) = &mut self.account.folder_editor {
            ui.add_enabled_ui(enabled, |ui| {
                job = draw(editor, ui, &self.account.chats, &mut close);
            });
        } else {
            if ui
                .add_enabled(enabled, Button::new(t("New folder", "Новая папка")))
                .clicked()
            {
                self.account.folder_editor = Some(Box::new(Editor::new()));
            }
            ui.weak(t(
                "Personal folders can be edited. Shared folders open for viewing.",
                "Изменять можно личные папки. Общие доступны для просмотра.",
            ));
            for (id, name) in &self.account.folders {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 50.).max(75.);
                    if ui
                        .add_sized(
                            vec2(width, 34.),
                            Button::new(name)
                                .truncate()
                                .selected(self.account.filter == *id),
                        )
                        .clicked()
                    {
                        self.account.filter = *id;
                        self.account.query.clear();
                        self.settings = false;
                    }
                    ui.add_enabled_ui(enabled, |ui| {
                        if icon(ui, "edit", t("Edit folder", "Изменить папку"), false)
                        {
                            job = Some(Job::Load(*id));
                        }
                    });
                });
            }
        }
        if close {
            self.account.folder_editor = None;
        }
        if let Some(action) = job {
            self.request(Request::Folders(action));
        }
    }
    pub fn folder_result(&mut self, response: Reply) {
        match response {
            Reply::Loaded(editor) => self.account.folder_editor = Some(editor),
            Reply::Updated => {
                self.account.folder_editor = None;
                self.account.listed = false;
                self.account.notice =
                    Some((Instant::now(), t("Folders updated", "Папки обновлены")));
                self.refresh();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn person(id: i64) -> InputPeer {
        tl::types::InputPeerUser {
            user_id: id,
            access_hash: 42,
        }
        .into()
    }
    #[test]
    fn new_folder_skips_existing_and_default_ids() {
        let mut old = Editor::new().filter;
        old.id = 2;
        let mut edit = Editor::new();
        edit.name = "Cats".into();
        assert!(!edit.valid());
        edit.overrides.insert(88, Rule::Include);
        let doc = edit
            .build(
                &[Entry::Default, Entry::Filter(old)],
                &HashMap::from([(88, PeerRef::from(person(88)))]),
            )
            .unwrap();
        assert_eq!(doc.id, 3);
        assert_eq!(label_of(&doc), "Cats");
        assert_eq!(doc.include_peers, vec![person(88)]);
    }
    #[test]
    fn preserves_pins_and_detects_concurrent_changes() {
        let mut f = Editor::new().filter;
        f.id = 5;
        f.groups = true;
        f.title = title("My chats".into());
        f.color = Some(3);
        f.pinned_peers.push(person(7));
        f.include_peers.push(person(10));
        let peers = HashMap::from([(10, PeerRef::from(person(10)))]);
        let mut edit = Editor::edit(&f);
        edit.overrides.insert(10, Rule::Exclude);
        edit.name = "News".into();
        let data = edit
            .clone()
            .build(&[Entry::Filter(f.clone())], &peers)
            .unwrap();
        assert_eq!(data.pinned_peers, f.pinned_peers);
        assert_eq!(data.color, f.color);
        assert!(data.include_peers.is_empty());
        assert_eq!(data.exclude_peers, vec![person(10)]);
        assert!(edit.clone().build(&[], &peers).is_err());
        f.contacts = true;
        assert!(edit.build(&[Entry::Filter(f)], &peers).is_err());
    }
    #[test]
    fn folder_editor_draws_without_telegram() {
        let mut app = test_app();
        app.demo();
        app.account.folder_editor = Some(Box::new(Editor::new()));
        let ctx = eframe::egui::Context::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let region = Rect::from_min_size(ui.cursor().min, vec2(334., 640.));
                let editor = ui.scope_builder(UiBuilder::new().max_rect(region), |ui| {
                    ui.set_width(region.width());
                    app.folder_editor(ui);
                });
                let r = editor.response.rect;
                assert!(
                    r.width() <= region.width() + 1.,
                    "Folder content overflow {r:?} / {region:?}"
                );
            });
        });
    }
}
