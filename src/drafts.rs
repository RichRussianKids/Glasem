//! Only unsent text and reply IDs persist. Edit buffers, file paths and send
//! options must never be restored as a new outgoing message.
use super::*;
use crate::lang::t;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Text {
    body: String,
    #[serde(default)]
    marks: rich::Marks,
    reply: Option<i32>,
}
#[derive(Default)]
pub struct Vault {
    path: Option<PathBuf>,
    cache: HashMap<i64, Text>,
    due: Option<Instant>,
    pub parked: HashMap<i64, Draft>,
}
impl Vault {
    pub fn open(uid: i64, enabled: bool) -> anyhow::Result<(Self, HashMap<i64, Draft>)> {
        let path = storage::path(&format!("drafts-{uid}.bin"))?;
        let mut cache: HashMap<i64, Text> = HashMap::new();
        if path.try_exists()? {
            if enabled {
                cache = serde_json::from_slice(&storage::dpapi(fs::read(&path)?, false)?)?;
            } else {
                fs::remove_file(&path)?;
            }
        }
        let drafts = cache
            .iter()
            .map(|(&id, text)| {
                (
                    id,
                    Draft {
                        text: text.body.clone(),
                        marks: text.marks.clone(),
                        reply: text.reply,
                        ..Default::default()
                    },
                )
            })
            .collect();
        Ok((
            Self {
                path: Some(path),
                cache,
                ..Default::default()
            },
            drafts,
        ))
    }
    fn capture(&mut self, rows: &HashMap<i64, Draft>, enabled: bool) -> bool {
        if !enabled {
            let changed = !self.cache.is_empty();
            self.cache.clear();
            return changed;
        }
        let mut changed = false;
        let get = |id: &i64| {
            self.parked
                .get(id)
                .or_else(|| rows.get(id))
                .filter(|d| d.edit.is_none() && !d.text.trim().is_empty())
        };
        let count = self.cache.len();
        self.cache.retain(|id, _| get(id).is_some());
        changed |= count != self.cache.len();
        for id in rows.keys() {
            if let Some(d) = get(id)
                && self
                    .cache
                    .get(id)
                    .is_none_or(|v| v.body != d.text || v.reply != d.reply || v.marks != d.marks)
            {
                self.cache.insert(
                    *id,
                    Text {
                        body: d.text.clone(),
                        marks: d.marks.clone(),
                        reply: d.reply,
                    },
                );
                changed = true;
            }
        }
        changed
    }
    pub fn purge(&mut self) -> anyhow::Result<()> {
        if let Some(p) = &self.path
            && p.try_exists()?
        {
            fs::remove_file(p)?;
        }
        self.due = None;
        self.cache.clear();
        Ok(())
    }
    pub fn sync(
        &mut self,
        rows: &HashMap<i64, Draft>,
        enabled: bool,
        ctx: Option<&Context>,
    ) -> anyhow::Result<()> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        if self.capture(rows, enabled) {
            self.due = Some(Instant::now() + Duration::from_millis(650));
        }
        let Some(due) = self.due else { return Ok(()) };
        if let Some(ctx) = ctx
            && enabled
            && due > Instant::now()
        {
            ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
            return Ok(());
        }
        self.due = Some(Instant::now() + Duration::from_secs(8));
        if self.cache.is_empty() {
            return self.purge();
        }
        let bytes = storage::dpapi(serde_json::to_vec(&self.cache)?, true)?;
        let temp = path.with_extension("tmp");
        fs::write(&temp, bytes)?;
        fs::rename(temp, path)?;
        self.due = None;
        Ok(())
    }
}
impl Account {
    pub fn begin_edit(&mut self, id: i64, mid: i32, text: String) {
        let marks = self
            .messages
            .get(&id)
            .and_then(|v| v.iter().find(|m| m.id == mid))
            .or_else(|| {
                self.browser
                    .rows()
                    .and_then(|r| r.iter().find(|m| m.id == mid))
            })
            .filter(|m| m.text == text)
            .map(|m| links::editable(&text, &m.entities))
            .unwrap_or_default();
        let current = self.drafts.entry(id).or_default();
        if current.edit.is_none() {
            self.vault.parked.insert(id, std::mem::take(current));
        }
        *current = Draft {
            edit: Some(mid),
            marks,
            text,
            ..Default::default()
        };
    }
    pub fn finish_edit(&mut self, id: i64) {
        self.drafts.remove(&id);
        if let Some(d) = self.vault.parked.remove(&id) {
            self.drafts.insert(id, d);
        }
    }
}
impl Glasem {
    pub fn checkpoint(&mut self, ctx: Option<&Context>) {
        if let Err(e) = self
            .account
            .vault
            .sync(&self.account.drafts, self.prefs.local_drafts, ctx)
        {
            self.error = format!(
                "{} · {e}",
                t("Could not save drafts", "Не удалось сохранить черновики")
            );
        }
    }
}
pub fn strip(ui: &mut Ui, kind: &str, title: &str, body: &str, accent: Color32) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 49.), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 12, tint(10, 21, 34, 205));
    let x = r.left() + 43.;
    p.rect_filled(
        Rect::from_min_size(pos2(x, r.top() + 9.), vec2(3., 31.)),
        2,
        accent,
    );
    glyph(&p, r.left_center() + vec2(22., 0.), kind, accent);
    let clipped = p.with_clip_rect(r.with_max_x(r.right() - 45.));
    clipped_line(
        &clipped,
        pos2(x + 12., r.top() + 15.),
        title,
        13.,
        true,
        accent,
    );
    clipped_line(
        &clipped,
        pos2(x + 12., r.top() + 33.),
        &snippet(body, 110),
        13.,
        false,
        INK,
    );
    let close = ui.interact(
        Rect::from_center_size(r.right_center() - vec2(21., 0.), Vec2::splat(34.)),
        ui.id().with(("cancel", kind)),
        Sense::click(),
    );
    if close.hovered() {
        p.circle_filled(close.rect.center(), 15., white(24));
    }
    glyph(&p, close.rect.center(), "close", DIM);
    close.on_hover_text(t("Cancel", "Отмена")).clicked()
}
#[test]
fn edit_keeps_original_and_never_persists_edit_text() {
    let mut a = Account::default();
    a.drafts.insert(
        5,
        Draft {
            text: "draft".into(),
            reply: Some(45),
            file: Some("private".into()),
            ..Default::default()
        },
    );
    a.begin_edit(5, 44, "edit".into());
    a.begin_edit(5, 77, "second".into());
    assert!(a.vault.capture(&a.drafts, true));
    assert_eq!(a.vault.cache[&5].body, "draft");
    assert!(
        !serde_json::to_string(&a.vault.cache)
            .unwrap()
            .contains("private")
    );
    a.finish_edit(5);
    assert_eq!(a.drafts[&5].reply, Some(45));
    assert!(a.drafts[&5].file.is_some());
    a.finish_edit(5);
    assert!(a.vault.capture(&a.drafts, true));
    assert!(a.vault.cache.is_empty());
}
#[test]
fn encrypted_checkpoint_and_clear() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("draft.bin");
    let mut v = Vault {
        path: Some(p.clone()),
        ..Default::default()
    };
    let rows = HashMap::from([(
        123,
        Draft {
            text: "draft proof".into(),
            marks: rich::Marks::from_spans(std::iter::once((0..5, rich::Style::Bold))),
            ..Default::default()
        },
    )]);
    v.sync(&rows, true, None).unwrap();
    let bytes = fs::read(&p).unwrap();
    assert!(!bytes.windows(11).any(|s| s == b"draft proof"));
    let out: HashMap<i64, Text> =
        serde_json::from_slice(&storage::dpapi(bytes, false).unwrap()).unwrap();
    assert_eq!(out[&123].body, "draft proof");
    assert_eq!(out[&123].marks, rows[&123].marks);
    v.sync(&rows, false, None).unwrap();
    assert!(!p.exists());
}
