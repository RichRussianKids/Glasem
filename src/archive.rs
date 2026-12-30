//! Account-scoped text retention. A missing row on a page is never evidence of deletion.
use crate::{
    model::{Bubble, Settings},
    storage,
};
use anyhow::Result;
use grammers_session::types::{PeerId, PeerKind};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[path = "journal.rs"]
mod journal;
pub use journal::Journal;
#[derive(Default, Serialize, Deserialize)]
struct Record {
    chat: i64,
    row: Bubble,
    edits: VecDeque<String>,
}

#[derive(Default)]
pub struct Archive {
    account: Option<i64>,
    records: VecDeque<Record>,
    dirty: bool,
}
pub fn channel(chat: i64) -> Option<i64> {
    PeerId::from_bot_api_dialog_id(chat)
        .filter(|p| p.kind() == PeerKind::Channel)
        .and_then(|p| p.bare_id())
}
impl Archive {
    pub fn open(id: i64) -> Result<Self> {
        let file = storage::path(&format!("history-{id}.bin"))?;
        let records = if file.try_exists()? {
            serde_json::from_slice(&storage::dpapi(std::fs::read(file)?, false)?)?
        } else {
            VecDeque::new()
        };
        Ok(Self {
            account: Some(id),
            records,
            dirty: false,
        })
    }
    pub fn flush(&mut self) -> Result<()> {
        let Some(id) = self.account else {
            return Ok(());
        };
        if !self.dirty {
            return Ok(());
        }
        let file = storage::path(&format!("history-{id}.bin"))?;
        let saved: Vec<_> = self
            .records
            .iter()
            .filter(|r| r.row.deleted || !r.edits.is_empty())
            .collect();
        if saved.is_empty() {
            if file.try_exists()? {
                std::fs::remove_file(file)?;
            }
        } else {
            let temp = file.with_extension("tmp");
            let data = storage::dpapi(serde_json::to_vec(&saved)?, true)?;
            std::fs::write(&temp, data)?;
            std::fs::rename(temp, file)?;
        }
        self.dirty = false;
        Ok(())
    }
    pub fn apply(&mut self, p: &Settings) {
        self.records.retain_mut(|r| {
            if p.archive_excluded.contains(&r.chat) {
                return false;
            }
            if !p.keep_edits {
                r.edits.clear()
            }
            if r.row.deleted {
                p.keep_deleted
            } else {
                p.keep_deleted || p.keep_edits
            }
        });
        self.dirty = true;
    }
    pub fn observe(&mut self, chat: i64, m: &Bubble, p: &Settings) {
        if p.archive_excluded.contains(&chat) || !(p.keep_deleted || p.keep_edits) {
            return;
        }
        let index = self
            .records
            .iter()
            .position(|r| r.chat == chat && r.row.id == m.id);
        if !m.retainable {
            if let Some(i) = index {
                self.records.remove(i);
                self.dirty = true;
            }
            return;
        }
        let mut edits = VecDeque::new();
        if let Some(i) = index {
            let prev = &self.records[i];
            if prev.row.deleted || prev.row.text == m.text {
                return;
            }
            let prev = self.records.remove(i).unwrap();
            if p.keep_edits {
                edits = prev.edits;
                edits.push_back(prev.row.text);
                if edits.len() > 10 {
                    edits.pop_front();
                }
            }
        }
        self.dirty |= !edits.is_empty();
        self.records.push_back(Record {
            chat,
            row: m.clone(),
            edits,
        });
        if self.records.len() > 1000
            && let Some(old) = self.records.pop_front()
        {
            self.dirty |= old.row.deleted || !old.edits.is_empty();
        }
    }
    pub fn remove(&mut self, scope: Option<i64>, ids: &[i32], keep: bool) {
        self.records.retain_mut(|r| {
            if channel(r.chat) != scope || !ids.contains(&r.row.id) {
                return true;
            }
            self.dirty = true;
            r.row.deleted = true;
            keep
        });
    }
    pub fn decorate(&self, chat: i64, rows: &mut Vec<Bubble>, exhausted: bool) {
        let first = rows.first().map_or(0, |m| m.id);
        for r in &self.records {
            if r.chat == chat && r.row.deleted && (exhausted || r.row.id >= first) {
                rows.retain(|m| m.id != r.row.id);
                rows.push(r.row.clone());
            }
        }
        rows.sort_by_key(|m| m.id);
    }
    pub fn edits(&self, chat: i64, id: i32) -> Option<&VecDeque<String>> {
        self.records
            .iter()
            .find(|r| r.chat == chat && r.row.id == id && !r.edits.is_empty())
            .map(|r| &r.edits)
    }
    pub fn matches(chat: i64, scope: Option<i64>) -> bool {
        channel(chat) == scope
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(text: &str) -> Bubble {
        Bubble {
            id: 8,
            text: text.into(),
            retainable: true,
            ..Default::default()
        }
    }
    #[test]
    fn only_confirmed_deletes_in_the_correct_scope() {
        let mut a = Archive::default();
        let p = Settings {
            keep_deleted: true,
            ..Default::default()
        };
        let group = PeerId::channel(10).unwrap().bot_api_dialog_id().unwrap();
        for chat in [group, 44] {
            a.observe(chat, &row("hello"), &p);
        }
        let mut v = vec![];
        a.decorate(group, &mut v, true);
        assert!(v.is_empty());
        a.remove(None, &[8], true);
        a.decorate(group, &mut v, true);
        assert!(v.is_empty());
        a.decorate(44, &mut v, true);
        assert!(v[0].deleted);
        a.remove(Some(10), &[8], true);
        a.decorate(group, &mut v, true);
        assert_eq!(v.len(), 1);
    }
    #[test]
    fn edits_are_opt_in_and_deduplicated() {
        let mut a = Archive::default();
        a.observe(1, &row("ignored"), &Settings::default());
        let p = Settings {
            keep_edits: true,
            ..Default::default()
        };
        for s in ["a", "b", "b", "c"] {
            a.observe(1, &row(s), &p);
        }
        assert_eq!(a.edits(1, 8).unwrap().len(), 2);
        a.apply(&Settings::default());
        assert!(a.records.is_empty());
    }
    #[test]
    fn excluded_chat_purges_only_its_history() {
        let mut a = Archive::default();
        let mut p = Settings {
            keep_edits: true,
            keep_deleted: true,
            ..Default::default()
        };
        for id in [5, 6] {
            a.observe(id, &row("first"), &p);
            a.observe(id, &row("second"), &p);
        }
        p.archive_excluded.insert(5);
        a.apply(&p);
        a.observe(5, &row("third"), &p);
        assert!(a.records.iter().all(|r| r.chat == 6));
        assert_eq!(a.edits(6, 8).unwrap().len(), 1);
        p.archive_excluded.clear();
        a.observe(5, &row("new"), &p);
        assert_eq!(a.records.len(), 2);
    }
    #[test]
    fn protected_content_is_not_archived() {
        let mut a = Archive::default();
        a.observe(
            1,
            &Bubble {
                retainable: false,
                ..row("private")
            },
            &Settings {
                keep_deleted: true,
                ..Default::default()
            },
        );
        assert!(a.records.is_empty());
    }
}
