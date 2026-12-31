//! Composer formatting. Store character indices (egui cursors); convert to
//! Telegram UTF-16 offsets only at the API boundary.
use super::*;
use crate::lang::t;
use grammers_client::tl;
use serde::{Deserialize, Serialize};
use std::ops::Range;

const LIMIT: usize = 100;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Style {
    Bold,
    Italic,
    Underline,
    Strike,
    Spoiler,
    Code,
    Link(String),
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Span {
    range: Range<usize>,
    style: Style,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Marks(Vec<Span>);

fn url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.len() > 2048 || s.contains(char::is_control) {
        return None;
    }
    let v = url::Url::parse(s).ok()?;
    (matches!(v.scheme(), "https" | "http")
        && v.has_host()
        && v.username().is_empty()
        && v.password().is_none())
    .then(|| v.to_string())
}
fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}
impl Marks {
    pub fn from_spans(iter: impl Iterator<Item = (Range<usize>, Style)>) -> Self {
        Self(
            iter.filter(|(r, s)| !r.is_empty() && !matches!(s,Style::Link(v) if url(v).is_none()))
                .take(LIMIT)
                .map(|(range, style)| Span { range, style })
                .collect(),
        )
    }
    fn has(&self, range: &Range<usize>, style: &Style) -> bool {
        self.0
            .iter()
            .any(|m| m.range.start <= range.start && m.range.end >= range.end && m.style == *style)
    }
    fn toggle(&mut self, range: Range<usize>, style: Option<Style>) -> bool {
        if range.is_empty() {
            return false;
        }
        let remove = style
            .as_ref()
            .is_none_or(|s| self.has(&range, s) && !matches!(s, Style::Link(_)));
        let mut spans = Vec::new();
        for m in &self.0 {
            let conflict = style.as_ref().is_none_or(|new| {
                *new == m.style
                    || *new == Style::Code
                    || m.style == Style::Code
                    || matches!((new, &m.style), (Style::Link(_), Style::Link(_)))
            });
            if !conflict || !overlaps(&range, &m.range) {
                spans.push(m.clone());
                continue;
            }
            if m.range.start < range.start {
                spans.push(Span {
                    range: m.range.start..range.start,
                    style: m.style.clone(),
                });
            }
            if range.end < m.range.end {
                spans.push(Span {
                    range: range.end..m.range.end,
                    style: m.style.clone(),
                });
            }
        }
        if !remove && let Some(s) = style {
            spans.push(Span { range, style: s });
        }
        let mut next = Self(spans);
        next.normalize();
        if !next.valid() {
            return false;
        }
        *self = next;
        true
    }
    fn normalize(&mut self) {
        self.0.retain(|m| !m.range.is_empty());
        self.0
            .sort_by_key(|s| (s.range.start, std::cmp::Reverse(s.range.end)));
        let mut joined = Vec::<Span>::new();
        for m in self.0.drain(..) {
            if let Some(last) = joined
                .iter_mut()
                .rev()
                .find(|x| x.style == m.style && x.range.end >= m.range.start)
            {
                last.range.end = last.range.end.max(m.range.end);
            } else {
                joined.push(m);
            }
        }
        self.0 = joined;
    }
    pub fn rebase(&mut self, old: &str, new: &str, selection: Option<Range<usize>>) {
        if self.0.is_empty() || old == new {
            return;
        }
        let (a, b) = (old.chars().count(), new.chars().count());
        let mut first = old
            .chars()
            .zip(new.chars())
            .take_while(|(l, r)| l == r)
            .count();
        let same_end = old
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take_while(|(l, r)| l == r)
            .count();
        if let Some(cursor) = selection
            && cursor.end <= a
            && cursor.start <= first
            && a - cursor.end <= same_end
            && b >= cursor.start + (a - cursor.end)
        {
            first = cursor.start;
        }
        let suffix = same_end.min(a.min(b) - first);
        let (from, to) = (a - suffix, b - suffix);
        for m in &mut self.0 {
            let r = &mut m.range;
            if r.end <= first {
                continue;
            }
            if r.start >= from {
                *r = (r.start - from + to)..(r.end - from + to);
                continue;
            }
            if r.start >= first && r.end <= from && matches!(m.style, Style::Link(_)) {
                // Replacing an entire label must never retain a hidden destination.
                *r = 0..0;
                continue;
            }
            if r.start > first {
                r.start = to;
            }
            r.end = if r.end >= from {
                r.end - from + to
            } else {
                first
            };
        }
        self.normalize();
    }
    // Telegram permits nesting but not crossing. Split only the portion
    // of a run that crosses an enclosing style boundary.
    fn nested(&self) -> Vec<Span> {
        let mut result: Vec<Span> = vec![];
        let mut sorted = self.0.clone();
        sorted.sort_by_key(|m| (m.range.start, std::cmp::Reverse(m.range.end)));
        for m in sorted {
            let mut start = m.range.start;
            while start < m.range.end {
                let end = result
                    .iter()
                    .filter(|s| s.range.start <= start && s.range.end > start)
                    .map(|s| s.range.end)
                    .min()
                    .unwrap_or(m.range.end)
                    .min(m.range.end);
                result.push(Span {
                    range: start..end,
                    style: m.style.clone(),
                });
                if result.len() > LIMIT {
                    return result;
                }
                start = end;
            }
        }
        result
    }
    pub fn preview(&self, text: &str) -> String {
        if !self.0.iter().any(|m| matches!(m.style, Style::Spoiler)) {
            return snippet(text, 52);
        }
        let entities = links::decode(text, &self.wire(text));
        snippet(&links::preview(text, &entities), 52)
    }
    pub fn valid(&self) -> bool {
        self.0.len() <= LIMIT && self.nested().len() <= LIMIT
    }
    pub fn wire(&self, text: &str) -> Vec<tl::enums::MessageEntity> {
        if self.0.is_empty() {
            return vec![];
        }
        let mut offsets = vec![0];
        let mut pos = 0;
        for c in text.chars() {
            pos += c.len_utf16() as i32;
            offsets.push(pos);
        }
        self.nested()
            .into_iter()
            .filter_map(|m| {
                use tl::types::*;
                let offset = *offsets.get(m.range.start)?;
                let length = *offsets.get(m.range.end)? - offset;
                Some(match m.style {
                    Style::Bold => MessageEntityBold { offset, length }.into(),
                    Style::Italic => MessageEntityItalic { offset, length }.into(),
                    Style::Strike => MessageEntityStrike { offset, length }.into(),
                    Style::Underline => MessageEntityUnderline { offset, length }.into(),
                    Style::Spoiler => MessageEntitySpoiler { offset, length }.into(),
                    Style::Code => MessageEntityCode { offset, length }.into(),
                    Style::Link(href) => MessageEntityTextUrl {
                        offset,
                        length,
                        url: url(&href)?,
                    }
                    .into(),
                })
            })
            .collect()
    }
    fn layout(&self, ui: &Ui, body: &str, width: f32) -> std::sync::Arc<Galley> {
        let mut job = text::LayoutJob::default();
        job.wrap.max_width = width;
        let mut cuts = vec![0, body.len()];
        let mut runs = vec![];
        if !self.0.is_empty() {
            let bytes = body
                .char_indices()
                .map(|p| p.0)
                .chain([body.len()])
                .collect::<Vec<_>>();
            for m in &self.0 {
                if let (Some(&a), Some(&b)) = (bytes.get(m.range.start), bytes.get(m.range.end)) {
                    cuts.extend([a, b]);
                    runs.push((a..b, &m.style));
                }
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        for pair in cuts.windows(2) {
            let mut fmt = TextFormat {
                font_id: font(16., false),
                color: INK,
                ..Default::default()
            };
            for (r, style) in &runs {
                if !r.contains(&pair[0]) {
                    continue;
                }
                match style {
                    Style::Bold => fmt.font_id = font(16., true),
                    Style::Italic => fmt.italics = true,
                    Style::Underline => fmt.underline = Stroke::new(1_f32, INK),
                    Style::Strike => fmt.strikethrough = Stroke::new(1_f32, INK),
                    Style::Spoiler => {
                        fmt.background = white(55);
                        fmt.color = DIM;
                    }
                    Style::Code => {
                        fmt.font_id = FontId::monospace(15.);
                        fmt.background = white(22);
                    }
                    Style::Link(_) => {
                        fmt.color = ui.visuals().hyperlink_color;
                        fmt.underline = Stroke::new(1_f32, fmt.color);
                    }
                }
            }
            job.append(&body[pair[0]..pair[1]], 0., fmt);
        }
        ui.fonts_mut(|f| f.layout_job(job))
    }
}

#[derive(Clone)]
struct Destination {
    selection: Range<usize>,
    address: String,
    focus: bool,
}
#[derive(Clone)]
enum Action {
    Style(Style),
    Clear,
    Link,
}
fn actions() -> [(Action, &'static str, &'static str, Key, bool); 8] {
    [
        (
            Action::Style(Style::Bold),
            t("Bold", "Жирный"),
            "Ctrl+B",
            Key::B,
            false,
        ),
        (
            Action::Style(Style::Italic),
            t("Italic", "Курсив"),
            "Ctrl+I",
            Key::I,
            false,
        ),
        (
            Action::Style(Style::Underline),
            t("Underline", "Подчёркнутый"),
            "Ctrl+U",
            Key::U,
            false,
        ),
        (
            Action::Style(Style::Strike),
            t("Strikethrough", "Зачёркнутый"),
            "Ctrl+Shift+X",
            Key::X,
            true,
        ),
        (
            Action::Style(Style::Code),
            t("Monospace", "Моноширинный"),
            "Ctrl+M",
            Key::M,
            false,
        ),
        (
            Action::Style(Style::Spoiler),
            t("Spoiler", "Спойлер"),
            "Ctrl+Shift+S",
            Key::S,
            true,
        ),
        (Action::Link, t("Link", "Ссылка"), "Ctrl+K", Key::K, false),
        (
            Action::Clear,
            t("Plain text", "Обычный текст"),
            "Ctrl+Shift+N",
            Key::N,
            true,
        ),
    ]
}
pub fn editor(ui: &mut Ui, d: &mut Draft, id: Id, width: f32, channel: bool, prefs: &Settings) {
    let before = (!d.marks.0.is_empty()).then(|| d.text.clone());
    let last = TextEdit::load_state(ui.ctx(), id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| r.as_sorted_char_range());
    let mut op = None;
    if ui.memory(|m| m.has_focus(id)) && last.as_ref().is_some_and(|r| !r.is_empty()) {
        for (command, _, _, key, shift) in actions() {
            if ui.input_mut(|i| {
                i.modifiers.shift == shift
                    && i.consume_key(
                        if shift {
                            Modifiers::CTRL | Modifiers::SHIFT
                        } else {
                            Modifiers::CTRL
                        },
                        key,
                    )
            }) {
                op = Some(command);
            }
        }
    }
    let mut layouter =
        |ui: &Ui, buf: &dyn TextBuffer, width: f32| d.marks.layout(ui, buf.as_str(), width);
    let output = TextEdit::multiline(&mut d.text)
        .id(id)
        .desired_rows(1)
        .desired_width(width)
        .margin(Margin::symmetric(3, 8))
        .frame(false)
        .font(font(16., false))
        .hint_text(if channel {
            t("Post…", "Публикация…")
        } else {
            t("Message…", "Сообщение…")
        })
        .layouter(&mut layouter)
        .show(ui);
    if let Some(old) = before
        && output.response.changed()
    {
        d.marks.rebase(&old, &d.text, last.clone());
        ui.ctx().request_repaint();
    }
    let key = id.with("mark-selection");
    let selection = output
        .cursor_range
        .map(|c| c.as_sorted_char_range())
        .unwrap_or_default();
    if output.response.secondary_clicked() {
        let saved = last
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| selection.clone());
        ui.data_mut(|m| m.insert_temp(key, saved));
    }
    let mut selected = selection;
    Popup::context_menu(&output.response)
        .frame(Frame::NONE)
        .show(|ui| {
            selected = ui.data(|m| m.get_temp(key)).unwrap_or_default();
            if selected.end > d.text.chars().count() {
                selected = 0..0;
            }
            present::popup(
                ui,
                (prefs.menu_color, prefs.menu_alpha, prefs.menu_blur),
                |ui| {
                    ui.set_width(245.);
                    if selected.is_empty() {
                        ui.weak(t(
                            "Select text to format it",
                            "Выделите текст для оформления",
                        ));
                        if ui.button(t("Select all", "Выделить всё")).clicked() {
                            let mut state = output.state.clone();
                            state.cursor.set_char_range(Some(text::CCursorRange::two(
                                text::CCursor::new(0),
                                text::CCursor::new(d.text.chars().count()),
                            )));
                            state.store(ui.ctx(), id);
                            output.response.request_focus();
                            ui.close();
                        }
                        return;
                    }
                    for (action, title, shortcut, _, _) in actions() {
                        let active = matches!(&action,Action::Style(s) if d.marks.has(&selected,s));
                        let button = Button::new(title)
                            .min_size(vec2(245., 30.))
                            .corner_radius(8)
                            .selected(active)
                            .frame_when_inactive(false)
                            .shortcut_text(shortcut);
                        if ui.add(button).clicked() {
                            op = Some(action);
                            ui.close();
                        }
                    }
                },
            );
        });
    let link_key = id.with("add-link");
    let mut edit = ui.data(|m| m.get_temp::<Destination>(link_key));
    let mut failed = false;
    if let Some(action) = op
        && !selected.is_empty()
        && selected.end <= d.text.chars().count()
    {
        match action {
            Action::Style(style) => failed = !d.marks.toggle(selected, Some(style)),
            Action::Clear => failed = !d.marks.toggle(selected, None),
            Action::Link => {
                let address = d
                    .marks
                    .0
                    .iter()
                    .find_map(|m| match &m.style {
                        Style::Link(v) if overlaps(&m.range, &selected) => Some(v.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| "https://".into());
                edit = Some(Destination {
                    selection: selected,
                    address,
                    focus: true,
                });
            }
        }
        output.response.request_focus();
        ui.ctx().request_repaint();
    }
    if let Some(mut item) = edit {
        let mut done = false;
        let modal = Modal::new(link_key.with("dialog")).show(ui.ctx(), |ui| {
            ui.set_width(320.);
            ui.heading(t("Text link", "Ссылка в тексте"));
            let field = ui.add(
                TextEdit::singleline(&mut item.address)
                    .desired_width(310.)
                    .char_limit(2048),
            );
            if item.focus {
                field.request_focus();
                item.focus = false;
            }
            let target = url(&item.address);
            if let Some(address) = &target {
                ui.weak(address);
            } else {
                ui.weak(t(
                    "Enter an HTTP or HTTPS address",
                    "Укажите адрес HTTP или HTTPS",
                ));
            }
            ui.horizontal(|ui| {
                if ui.button(t("Cancel", "Отмена")).clicked() {
                    done = true;
                }
                if (ui
                    .add_enabled(target.is_some(), Button::new(t("Apply", "Применить")))
                    .clicked()
                    || ui.input(|i| i.key_pressed(Key::Enter)))
                    && let Some(href) = target
                {
                    failed = !d
                        .marks
                        .toggle(item.selection.clone(), Some(Style::Link(href)));
                    done = true;
                }
            });
        });
        if done || modal.should_close() || item.selection.end > d.text.chars().count() {
            ui.data_mut(|m| m.remove::<Destination>(link_key));
            output.response.request_focus();
        } else {
            ui.data_mut(|m| m.insert_temp(link_key, item));
        }
    }
    if failed {
        ui.colored_label(
            Color32::LIGHT_RED,
            t(
                "Too many formatted sections",
                "Слишком много участков с форматированием",
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_uses_utf16_for_mixed_scripts_and_masks_only_selection() {
        let text = "🎨 секрет 👨‍👧!";
        let mut m = Marks::default();
        assert!(m.toggle(2..8, Some(Style::Spoiler)));
        assert!(m.toggle(2..8, Some(Style::Bold)));
        let encoded = m.wire(text);
        assert!(encoded.iter().all(|v| v.offset() == 3 && v.length() == 6));
        let in_app = links::decode(text, &encoded);
        let preview = links::preview(text, &in_app);
        assert!(!preview.contains("секрет"));
        assert!(!m.preview(text).contains("секрет"));
        assert!(preview.ends_with("👨‍👧!"));
        let roundtrip = links::editable(text, &in_app);
        assert_eq!(roundtrip, m);
    }
    #[test]
    fn crossing_entities_are_split_and_code_is_exclusive() {
        let text = "abcdef";
        let mut m = Marks::default();
        m.toggle(0..4, Some(Style::Bold));
        m.toggle(2..6, Some(Style::Italic));
        let wire = m.wire(text);
        assert_eq!(
            wire.iter()
                .map(|m| (m.offset(), m.length()))
                .collect::<Vec<_>>(),
            vec![(0, 4), (2, 2), (4, 2)]
        );
        m.toggle(0..6, Some(Style::Code));
        assert_eq!(m.0.len(), 1);
        assert!(m.toggle(0..6, None));
        assert!(m.0.is_empty());
    }
    #[test]
    fn insertions_deletions_and_hidden_links() {
        let mut marks = Marks::default();
        marks.toggle(1..4, Some(Style::Bold));
        marks.rebase("👀cat", "👀coat", Some(2..2));
        assert!(marks.has(&(1..5), &Style::Bold));
        marks.rebase("👀coat", "coat", Some(0..1));
        assert!(marks.has(&(0..4), &Style::Bold));
        marks.toggle(0..4, Some(Style::Link("https://example.com/".into())));
        marks.rebase("coat", "dog", Some(0..4));
        assert_eq!(marks.wire("dog").len(), 1);
        assert!(matches!(
            marks.wire("dog")[0],
            tl::enums::MessageEntity::Bold(_)
        ));
        assert!(url("javascript:alert()").is_none());
        assert!(url("https://a@example.com/").is_none());
        assert!(url("file:///C:/Users").is_none());
        assert!(url("https://t.me/telegram").is_some());
    }
    #[test]
    fn editor_keyboard_formats_selection() {
        let ctx = Context::default();
        let id = Id::new("compose-test");
        let mut d = Draft {
            text: "😄 test".into(),
            ..Default::default()
        };
        let mut frame = |input| {
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    editor(ui, &mut d, id, 330., false, &Settings::default());
                });
            });
        };
        frame(RawInput::default());
        let mut state = TextEdit::load_state(&ctx, id).unwrap();
        state.cursor.set_char_range(Some(text::CCursorRange::two(
            text::CCursor::new(2),
            text::CCursor::new(6),
        )));
        state.store(&ctx, id);
        ctx.memory_mut(|m| m.request_focus(id));
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        frame(RawInput {
            modifiers: ctrl,
            events: vec![eframe::egui::Event::Key {
                key: Key::B,
                physical_key: Some(Key::B),
                pressed: true,
                repeat: false,
                modifiers: ctrl,
            }],
            ..Default::default()
        });
        assert_eq!(d.text, "😄 test");
        assert!(d.marks.has(&(2..6), &Style::Bold));
    }
}
