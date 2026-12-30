use super::*;
use chrono::{DateTime, Local};
use grammers_client::{
    Client,
    media::{Document, PhotoSize},
    tl,
};
use tl::{enums as t, functions::payments as api};

#[derive(Clone, Default)]
pub struct Gift {
    title: String,
    number: Option<i32>,
    slug: String,
    image: Option<(i64, PhotoSize)>,
    pattern: Option<(i64, PhotoSize)>,
    animation: Option<Box<(i64, Document)>>,
    colors: Option<(Color32, Color32)>,
    facts: Vec<(String, String)>,
    note: String,
    hidden: bool,
    pinned: bool,
}
fn rgb(i: i32) -> Color32 {
    Color32::from_rgb((i >> 16) as u8, (i >> 8) as u8, i as u8)
}
fn rarity(r: &t::StarGiftAttributeRarity) -> String {
    use t::StarGiftAttributeRarity::*;
    match r {
        Rarity(v) => format!("{:.1} %", v.permille as f32 / 10.),
        Uncommon => crate::lang::t("Uncommon", "Необычный").into(),
        Rare => crate::lang::t("Rare", "Редкий").into(),
        Epic => crate::lang::t("Epic", "Эпический").into(),
        Legendary => crate::lang::t("Legendary", "Легендарный").into(),
    }
}
impl Gift {
    fn load_doc(&mut self, doc: &t::Document) {
        let t::Document::Document(d) = doc else {
            return;
        };
        let document = Document::from_raw_media(tl::types::MessageMediaDocument {
            nopremium: false,
            spoiler: false,
            video: false,
            round: false,
            voice: false,
            document: Some(doc.clone()),
            alt_documents: None,
            video_cover: None,
            video_timestamp: None,
            ttl_seconds: None,
        });
        self.image = document
            .thumbs()
            .into_iter()
            .filter(|v| !matches!(v, PhotoSize::Path(_)) && v.size() > 0 && v.size() < 384 * 1024)
            .max_by_key(|v| v.size())
            .map(|s| (d.id, s));
        if d.mime_type == "application/x-tgsticker" && d.size <= 256 * 1024 {
            self.animation = Some(Box::new((d.id, document)));
        }
    }
}
fn name(peer: &t::Peer, users: &[t::User], chats: &[t::Chat]) -> Option<String> {
    match peer {
        t::Peer::User(id) => users.iter().find_map(|v| match v {
            t::User::User(u) if u.id == id.user_id => Some(
                [u.first_name.as_deref(), u.last_name.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            _ => None,
        }),
        t::Peer::Channel(id) => chats.iter().find_map(|v| match v {
            t::Chat::Channel(c) if c.id == id.channel_id => Some(c.title.clone()),
            _ => None,
        }),
        _ => None,
    }
    .filter(|s| !s.trim().is_empty())
}
fn date(ts: i32) -> String {
    DateTime::from_timestamp(ts.into(), 0)
        .map(|d| {
            d.with_timezone(&Local)
                .format("%d.%m.%Y · %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}
fn note(m: Option<&t::TextWithEntities>) -> String {
    m.map(|t::TextWithEntities::Entities(v)| v.text.clone())
        .unwrap_or_default()
}
impl Gift {
    fn fact(&mut self, key: &str, v: impl ToString) {
        self.facts.push((key.into(), v.to_string()));
    }
    fn parse(raw: &t::StarGift, users: &[t::User], chats: &[t::Chat]) -> Self {
        let mut g = Self::default();
        match raw {
            t::StarGift::Gift(v) => {
                g.title = v.title.clone().unwrap_or_else(|| {
                    if v.birthday {
                        "С днём рождения".into()
                    } else {
                        crate::lang::t("Gift", "Подарок").into()
                    }
                });
                g.load_doc(&v.sticker);
                g.colors = v
                    .background
                    .as_ref()
                    .map(|t::StarGiftBackground::Background(b)| {
                        (rgb(b.center_color), rgb(b.edge_color))
                    });
                g.fact(
                    crate::lang::t("Value", "Стоимость"),
                    format!("{} Stars", v.stars),
                );
                if let Some(n) = v.availability_total {
                    g.fact(crate::lang::t("Edition", "Тираж"), n);
                }
            }
            t::StarGift::Unique(v) => {
                g.title = v.title.clone();
                g.number = Some(v.num);
                g.slug = v.slug.clone();
                if let Some(owner) = v
                    .owner_id
                    .as_ref()
                    .and_then(|p| name(p, users, chats))
                    .or_else(|| v.owner_name.clone())
                {
                    g.fact(crate::lang::t("Owner", "Владелец"), owner);
                }
                for a in &v.attributes {
                    use t::StarGiftAttribute::*;
                    match a {
                        Model(a) => {
                            g.load_doc(&a.document);
                            g.fact(
                                crate::lang::t("Model", "Модель"),
                                format!("{} · {}", a.name, rarity(&a.rarity)),
                            );
                        }
                        Pattern(a) => {
                            let mut pattern = Gift::default();
                            pattern.load_doc(&a.document);
                            g.pattern = pattern.image;
                            g.fact(
                                crate::lang::t("Pattern", "Узор"),
                                format!("{} · {}", a.name, rarity(&a.rarity)),
                            );
                        }
                        Backdrop(a) => {
                            g.colors = Some((rgb(a.center_color), rgb(a.edge_color)));
                            g.fact(
                                crate::lang::t("Background", "Фон"),
                                format!("{} · {}", a.name, rarity(&a.rarity)),
                            );
                        }
                        OriginalDetails(a) => {
                            g.fact(crate::lang::t("First gift", "Первый подарок"), date(a.date));
                            g.note = note(a.message.as_ref());
                        }
                    }
                }
                g.fact(
                    crate::lang::t("Issued", "Выпущено"),
                    crate::localized!(
                        "{} of {}",
                        "{} из {}",
                        v.availability_issued,
                        v.availability_total
                    ),
                );
                if v.burned {
                    g.fact(
                        crate::lang::t("Status", "Статус"),
                        crate::lang::t("Burned", "Сожжён"),
                    );
                }
            }
        }
        g
    }
    fn saved(t::SavedStarGift::Gift(v): t::SavedStarGift, u: &[t::User], c: &[t::Chat]) -> Self {
        let mut g = Self::parse(&v.gift, u, c);
        g.hidden = v.unsaved;
        g.pinned = v.pinned_to_top;
        if v.name_hidden {
            g.fact(
                crate::lang::t("Sender", "Отправитель"),
                crate::lang::t("Hidden", "Скрыт"),
            );
        } else if let Some(person) = v.from_id.as_ref().and_then(|p| name(p, u, c)) {
            g.fact(crate::lang::t("Sender", "Отправитель"), person);
        }
        g.fact(crate::lang::t("Received", "Получен"), date(v.date));
        if v.message.is_some() {
            g.note = note(v.message.as_ref());
        }
        if v.refunded {
            g.fact(
                crate::lang::t("Status", "Статус"),
                crate::lang::t("Refunded", "Возвращён"),
            );
        }
        if v.unsaved {
            g.fact(
                crate::lang::t("Visibility", "Видимость"),
                crate::lang::t("Hidden from profile", "Скрыт из профиля"),
            );
        }
        g
    }
    pub fn service(m: &t::Message) -> Option<Box<Self>> {
        let t::Message::Service(s) = m else {
            return None;
        };
        let (raw, msg) = match &s.action {
            t::MessageAction::StarGift(v) => (&v.gift, &v.message),
            t::MessageAction::StarGiftUnique(v) => (&v.gift, &v.message),
            _ => return None,
        };
        let mut g = Self::parse(raw, &[], &[]);
        if msg.is_some() {
            g.note = note(msg.as_ref());
        }
        g.fact(crate::lang::t("Date", "Дата"), date(s.date));
        Some(Box::new(g))
    }
    pub fn caption(&self) -> String {
        self.number
            .map(|n| format!("{} #{}", self.title, n))
            .unwrap_or_else(|| self.title.clone())
    }
}

#[derive(Default, Clone)]
pub struct Query {
    pub peer: Option<i64>,
    slug: Option<String>,
    collection: Option<i32>,
    by_value: bool,
    unique: bool,
    offset: String,
}
#[derive(Default)]
pub struct Page {
    items: Vec<Gift>,
    total: i32,
    next: Option<String>,
    collections: Vec<(i32, String)>,
}
pub async fn fetch(c: Client, peer: t::InputPeer, q: Query) -> anyhow::Result<Page> {
    if let Some(slug) = q.slug {
        let t::payments::UniqueStarGift::Gift(v) =
            c.invoke(&api::GetUniqueStarGift { slug }).await?;
        return Ok(Page {
            items: vec![Gift::parse(&v.gift, &v.users, &v.chats)],
            total: 1,
            ..Default::default()
        });
    }
    let t::payments::SavedStarGifts::Gifts(v) = c
        .invoke(&api::GetSavedStarGifts {
            exclude_unsaved: q.peer.is_some(),
            exclude_saved: false,
            exclude_unlimited: q.unique,
            exclude_unique: false,
            sort_by_value: q.by_value,
            exclude_upgradable: q.unique,
            exclude_unupgradable: q.unique,
            peer_color_available: false,
            exclude_hosted: false,
            peer: peer.clone(),
            collection_id: q.collection,
            offset: q.offset.clone(),
            limit: 30,
        })
        .await?;
    let mut page = Page {
        total: v.count,
        next: v.next_offset.filter(|s| !s.is_empty() && s != &q.offset),
        items: v
            .gifts
            .into_iter()
            .map(|g| Gift::saved(g, &v.users, &v.chats))
            .collect(),
        ..Default::default()
    };
    if q.offset.is_empty()
        && let Ok(Ok(t::payments::StarGiftCollections::Collections(v))) = tokio::time::timeout(
            Duration::from_secs(4),
            c.invoke(&api::GetStarGiftCollections { peer, hash: 0 }),
        )
        .await
    {
        page.collections = v
            .collections
            .into_iter()
            .map(|t::StarGiftCollection::Collection(v)| (v.collection_id, v.title))
            .collect();
    }
    Ok(page)
}

#[derive(Default)]
pub struct Gallery {
    player: gift_motion::Player,
    q: Query,
    page: Page,
    selected: Option<usize>,
    single: bool,
    loading: bool,
    failed: bool,
    serial: u64,
}
impl Gallery {
    pub fn profile(peer: Option<i64>) -> Self {
        Self {
            q: Query {
                peer,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn link(slug: String) -> Self {
        Self {
            q: Query {
                slug: Some(slug),
                ..Default::default()
            },
            single: true,
            ..Default::default()
        }
    }
    pub fn one(g: Gift) -> Self {
        Self {
            page: Page {
                items: vec![g],
                total: 1,
                ..Default::default()
            },
            selected: Some(0),
            single: true,
            serial: 1,
            ..Default::default()
        }
    }
    pub fn accept(&mut self, serial: u64, page: Option<Page>) {
        if serial != self.serial {
            return;
        }
        self.loading = false;
        let Some(mut p) = page else {
            self.failed = true;
            return;
        };
        if self.q.offset.is_empty() {
            self.page = p;
        } else {
            self.page.items.append(&mut p.items);
            self.page.next = p.next;
            self.page.total = p.total;
        }
        if self.single && !self.page.items.is_empty() {
            self.selected = Some(0);
        }
    }
    fn load(&mut self, link: &network::Link) {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(2);
        self.serial = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.failed = link
            .tx
            .send(Request::Gifts(self.serial, self.q.clone()))
            .is_err();
        self.loading = !self.failed;
    }
    fn back(&mut self) -> bool {
        self.player = Default::default();
        self.single || self.selected.take().is_none()
    }
    fn change(&mut self, dir: isize) {
        if let Some(i) = self.selected
            && let Some(n) = i.checked_add_signed(dir)
            && n < self.page.items.len()
        {
            self.selected = Some(n);
        }
    }
    pub fn show(
        &mut self,
        ctx: &Context,
        icons: &mut reactions::Picker,
        link: &network::Link,
    ) -> bool {
        if self.serial == 0 {
            self.load(link);
        }
        let mut close = false;
        let mut back = false;
        let width = (ctx.content_rect().width() - 60.).clamp(280., 412.);
        let height = (ctx.content_rect().height() - 124.).clamp(230., 590.);
        let modal = Modal::new(Id::new("gift-modal"))
            .frame(
                Frame::NONE
                    .corner_radius(24)
                    .fill(tint(22, 29, 41, 252))
                    .stroke(Stroke::new(1_f32, white(24)))
                    .inner_margin(16),
            )
            .backdrop_color(Color32::from_black_alpha(110))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_max_height(height + 52.);
                ui.horizontal(|ui| {
                    if self.selected.is_some() && !self.single {
                        back = icon(
                            ui,
                            "left",
                            crate::lang::t("Back to gifts", "К подаркам"),
                            false,
                        );
                    }
                    ui.label(
                        RichText::new(if self.selected.is_some() {
                            crate::lang::t("Gift", "Подарок")
                        } else {
                            crate::lang::t("Gifts", "Подарки")
                        })
                        .font(font(19., true)),
                    );
                    if !self.single && !self.page.items.is_empty() {
                        ui.colored_label(
                            DIM,
                            if let Some(i) = self.selected {
                                format!("{} / {}", i + 1, self.page.total)
                            } else {
                                self.page.total.to_string()
                            },
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = icon(ui, "close", crate::lang::t("Close", "Закрыть"), false);
                        if !self.single && self.selected.is_some() {
                            if self.selected.is_some_and(|i| i + 1 < self.page.items.len())
                                && icon(ui, "right", crate::lang::t("Next", "Следующий"), false)
                            {
                                self.change(1);
                            }
                            if self.selected.is_some_and(|i| i > 0)
                                && icon(ui, "left", crate::lang::t("Previous", "Предыдущий"), false)
                            {
                                self.change(-1);
                            }
                        }
                    });
                });
                if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                    self.change(-1);
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
                    self.change(1);
                }
                if self.selected.is_none() && !self.single {
                    let mut reload = false;
                    ui.horizontal_wrapped(|ui| {
                        reload |= ui
                            .selectable_value(
                                &mut self.q.unique,
                                false,
                                crate::lang::t("All", "Все"),
                            )
                            .changed();
                        reload |= ui
                            .selectable_value(
                                &mut self.q.unique,
                                true,
                                crate::lang::t("Collectibles", "Коллекционные"),
                            )
                            .changed();
                        if ui
                            .selectable_label(
                                self.q.by_value,
                                crate::lang::t("By price", "По цене"),
                            )
                            .clicked()
                        {
                            self.q.by_value = !self.q.by_value;
                            reload = true;
                        }
                    });
                    if !self.page.collections.is_empty() || self.q.collection.is_some() {
                        ScrollArea::horizontal()
                            .id_salt("gift-collections")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    reload |= ui
                                        .selectable_value(
                                            &mut self.q.collection,
                                            None,
                                            crate::lang::t("All collections", "Все коллекции"),
                                        )
                                        .changed();
                                    for (id, title) in &self.page.collections {
                                        reload |= ui
                                            .selectable_value(
                                                &mut self.q.collection,
                                                Some(*id),
                                                title,
                                            )
                                            .changed();
                                    }
                                });
                            });
                    }
                    if reload && self.serial != 1 {
                        self.q.offset.clear();
                        self.page.items.clear();
                        self.page.next = None;
                        self.page.total = 0;
                        self.load(link);
                    }
                }
                let mut more = false;
                if self.selected.is_none() {
                    self.player = Default::default();
                }
                ScrollArea::vertical()
                    .max_height(height)
                    .id_salt((
                        "gift-list",
                        self.selected,
                        self.q.collection,
                        self.q.unique,
                        self.q.by_value,
                    ))
                    .show(ui, |ui| {
                        if let Some(i) = self.selected {
                            if let Some(g) = self.page.items.get(i) {
                                g.detail(ui, icons, link, &mut self.player);
                            }
                            more = i + 1 == self.page.items.len();
                        } else {
                            let gap = 7.;
                            let w = (ui.available_width() - 2. * gap) / 3.;
                            for (row, items) in self.page.items.chunks(3).enumerate() {
                                let (r, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), w + 15.),
                                    Sense::hover(),
                                );
                                if !ui.is_rect_visible(r) {
                                    continue;
                                }
                                for (column, g) in items.iter().enumerate() {
                                    let idx = row * 3 + column;
                                    let tile = Rect::from_min_size(
                                        r.min + vec2(column as f32 * (w + gap), 0.),
                                        vec2(w, r.height()),
                                    );
                                    let hit = ui
                                        .interact(tile, ui.id().with(idx), Sense::click())
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    g.paint(ui, tile, icons, link, Some(hit.hovered()), None);
                                    if hit.clicked() {
                                        self.selected = Some(idx);
                                    }
                                }
                            }
                            if self.page.items.is_empty() && !self.loading && !self.failed {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(28.);
                                    ui.weak(crate::lang::t(
                                        "No gifts available",
                                        "Нет доступных подарков",
                                    ));
                                    ui.add_space(28.);
                                });
                            }
                            more = ui.is_rect_visible(Rect::from_min_size(
                                ui.next_widget_position(),
                                vec2(4., 8.),
                            ));
                        }
                        if self.loading {
                            ui.vertical_centered(|ui| ui.spinner());
                        }
                        if self.failed {
                            ui.label(crate::lang::t(
                                "Telegram returned no gift details.",
                                "Telegram не вернул данные подарка.",
                            ));
                            if ui.button(crate::lang::t("Retry", "Повторить")).clicked() {
                                self.load(link);
                            }
                        }
                    });
                if more
                    && !self.failed
                    && !self.loading
                    && let Some(next) = self.page.next.take()
                {
                    self.q.offset = next;
                    self.load(link);
                }
            });
        close || ((modal.should_close() || back) && self.back())
    }
}

impl Gift {
    pub fn paint(
        &self,
        ui: &Ui,
        r: Rect,
        icons: &mut reactions::Picker,
        link: &network::Link,
        tile: Option<bool>,
        frame: Option<&TextureHandle>,
    ) {
        let compact = tile.is_some();
        let p = ui.painter_at(r);
        let (center, edge) = self.colors.unwrap_or((
            Color32::from_rgb(62, 95, 121),
            Color32::from_rgb(37, 53, 74),
        ));
        p.rect_filled(r, 16, edge);
        for k in 1..=28 {
            let f = k as f32 / 30.;
            let rect = r.shrink2(vec2(r.width(), r.height()) * f * 0.49);
            p.rect_filled(
                rect,
                rect.height().min(rect.width()) * 0.22,
                edge.lerp_to_gamma(center, f),
            );
        }
        if let Some((id, thumb)) = &self.pattern
            && ui.is_rect_visible(r)
        {
            if !icons.icons.contains_key(id) && icons.loading.len() < 4 && icons.loading.insert(*id)
            {
                let _ = link
                    .tx
                    .send(Request::ReactionIcon(*id, Box::new(thumb.clone())));
            }
            if let Some(Some(tex)) = icons.icons.get(id) {
                for (x, y) in [
                    (0.14, 0.2),
                    (0.27, 0.33),
                    (0.12, 0.57),
                    (0.25, 0.8),
                    (0.86, 0.2),
                    (0.73, 0.33),
                    (0.88, 0.57),
                    (0.75, 0.8),
                ] {
                    let pos = r.min + r.size() * vec2(x, y);
                    p.image(
                        tex.id(),
                        Rect::from_center_size(pos, Vec2::splat(r.height() * 0.13)),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        white(68),
                    );
                }
            }
        }
        if tile == Some(true) {
            p.rect_filled(r, 16, white(18));
        }
        let size = if compact {
            r.width().min(r.height()) * 0.68
        } else {
            r.height() * 0.83
        };
        let at = r.center() - vec2(0., if compact { 9. } else { 0. });
        let img = if let Some((id, thumb)) = &self.image {
            if ui.is_rect_visible(r)
                && !icons.icons.contains_key(id)
                && icons.loading.len() < 4
                && icons.loading.insert(*id)
            {
                let _ = link
                    .tx
                    .send(Request::ReactionIcon(*id, Box::new(thumb.clone())));
            }
            icons.icons.get(id).and_then(Option::as_ref)
        } else {
            None
        };
        if let Some(tex) = frame.or(img) {
            let s = tex.size_vec2();
            let factor = size / s.max_elem();
            Image::new(tex).paint_at(ui, Rect::from_center_size(at, s * factor));
        } else {
            p.circle_filled(at, size * 0.3, white(22));
            glyph(&p, at, "gift", INK);
        }
        if compact {
            let tag = self
                .number
                .map(|n| format!("#{n}"))
                .unwrap_or_else(|| snippet(&self.title, 12));
            let band = Rect::from_center_size(
                r.center_bottom() - vec2(0., 17.),
                vec2(r.width() - 14., 23.),
            );
            p.rect_filled(band, 12, Color32::from_black_alpha(75));
            label(
                &p,
                band.center(),
                Align2::CENTER_CENTER,
                tag,
                12.,
                true,
                INK,
            );
            if self.pinned || self.hidden {
                glyph(
                    &p,
                    r.min + vec2(17., 17.),
                    if self.hidden { "ghost" } else { "pin" },
                    INK,
                );
            }
        }
    }
    fn detail(
        &self,
        ui: &mut Ui,
        icons: &mut reactions::Picker,
        link: &network::Link,
        player: &mut gift_motion::Player,
    ) {
        let h = (ui.available_width() * 0.53).min(210.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let frame = player.frame(self.animation.as_deref(), link, ui.ctx());
        self.paint(ui, r, icons, link, None, frame);
        ui.vertical_centered(|ui| {
            ui.add_space(5.);
            ui.label(RichText::new(self.caption()).font(font(22., true)));
            ui.colored_label(
                DIM,
                if self.number.is_some() {
                    crate::lang::t("Collectible gift", "Коллекционный подарок")
                } else {
                    crate::lang::t("Telegram gift", "Подарок Telegram")
                },
            );
        });
        if !self.note.is_empty() {
            ui.add_space(4.);
            ui.label(&self.note);
        }
        ui.add_space(5.);
        Frame::NONE
            .fill(white(12))
            .corner_radius(15)
            .inner_margin(13)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (k, v) in &self.facts {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui(vec2(122., 20.), |ui| {
                            ui.set_min_width(122.);
                            ui.colored_label(DIM, k);
                        });
                        ui.add(Label::new(RichText::new(v).strong()).wrap());
                    });
                }
            });
        if !self.slug.is_empty()
            && ui
                .add_sized(
                    [ui.available_width(), 38.],
                    Button::new(
                        RichText::new(crate::lang::t("Copy link", "Копировать ссылку")).color(MINT),
                    ),
                )
                .clicked()
        {
            ui.ctx()
                .copy_text(format!("https://t.me/nft/{}", self.slug));
        }
    }
}

impl Gallery {
    pub fn demo() -> Self {
        let items = [
            ("Голубая звезда", 0x6daecd, 0x235887),
            ("Лунный свет", 0xa88be0, 0x4d4487),
            ("Удача", 0x84d0aa, 0x276961),
            ("Закат", 0xf4ac80, 0x9b4953),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (title, c, e))| Gift {
            title: title.into(),
            number: Some(284 + i as i32),
            colors: Some((rgb(c), rgb(e))),
            facts: vec![
                (
                    crate::lang::t("Model", "Модель").into(),
                    "Aurora · 2,5 %".into(),
                ),
                (
                    crate::lang::t("Background", "Фон").into(),
                    "Twilight · 1,4 %".into(),
                ),
                (
                    crate::lang::t("Pattern", "Узор").into(),
                    "Stars · 0,7 %".into(),
                ),
                (
                    crate::lang::t("Issued", "Выпущено").into(),
                    "428 из 1 000".into(),
                ),
            ],
            ..Default::default()
        })
        .collect();
        Self {
            page: Page {
                items,
                total: 4,
                ..Default::default()
            },
            serial: 1,
            ..Default::default()
        }
    }
}
#[test]
fn gallery_state() {
    let mut g = Gallery::demo();
    g.selected = Some(0);
    g.change(-1);
    assert_eq!(g.selected, Some(0));
    g.change(1);
    assert_eq!(g.selected, Some(1));
    assert!(!g.back());
    assert!(g.back());
    g.accept(42, None);
    assert!(!g.failed);
    g.q.offset = "next".into();
    g.accept(
        1,
        Some(Page {
            items: vec![Gift::default()],
            total: 5,
            ..Default::default()
        }),
    );
    assert_eq!(g.page.items.len(), 5);
    assert_eq!(
        rarity(&t::StarGiftAttributeRarity::Rarity(
            tl::types::StarGiftAttributeRarity { permille: 23 }
        )),
        "2.3 %"
    );
}
#[cfg(feature = "preview")]
impl Gallery {
    pub fn preview_detail(&mut self) {
        self.selected = Some(0);
    }
}
