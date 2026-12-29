use eframe::egui::*;
use std::sync::LazyLock;
static LINKS: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"(?i)https?://[^\s<>"«»]+|(?:t\.me|telegram\.me)/[a-z0-9_]+[^\s<>"«»]*|@[a-z][a-z0-9_]{0,31}\b"#).unwrap()
});

pub enum Target {
    Gift(String),
    Chat(String),
    Url(String),
}
fn parse(raw: &str) -> Option<Target> {
    if let Some(name) = raw.strip_prefix('@') {
        return Some(Target::Chat(name.into()));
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
pub fn message(ui: &mut Ui, text: &str, size: f32) -> Option<Target> {
    let mut job = text::LayoutJob::default();
    let mut prev = 0;
    let mut hits = vec![];
    let normal = TextFormat {
        font_id: FontId::proportional(size),
        color: crate::INK,
        ..Default::default()
    };
    for (range, target) in spans(text) {
        job.append(&text[prev..range.start], 0., normal.clone());
        job.append(
            &text[range.clone()],
            0.,
            TextFormat {
                color: Color32::from_rgb(127, 221, 255),
                ..normal.clone()
            },
        );
        prev = range.end;
        hits.push((range, target));
    }
    if hits.is_empty() {
        ui.add(Label::new(RichText::new(text).size(size).color(crate::INK)).wrap());
        return None;
    }
    job.append(&text[prev..], 0., normal);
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
    assert!(matches!(targets[2], Target::Url(_)));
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
