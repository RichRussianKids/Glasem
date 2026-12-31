use eframe::egui::*;
use grammers_client::tl;
use std::{ops::Range, sync::LazyLock};
static LINKS: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"(?i)https?://[^\s<>"«»]+|(?:t\.me|telegram\.me)/[a-z0-9_]+[^\s<>"«»]*|@[a-z][a-z0-9_]{0,31}\b"#).unwrap()
});

#[derive(Clone)]
pub enum Target {
    Reveal(Id),
    Confirm(String),
    Gift(String),
    Chat(String),
    Post(String, i32),
    Url(String),
}
fn parse(raw: &str) -> Option<Target> {
    if let Some(name) = raw.strip_prefix('@') {
        if name.is_empty()
            || name.len() > 32
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return None;
        }
        return Some(Target::Chat(name.into()));
    }
    if raw.starts_with("//") || raw.contains(char::is_control) {
        return None;
    }
    let url = url::Url::parse(raw)
        .or_else(|_| url::Url::parse(&format!("https://{raw}")))
        .ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let name = url.path().trim_matches('/');
    if matches!(url.host_str(), Some("t.me" | "telegram.me" | "www.t.me"))
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && let Some((channel, number)) = name.strip_prefix("s/").unwrap_or(name).split_once('/')
        && channel.len() <= 32
        && channel
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
        && channel
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !matches!(
            channel,
            "c" | "s"
                | "share"
                | "joinchat"
                | "proxy"
                | "login"
                | "socks"
                | "nft"
                | "addstickers"
                | "invoice"
                | "boost"
                | "addemoji"
        )
        && number.bytes().all(|b| b.is_ascii_digit())
        && let Ok(mid) = number.parse::<i32>()
        && mid > 0
    {
        return Some(Target::Post(channel.into(), mid));
    }

    if matches!(url.host_str(), Some("t.me" | "telegram.me" | "www.t.me"))
        && let Some(slug) = name.strip_prefix("nft/")
        && slug.len() <= 128
        && let Some((title, n)) = slug.rsplit_once('-')
        && !title.is_empty()
        && title
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(Target::Gift(slug.into()));
    }
    if matches!(url.host_str(), Some("t.me" | "telegram.me" | "www.t.me"))
        && url.query().is_none()
        && url.fragment().is_none()
        && !name.is_empty()
        && name.len() <= 32
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !matches!(
            name,
            "share" | "proxy" | "joinchat" | "socks" | "addstickers" | "login"
        )
    {
        return Some(Target::Chat(name.into()));
    }
    Some(Target::Url(url.to_string()))
}
fn spans(text: &str) -> impl Iterator<Item = (std::ops::Range<usize>, Target)> + '_ {
    LINKS.find_iter(text).filter_map(|m| {
        if text[..m.start()]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '@' | '-'))
        {
            return None;
        }
        let s = m
            .as_str()
            .trim_end_matches(['.', ',', '!', ':', ';', ')', ']', '?']);
        Some((m.start()..m.start() + s.len(), parse(s)?))
    })
}
#[derive(Clone)]
pub struct Entity {
    range: Range<usize>,
    filtered: Option<(usize, Range<usize>)>,
    kind: Kind,
    href: Option<String>,
}
impl Entity {
    fn span(&self, len: usize) -> &Range<usize> {
        if let Some((n, range)) = &self.filtered
            && len == *n
        {
            return range;
        }
        &self.range
    }
}
#[derive(Clone)]
enum Kind {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Spoiler,
    Link(Option<Target>),
}

pub fn entities(m: &grammers_client::message::Message) -> Vec<Entity> {
    let tl::enums::Message::Message(raw) = &m.raw else {
        return Vec::new();
    };
    decode(&raw.message, raw.entities.as_deref().unwrap_or_default())
}

pub fn decode(text: &str, raw: &[tl::enums::MessageEntity]) -> Vec<Entity> {
    if raw.is_empty() || text.is_empty() {
        return Vec::new();
    }
    // Telegram offsets are UTF-16 code units. A boundary inside a surrogate
    // pair is invalid; never slice a Rust string at such an offset.
    let mut bytes = vec![Some(0)];
    for (i, c) in text.char_indices() {
        if c.len_utf16() == 2 {
            bytes.push(None);
        }
        bytes.push(Some(i + c.len_utf8()));
    }
    // The local combining-mark filter can shorten a caption before layout.
    static FILTER: LazyLock<crate::model::Settings> = LazyLock::new(|| crate::model::Settings {
        filter_zalgo: true,
        ..Default::default()
    });
    let display = FILTER.display(text);
    let cleaned = (display.len() != text.len()).then(|| {
        let mut positions = vec![0; text.len() + 1];
        let mut at = 0;
        for (i, c) in text.char_indices() {
            positions[i] = at;
            if display[at..].starts_with(c) {
                at += c.len_utf8();
            }
        }
        positions[text.len()] = at;
        positions
    });
    raw.iter()
        .filter_map(|part| {
            use tl::enums::MessageEntity as E;
            let offset = usize::try_from(part.offset()).ok()?;
            let len = usize::try_from(part.length()).ok()?;
            let start = (*bytes.get(offset)?)?;
            let end = (*bytes.get(offset.checked_add(len)?)?)?;
            if end <= start {
                return None;
            }
            let range = start..end;
            let kind = match part {
                E::Bold(_) => Kind::Bold,
                E::Italic(_) => Kind::Italic,
                E::Strike(_) => Kind::Strike,
                E::Underline(_) => Kind::Underline,
                E::Spoiler(_) => Kind::Spoiler,
                E::Code(_) | E::Pre(_) => Kind::Code,
                E::Mention(_) | E::Url(_) => Kind::Link(parse(&text[range.clone()])),
                E::TextUrl(v) => Kind::Link(parse(&v.url).map(|t| match t {
                    Target::Url(url) => Target::Confirm(url),
                    t => t,
                })),
                _ => return None,
            };
            let filtered = cleaned
                .as_ref()
                .map(|pos| (display.len(), pos[start]..pos[end]));
            Some(Entity {
                range,
                filtered,
                kind,
                href: match part {
                    E::TextUrl(v) => Some(v.url.clone()),
                    _ => None,
                },
            })
        })
        .collect()
}

pub fn editable(body: &str, entities: &[Entity]) -> crate::rich::Marks {
    use crate::rich::{Marks, Style};
    Marks::from_spans(entities.iter().filter_map(|m| {
        let style = match &m.kind {
            Kind::Bold => Style::Bold,
            Kind::Italic => Style::Italic,
            Kind::Underline => Style::Underline,
            Kind::Spoiler => Style::Spoiler,
            Kind::Code => Style::Code,
            Kind::Strike => Style::Strike,
            Kind::Link(_) => Style::Link(m.href.clone()?),
        };
        let start = body.get(..m.range.start)?.chars().count();
        let len = body.get(m.range.clone())?.chars().count();
        Some((start..start + len, style))
    }))
}
pub fn preview(text: &str, entities: &[Entity]) -> String {
    let mut ranges = entities
        .iter()
        .filter(|e| matches!(e.kind, Kind::Spoiler))
        .map(|e| e.span(text.len()))
        .collect::<Vec<_>>();
    ranges.sort_by_key(|r| r.start);
    let mut out = String::new();
    let mut prev = 0;
    for r in ranges {
        if r.end <= prev || r.is_empty() {
            continue;
        }
        if text.get(r.clone()).is_none() {
            return "•••".into();
        }
        if prev <= r.start {
            out.push_str(&text[prev..r.start]);
            out.push_str("•••");
        }
        prev = r.end;
    }
    out.push_str(&text[prev..]);
    out
}

pub fn reveal(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(id, true));
    ctx.request_repaint();
}
fn confirmation_id() -> Id {
    Id::new("hidden-message-link")
}
pub fn confirm(ctx: &Context, url: String) {
    ctx.data_mut(|d| d.insert_temp(confirmation_id(), url));
    ctx.request_repaint();
}
pub fn confirmation(ctx: &Context) {
    let Some(url) = ctx.data(|d| d.get_temp::<String>(confirmation_id())) else {
        return;
    };
    let mut dismiss = false;
    let modal = Modal::new(Id::new("confirm-external-link"))
        .frame(
            Frame::NONE
                .corner_radius(20)
                .fill(Color32::from_rgb(25, 32, 42))
                .inner_margin(20),
        )
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 60.).clamp(240., 390.));
            ui.label(
                RichText::new(crate::lang::t(
                    "Open this link in your browser?",
                    "Открыть ссылку в браузере?",
                ))
                .font(crate::font(19., true)),
            );
            if let Ok(parsed) = url::Url::parse(&url)
                && let Some(host) = parsed.host_str()
            {
                ui.label(RichText::new(host).color(crate::MINT).strong());
            }
            ScrollArea::vertical().max_height(130.).show(ui, |ui| {
                ui.add(Label::new(&url).wrap());
            });
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if ui.button(crate::lang::t("Cancel", "Отмена")).clicked() {
                    dismiss = true;
                }
                if ui.button(crate::lang::t("Copy", "Копировать")).clicked() {
                    ctx.copy_text(url.clone());
                    dismiss = true;
                }
                if ui
                    .button(RichText::new(crate::lang::t("Open", "Открыть")).color(crate::MINT))
                    .clicked()
                {
                    ctx.open_url(OpenUrl::new_tab(url.clone()));
                    dismiss = true;
                }
            });
        });
    if dismiss || modal.should_close() {
        ctx.data_mut(|d| d.remove::<String>(confirmation_id()));
    }
}

pub fn message(ui: &mut Ui, text: &str, size: f32) -> Option<Target> {
    draw(ui, text, size, &[], (0, 0))
}
pub fn formatted(
    ui: &mut Ui,
    text: &str,
    size: f32,
    entities: &[Entity],
    key: (i64, i32),
) -> Option<Target> {
    if entities.is_empty() {
        message(ui, text, size)
    } else {
        draw(ui, text, size, entities, key)
    }
}

type Hits = Vec<(Range<usize>, Target)>;

fn layout(
    ctx: &Context,
    text: &str,
    size: f32,
    entities: &[Entity],
    key: (i64, i32),
) -> (text::LayoutJob, Hits) {
    let mut job = text::LayoutJob::default();
    let mut hits = Vec::new();
    let mut cuts = vec![0, text.len()];
    let mut active = Vec::new();
    for entity in entities {
        let span = entity.span(text.len());
        if span.is_empty() || text.get(span.clone()).is_none() {
            continue;
        }
        cuts.extend([span.start, span.end]);
        active.push((span, &entity.kind));
    }
    let links = spans(text)
        .filter(|(r, _)| {
            !active.iter().any(|(s, k)| {
                matches!(k, Kind::Link(_) | Kind::Code) && r.start < s.end && s.start < r.end
            })
        })
        .collect::<Vec<_>>();
    for (r, _) in &links {
        cuts.extend([r.start, r.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    for pair in cuts.windows(2) {
        let range = pair[0]..pair[1];
        let mut fmt = TextFormat {
            font_id: crate::font(size, false),
            color: crate::INK,
            ..Default::default()
        };
        let mut target = links
            .iter()
            .find(|(r, _)| r.contains(&range.start))
            .map(|(_, t)| t.clone());
        let mut code = false;
        let mut hidden = None;
        let mut underline = false;
        let mut strike = false;
        for (r, kind) in &active {
            if !r.contains(&range.start) {
                continue;
            }
            match kind {
                Kind::Bold => fmt.font_id = crate::font(size, true),
                Kind::Italic => fmt.italics = true,
                Kind::Strike => strike = true,
                Kind::Underline => underline = true,
                Kind::Code => code = true,
                Kind::Spoiler => {
                    let id = Id::new(("message-spoiler", key, r, &text[(*r).clone()]));
                    if !ctx.data(|d| d.get_temp::<bool>(id).unwrap_or_default()) {
                        hidden = Some(id);
                    }
                }
                Kind::Link(link) => target = link.clone(),
            }
        }
        let start = job.text.len();
        if let Some(id) = hidden {
            // Do not leak the original text to the emoji sprite pass.
            let masked = text[range]
                .chars()
                .map(|c| if c == '\n' { '\n' } else { '•' })
                .collect::<String>();
            let f = TextFormat {
                font_id: crate::font(size, false),
                color: crate::DIM,
                background: crate::white(32),
                ..Default::default()
            };
            job.append(&masked, 0., f);
            target = Some(Target::Reveal(id));
        } else {
            if code {
                fmt.font_id = FontId::monospace(size * 0.94);
                fmt.background = Color32::from_black_alpha(54);
                fmt.color = crate::MINT;
                target = None;
            }
            if target.is_some() {
                fmt.color = Color32::from_rgb(127, 221, 255);
            }
            if underline {
                fmt.underline = Stroke::new(1_f32, fmt.color);
            }
            if strike {
                fmt.strikethrough = Stroke::new(1_f32, fmt.color);
            }
            job.append(&text[range], 0., fmt);
        }
        if let Some(target) = target {
            hits.push((start..job.text.len(), target));
        }
    }
    (job, hits)
}

fn draw(
    ui: &mut Ui,
    text: &str,
    size: f32,
    entities: &[Entity],
    key: (i64, i32),
) -> Option<Target> {
    let (job, hits) = layout(ui.ctx(), text, size, entities, key);
    if hits.is_empty() {
        ui.add(Label::new(job).wrap());
        return None;
    }
    let (pos, g, _) = Label::new(job).wrap().layout_in_ui(ui);
    ui.painter().galley(pos, g.clone(), crate::INK);
    let p = ui.input(|i| i.pointer.hover_pos())?;
    if !ui.clip_rect().contains(p) {
        return None;
    }
    let local = p - pos;
    let mut index = 0;
    for row in &g.rows {
        for glyph in &row.glyphs {
            if glyph
                .logical_rect()
                .translate(row.pos.to_vec2())
                .contains(local.to_pos2())
            {
                let (_, target) = hits.into_iter().find(|(range, _)| range.contains(&index))?;
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                return Some(target);
            }
            index += glyph.chr.len_utf8();
        }
        if row.ends_with_newline {
            index += 1
        }
    }
    None
}
#[test]
fn telegram_links() {
    let targets:Vec<_>=spans("📩 Напиши @televensi, https://t.me/abc_bot. x@site.ru t.me/test/123 https://t.me.evil.org/t").map(|(_,t)|t).collect();
    assert_eq!(targets.len(), 4);
    assert!(matches!(&targets[0],Target::Chat(s) if s=="televensi"));
    assert!(matches!(&targets[1],Target::Chat(s) if s=="abc_bot"));
    assert!(matches!(&targets[2],Target::Post(name,123)if name=="test"));
    assert!(matches!(targets[3], Target::Url(_)));
}
#[test]
fn collectible_links() {
    assert!(matches!(parse("t.me/nft/Star-123"),Some(Target::Gift(slug)) if slug=="Star-123"));
    for s in [
        "https://t.me.evil.org/nft/Star-123",
        "t.me/nft/Star-x",
        "t.me/nft/Star-12/abc",
        "t.me/nft/-1",
    ] {
        assert!(!matches!(parse(s), Some(Target::Gift(_))));
    }
}
#[test]
fn utf16_rich_text() {
    use tl::types::*;
    let text = "🐈тест";
    let parts = decode(
        text,
        &[
            MessageEntityBold {
                offset: 2,
                length: 4,
            }
            .into(),
            MessageEntityItalic {
                offset: 2,
                length: 2,
            }
            .into(),
            MessageEntityUnderline {
                offset: 1,
                length: 3,
            }
            .into(),
            MessageEntityStrike {
                offset: 3,
                length: i32::MAX,
            }
            .into(),
        ],
    );
    assert_eq!(parts.len(), 2);
    assert_eq!(&text[parts[0].range.clone()], "тест");
    let (job, _) = layout(&Context::default(), text, 15., &parts, (1, 1));
    assert_eq!(job.sections[1].format.font_id, crate::font(15., true));
    assert!(job.sections[1].format.italics);
    assert!(!job.sections[2].format.italics);
}
#[test]
fn hidden_destination_and_spoiler() {
    use tl::types::*;
    let ctx = Context::default();
    let text = "🔥тест и @username";
    let parts = decode(
        text,
        &[
            MessageEntityTextUrl {
                offset: 2,
                length: 4,
                url: "https://example.org".into(),
            }
            .into(),
            MessageEntitySpoiler {
                offset: 0,
                length: 6,
            }
            .into(),
        ],
    );
    assert_eq!(preview(text, &parts), "••• и @username");
    let (job, hits) = layout(&ctx, text, 15., &parts, (1, 2));
    assert!(!job.text.contains('🔥'));
    assert!(!job.text.contains("тест"));
    assert_eq!(&job.text[hits.last().unwrap().0.clone()], "@username");
    let Target::Reveal(id) = hits[0].1 else {
        panic!()
    };
    reveal(&ctx, id);
    let (job, hits) = layout(&ctx, text, 15., &parts, (1, 2));
    assert_eq!(job.text, text);
    assert!(matches!(hits[0].1, Target::Confirm(_)));
}
#[test]
fn code_and_filtered_text() {
    let text = "x\u{301}\u{301}\u{301}\u{301} @username";
    let parts = decode(
        text,
        &[tl::types::MessageEntityCode {
            offset: 6,
            length: 9,
        }
        .into()],
    );
    let (job, hits) = layout(&Context::default(), "x @username", 15., &parts, (1, 2));
    assert!(hits.is_empty());
    assert_eq!(job.sections[1].format.font_id.family, FontFamily::Monospace);
}
#[test]
fn masked_links_do_not_fall_back_to_visible_domains() {
    let text = "https://example.test";
    let parts = decode(
        text,
        &[tl::types::MessageEntityTextUrl {
            offset: 0,
            length: text.len() as i32,
            url: "javascript:alert(1)".into(),
        }
        .into()],
    );
    let (_, hits) = layout(&Context::default(), text, 15., &parts, (1, 1));
    assert!(hits.is_empty());
    assert!(parse("https://user:password@example.test").is_none());
}

#[test]
fn post_links_keep_external_routes() {
    assert!(
        matches!(parse("https://t.me/s/news_1/2055"),Some(Target::Post(name,2055)) if name=="news_1")
    );
    for link in [
        "https://t.me.evil.org/feed/12",
        "https://t.me/login/123",
        "t.me/c/25/33",
        "t.me/test/1?comment=22",
        "t.me/test/0",
        "t.me/test/2147483648",
    ] {
        assert!(!matches!(parse(link), Some(Target::Post(..))));
    }
}
