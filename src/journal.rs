use super::*;
use crate::{
    art::*,
    lang::t,
    model::{Chat, Settings, filtered},
};
use eframe::egui::*;

#[derive(Default, Copy, Clone, PartialEq)]
enum Kind {
    #[default]
    All,
    Deleted,
    Edited,
}
#[derive(Default)]
pub struct Journal {
    pub forgotten: Option<(i64, i32)>,
    query: String,
    kind: Kind,
    chat: Option<i64>,
    limit: usize,
    confirm: Option<(i64, i32)>,
}
impl Journal {
    pub fn for_chat(chat: Option<i64>) -> Self {
        Self {
            chat,
            limit: 24,
            ..Default::default()
        }
    }
}
impl Record {
    fn matches(&self, kind: Kind, q: &str, name: &str) -> bool {
        if !self.row.retainable || (!self.row.deleted && self.edits.is_empty()) {
            return false;
        }
        if kind == Kind::Deleted && !self.row.deleted
            || kind == Kind::Edited && self.edits.is_empty()
        {
            return false;
        }
        q.is_empty()
            || [name, &self.row.sender, &self.row.text, &self.row.day]
                .into_iter()
                .chain(self.edits.iter().map(String::as_str))
                .any(|s| s.to_lowercase().contains(q))
    }
}
fn version(ui: &mut Ui, body: &str) {
    ui.horizontal_top(|ui| {
        let width = (ui.available_width() - 42.).max(40.);
        ui.add_sized([width, 20.], Label::new(body).wrap().selectable(true));
        if icon(ui, "copy", t("Copy text", "Копировать текст"), false) {
            ui.ctx().copy_text(body.to_owned());
        }
    });
}
impl Archive {
    pub fn journal(
        &mut self,
        ui: &mut Ui,
        state: &mut Journal,
        chats: &[Chat],
        prefs: &Settings,
        pattern: Option<&regex::Regex>,
    ) -> Option<(i64, i32)> {
        if prefs.streamer {
            ui.weak(t(
                "Turn off preview hiding to view local history.",
                "Отключите скрытие превью, чтобы открыть локальную историю.",
            ));
            return None;
        }
        let names: std::collections::HashMap<_, _> = chats.iter().map(|c| (c.id, c)).collect();
        if let Some(chat) = state.chat {
            ui.horizontal(|ui| {
                if icon(ui, "close", t("All chats", "Все чаты"), false) {
                    state.chat = None;
                }
                if let Some(c) = names.get(&chat) {
                    ui.strong(&c.name);
                }
            });
        }
        if ui
            .add(
                TextEdit::singleline(&mut state.query)
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 8))
                    .hint_text(t("Chat, sender or text", "Чат, отправитель или текст")),
            )
            .changed()
        {
            state.limit = 24;
            state.confirm = None;
        }
        ui.horizontal(|ui| {
            for (k, name) in [
                (Kind::All, t("All", "Все")),
                (Kind::Deleted, t("Deleted", "Удалённые")),
                (Kind::Edited, t("Edited", "Изменённые")),
            ] {
                if ui.selectable_value(&mut state.kind, k, name).changed() {
                    state.limit = 24;
                    state.confirm = None;
                }
            }
        });
        let q = state.query.trim().to_lowercase();
        let mut jump = None;
        let mut forget = None;
        let mut count = 0;
        for r in self.records.iter().rev() {
            if state.chat.is_some_and(|id| id != r.chat) {
                continue;
            }
            let chat = names.get(&r.chat);
            if !prefs.save_bots && chat.is_some_and(|c| c.bot) {
                continue;
            }
            let name = chat.map_or_else(|| format!("#{}", r.chat), |c| c.name.clone());
            if !r.matches(state.kind, &q, &name)
                || filtered(pattern, prefs.reversed, r.row.own, &r.row.text)
            {
                continue;
            }
            count += 1;
            if count > state.limit.max(24) {
                continue;
            }
            let key = (r.chat, r.row.id);
            ui.push_id(key, |ui| {
                Frame::NONE
                    .corner_radius(15)
                    .fill(white(13))
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(Label::new(RichText::new(name).strong().size(15.)).truncate());
                        ui.horizontal(|ui| {
                            let (status, color) = if r.row.deleted {
                                (t("Deleted", "Удалено"), Color32::from_rgb(255, 154, 144))
                            } else {
                                (t("Edited", "Изменено"), prefs.accent())
                            };
                            ui.colored_label(color, status);
                            ui.weak(format!("{}  {}", r.row.day, r.row.time));
                        });
                        if !r.row.sender.is_empty() {
                            ui.small(&r.row.sender);
                        }
                        version(ui, &r.row.text);
                        if !r.edits.is_empty() {
                            ui.collapsing(
                                format!(
                                    "{} · {}",
                                    t("Earlier versions", "Ранние версии"),
                                    r.edits.len()
                                ),
                                |ui| {
                                    for old in r.edits.iter().rev() {
                                        if !filtered(pattern, prefs.reversed, r.row.own, old) {
                                            ui.separator();
                                            version(ui, old);
                                        }
                                    }
                                },
                            );
                        }
                        ui.horizontal(|ui| {
                            if state.confirm == Some(key) {
                                if ui.button(t("Cancel", "Отмена")).clicked() {
                                    state.confirm = None;
                                }
                                if ui
                                    .button(
                                        RichText::new(t("Remove locally", "Удалить с ПК"))
                                            .color(Color32::LIGHT_RED),
                                    )
                                    .clicked()
                                {
                                    forget = Some(key);
                                    state.confirm = None;
                                }
                            } else {
                                if chat.is_some()
                                    && !r.row.deleted
                                    && ui.button(t("Show in chat", "Показать в чате")).clicked()
                                {
                                    jump = Some(key);
                                }
                                if ui.small_button(t("Forget copy", "Убрать копию")).clicked()
                                {
                                    state.confirm = Some(key);
                                }
                            }
                        });
                    });
            });
        }
        if count == 0 {
            ui.weak(t("No local copies found. Enable retention in AyuGram settings before messages change.","Копий нет. Включите сохранение в настройках AyuGram до изменения сообщений."));
        } else if count > state.limit.max(24) && ui.button(t("Show more", "Показать ещё")).clicked()
        {
            state.limit = state.limit.max(24) + 24;
        }
        if let Some((chat, mid)) = forget {
            state.forgotten = Some((chat, mid));
            self.records.retain(|r| r.chat != chat || r.row.id != mid);
            self.dirty = true;
        }
        jump
    }
}
#[test]
fn journal_filters_and_find_previous() {
    let mut r = Record {
        row: Bubble {
            text: "new".into(),
            retainable: true,
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(!r.matches(Kind::All, "", ""));
    r.edits.push_back("Earlier version".into());
    assert!(r.matches(Kind::Edited, "earlier", ""));
    assert!(!r.matches(Kind::Deleted, "", ""));
    r.row.deleted = true;
    assert!(r.matches(Kind::Deleted, "пример", "Пример"));
    r.row.retainable = false;
    assert!(!r.matches(Kind::All, "", ""));
}
