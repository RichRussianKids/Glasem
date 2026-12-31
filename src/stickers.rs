//! An account-scoped picker. Request images lazily, never write them to disk,
//! and attach a sticker to a draft before sending it.
use super::*;
use crate::lang::t;
use anyhow::{Result, ensure};
use grammers_client::{
    Client,
    media::{Document, Media},
    tl,
};
use std::sync::{Arc, mpsc};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone)]
pub struct Card {
    pub emoji: String,
    pub doc: Document,
}
impl Card {
    pub fn from_media(media: Media) -> Option<Arc<Self>> {
        let Media::Sticker(sticker) = media else {
            return None;
        };
        let doc = &sticker.document;
        if doc.is_spoiler() || doc.raw.ttl_seconds.is_some() {
            return None;
        }
        Some(Arc::new(Self {
            emoji: sticker.emoji().to_owned(),
            doc: sticker.document,
        }))
    }
    fn parse(raw: tl::enums::Document) -> Option<Arc<Self>> {
        let tl::enums::Document::Document(data) = &raw else {
            return None;
        };
        let emoji = data.attributes.iter().find_map(|attr| match attr {
            tl::enums::DocumentAttribute::Sticker(s) if !s.mask => Some(s.alt.clone()),
            _ => None,
        })?;
        let doc = Document::from_raw_media(tl::types::MessageMediaDocument {
            nopremium: false,
            spoiler: false,
            video: false,
            round: false,
            voice: false,
            document: Some(raw),
            alt_documents: None,
            video_cover: None,
            video_timestamp: None,
            ttl_seconds: None,
        });
        Some(Arc::new(Self { emoji, doc }))
    }
    fn key(&self) -> i64 {
        self.doc.id()
    }
    pub fn title(&self) -> String {
        format!("{}  {}", self.emoji, t("Sticker", "Стикер"))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Emoji,
    Recent,
    Favorites,
    Set(i64, i64),
    Search(String),
}
struct Pack {
    name: String,
    tab: Tab,
}
enum Job {
    List,
    Page(Tab),
    Image(Arc<Card>),
    Save(Arc<Card>, bool),
}
enum Reply {
    Packs(Vec<Pack>),
    Page(Tab, Option<Vec<Arc<Card>>>),
    Image(i64, Option<ColorImage>),
    Saved(Arc<Card>, bool, bool),
}
pub struct Task {
    job: Job,
    tx: mpsc::Sender<Reply>,
}
async fn page(c: &Client, tab: Tab) -> Result<Vec<Arc<Card>>> {
    use tl::{enums::messages as e, functions::messages as f};
    let raw = match tab {
        Tab::Emoji => vec![],
        Tab::Recent => match c
            .invoke(&f::GetRecentStickers {
                attached: false,
                hash: 0,
            })
            .await?
        {
            e::RecentStickers::Stickers(v) => v.stickers,
            _ => vec![],
        },
        Tab::Favorites => match c.invoke(&f::GetFavedStickers { hash: 0 }).await? {
            e::FavedStickers::Stickers(v) => v.stickers,
            _ => vec![],
        },
        Tab::Set(id, access_hash) => match c
            .invoke(&f::GetStickerSet {
                stickerset: tl::types::InputStickerSetId { id, access_hash }.into(),
                hash: 0,
            })
            .await?
        {
            e::StickerSet::Set(v) => v.documents,
            _ => vec![],
        },
        Tab::Search(emoticon) => match c.invoke(&f::GetStickers { emoticon, hash: 0 }).await? {
            e::Stickers::Stickers(v) => v.stickers,
            _ => vec![],
        },
    };
    Ok(raw.into_iter().filter_map(Card::parse).collect())
}
async fn packs(c: &Client) -> Result<Vec<Pack>> {
    let tl::enums::messages::AllStickers::Stickers(v) = c
        .invoke(&tl::functions::messages::GetAllStickers { hash: 0 })
        .await?
    else {
        return Ok(vec![]);
    };
    Ok(v.sets
        .into_iter()
        .filter_map(|tl::enums::StickerSet::Set(s)| {
            (!s.masks && !s.emojis && !s.archived).then_some(Pack {
                name: s.title,
                tab: Tab::Set(s.id, s.access_hash),
            })
        })
        .collect())
}
async fn image(c: Client, card: Arc<Card>) -> Result<ColorImage> {
    let doc = &card.doc;
    if doc.mime_type() == Some("image/webp")
        && let Some(n) = doc.size()
        && (1..=512 * 1024).contains(&n)
    {
        let mut bytes = Vec::with_capacity(n);
        let mut dl = c.iter_download(doc);
        while let Some(chunk) = dl.next().await? {
            ensure!(chunk.len() <= n - bytes.len(), "Size");
            bytes.extend(chunk);
            if bytes.len() == n {
                break;
            }
        }
        let decoded = tokio::task::spawn_blocking(move || decode_webp(&bytes)).await?;
        if let Ok(image) = decoded {
            return Ok(image);
        }
    }
    let thumbs = doc
        .thumbs()
        .into_iter()
        .filter(|s| !matches!(s, grammers_client::media::PhotoSize::Path(_)))
        .collect();
    network::sized_preview(c, thumbs, false).await
}
fn decode_webp(bytes: &[u8]) -> Result<ColorImage> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::WebP);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(8 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode()?.thumbnail(192, 192).into_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        &img,
    ))
}
impl Task {
    pub async fn run(self, client: Result<Client>, ctx: Context) {
        use tokio::time::timeout;
        let timeout_len = Duration::from_secs(18);
        let reply = match self.job {
            Job::Image(card) => {
                let key = card.key();
                let img = timeout(timeout_len, async { image(client?, card).await })
                    .await
                    .ok()
                    .and_then(Result::ok);
                Reply::Image(key, img)
            }
            Job::List => {
                let list = timeout(timeout_len, async { packs(&client?).await })
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or_default();
                Reply::Packs(list)
            }
            Job::Page(tab) => {
                let rows = timeout(timeout_len, async { page(&client?, tab.clone()).await })
                    .await
                    .ok()
                    .and_then(Result::ok);
                Reply::Page(tab, rows)
            }
            Job::Save(card, save) => {
                let ok = if let Ok(c) = client {
                    matches!(
                        timeout(
                            timeout_len,
                            c.invoke(&tl::functions::messages::FaveSticker {
                                id: card.doc.to_raw_input_document(),
                                unfave: !save
                            })
                        )
                        .await,
                        Ok(Ok(true))
                    )
                } else {
                    false
                };
                Reply::Saved(card, save, ok)
            }
        };
        let _ = self.tx.send(reply);
        ctx.request_repaint();
    }
}

#[derive(Default)]
pub struct Panel {
    pipe: Option<(mpsc::Sender<Reply>, mpsc::Receiver<Reply>)>,
    tab: Tab,
    rows: Vec<Arc<Card>>,
    packs: Vec<Pack>,
    listed: bool,
    pending: bool,
    failed: bool,
    search: String,
    pending_icons: std::collections::HashSet<i64>,
    art: HashMap<i64, Option<TextureHandle>>,
    order: std::collections::VecDeque<i64>,
    motion: gift_motion::Player,
    result: Option<(&'static str, Instant)>,
}
impl Panel {
    fn ask(&mut self, link: &Link, job: Job) -> bool {
        let tx = self.pipe.get_or_insert_with(mpsc::channel).0.clone();
        link.tx.send(Request::Stickers(Task { job, tx })).is_ok()
    }
    fn navigate(&mut self, link: &Link, to: Tab) {
        self.tab = to.clone();
        self.rows.clear();
        self.failed = false;
        if to != Tab::Emoji && !self.listed {
            self.listed = self.ask(link, Job::List);
        }
        self.pending = to != Tab::Emoji && self.ask(link, Job::Page(to));
    }
    pub fn poll(&mut self, ctx: &Context) {
        let Some((_, rx)) = &self.pipe else {
            return;
        };
        while let Ok(reply) = rx.try_recv() {
            match reply {
                Reply::Packs(v) => self.packs = v,
                Reply::Image(id, img) => {
                    self.pending_icons.remove(&id);
                    while self.order.len() >= 160 {
                        if let Some(old) = self.order.pop_front() {
                            self.art.remove(&old);
                        }
                    }
                    self.order.push_back(id);
                    self.art.insert(
                        id,
                        img.map(|img| ctx.load_texture("sticker", img, TextureOptions::LINEAR)),
                    );
                }
                Reply::Page(tab, rows) => {
                    if self.tab == tab {
                        self.pending = false;
                        self.failed = rows.is_none();
                        self.rows = rows.unwrap_or_default();
                    }
                }
                Reply::Saved(card, save, ok) => {
                    if ok && self.tab == Tab::Favorites {
                        self.rows.retain(|v| v.key() != card.key());
                        if save {
                            self.rows.insert(0, card);
                        }
                    }
                    self.result = Some((
                        if !ok {
                            t("Couldn't update favorites", "Не удалось изменить избранное")
                        } else if save {
                            t("Added to favorites", "Добавлено в избранное")
                        } else {
                            t("Removed from favorites", "Удалено из избранного")
                        },
                        Instant::now(),
                    ));
                }
            }
        }
    }
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        link: &Link,
        card: &Arc<Card>,
        side: f32,
        interactive: bool,
    ) -> Response {
        let (r, hit) = ui.allocate_exact_size(
            Vec2::splat(side),
            if interactive {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if !ui.is_rect_visible(r) {
            return hit;
        }
        let id = card.key();
        if !self.art.contains_key(&id)
            && self.pending_icons.len() < 5
            && !self.pending_icons.contains(&id)
            && self.ask(link, Job::Image(card.clone()))
        {
            self.pending_icons.insert(id);
        }
        let hover = hit.contains_pointer();
        if hover && interactive {
            ui.painter().rect_filled(r, 12, white(24));
        }
        let mut texture = self.art.get(&id).and_then(Option::as_ref);
        if hover && card.doc.mime_type() == Some("application/x-tgsticker") {
            let doc = (id, card.doc.clone());
            texture = self.motion.frame(Some(&doc), link, ui.ctx()).or(texture);
        }
        if let Some(tex) = texture {
            let size = tex.size_vec2() * (side - 8.) / tex.size_vec2().max_elem().max(1.);
            ui.painter().image(
                tex.id(),
                Rect::from_center_size(r.center(), size),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else if self.art.contains_key(&id) {
            label(
                ui.painter(),
                r.center(),
                Align2::CENTER_CENTER,
                &card.emoji,
                27.,
                false,
                INK,
            );
        } else {
            ui.painter()
                .circle_filled(r.center(), side * 0.23, white(18));
        }
        hit
    }
}

const GROUPS: [(&str, &str, &str); 6] = [
    (
        "Faces",
        "Лица",
        "😀😃😄😁😆😅😂🤣🥲😊😇🙂🙃😉😌😍🥰😘😗😙😚😋😛😝😜🤪🤨🧐🤓😎🥸🤩🥳😏😒😞😔😟😕🙁☹️😣😖😫😩🥺😢😭😤😠😡🤬🤯😳🥵🥶😱😨😰😥😓🤗🤔🫡🤭🫢🫣🤫🤥😶🫥😐😑😬🫠🙄😯😦😧😮😲🥱😴🤤😪😮‍💨😵🤐🥴🤢🤮🤧😷🤒🤕🤑🤠😈👿👻💀☠️👽🤖🎃😺😸😹😻😼😽🙀😿😾",
    ),
    (
        "Hands",
        "Жесты",
        "👋🤚🖐️✋🖖👌🤌🤏✌️🤞🫰🤟🤘🤙👈👉👆👇☝️🫵👍👎✊👊🤛🤜👏🙌🫶👐🤲🤝🙏✍️💅🤳💪🦾🧠👀👁️👄💋",
    ),
    (
        "Hearts & symbols",
        "Сердца и символы",
        "❤️🧡💛💚💙💜🖤🤍🤎🩶🩷🩵💔❤️‍🔥❤️‍🩹❣️💕💞💓💗💖💘💝💟💯💢💥🔥✨💫⭐️🌟⚡️💤💭💬✅❌⭕️⚠️❗️❓🔴🟠🟡🟢🔵🟣⚫️⚪️⬆️⬇️⬅️➡️",
    ),
    (
        "Nature",
        "Природа",
        "🐶🐱🐭🐹🐰🦊🐻🐼🐨🐯🦁🐮🐷🐸🐵🙈🙉🙊🐧🐦🐤🦆🦉🐺🦄🐝🦋🐌🐞🐢🐍🐙🐠🐳🐬🦈🐈🐕🐾🌵🌲🌳🍀🍁🌷🌹🌻🌸🌍🌙☀️⛅️☁️🌧️❄️🌊🌈",
    ),
    (
        "Food",
        "Еда",
        "🍏🍎🍐🍊🍋🍌🍉🍇🍓🫐🍒🍑🥭🍍🥝🍅🥑🌶️🌽🍞🥐🥖🧀🍳🥞🍔🍟🍕🌭🌮🥗🍜🍣🍤🍦🎂🍰🍭🍫🍿🍩🍪☕️🍵🥤",
    ),
    (
        "Activities",
        "Занятия",
        "⚽️🏀🏈⚾️🎾🎱🏓🏒⛷️🏋️🏆🥇🎯🎮🎲🎨🎬🎤🎧🎵🎶🎹🎸🎺🎻🚗🚀✈️🏡🏖️📱💻📷📺💡🔑🧸🎁🎈🎊🎉✉️📚📌📎💎🛠️",
    ),
];
fn insert(ctx: &Context, editor: Id, d: &mut Draft, glyph: &str) {
    let mut state = TextEdit::load_state(ctx, editor).unwrap_or_default();
    let n = d.text.chars().count();
    let r = state
        .cursor
        .char_range()
        .map(|c| c.as_sorted_char_range())
        .filter(|r| r.end <= n)
        .unwrap_or(n..n);
    let at = |i| d.text.char_indices().nth(i).map_or(d.text.len(), |x| x.0);
    let bytes = at(r.start)..at(r.end);
    let old = d.text.clone();
    d.text.replace_range(bytes, glyph);
    d.marks.rebase(&old, &d.text, Some(r.clone()));
    let cursor = text::CCursor::new(r.start + glyph.chars().count());
    state
        .cursor
        .set_char_range(Some(text::CCursorRange::one(cursor)));
    state.store(ctx, editor);
    ctx.memory_mut(|m| m.request_focus(editor));
}
impl Panel {
    fn emoji_grid(&self, ui: &mut Ui, d: &mut Draft, editor: Id) {
        ScrollArea::vertical()
            .id_salt("emoji")
            .max_height(280.)
            .show(ui, |ui| {
                for (en, ru, chars) in GROUPS {
                    ui.weak(t(en, ru));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(1.);
                        for g in chars.graphemes(true) {
                            let (r, hit) = ui.allocate_exact_size(Vec2::splat(35.), Sense::click());
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            if hit.hovered() {
                                ui.painter().rect_filled(r, 9, white(24));
                            }
                            label(
                                ui.painter(),
                                r.center(),
                                Align2::CENTER_CENTER,
                                g,
                                22.,
                                false,
                                INK,
                            );
                            if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                insert(ui.ctx(), editor, d, g);
                            }
                        }
                    });
                }
            });
    }
    fn sticker_grid(&mut self, ui: &mut Ui, d: &mut Draft, link: &Link) {
        let enabled = d.edit.is_none() && d.text.is_empty() && !d.has_attachment();
        if !enabled {
            ui.weak(t(
                "Stickers need an empty message",
                "Для стикера нужно пустое сообщение",
            ));
        }
        let mut to = None;
        ui.horizontal(|ui| {
            let response = ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text(t("Sticker emoji or pack", "Эмодзи или название набора"))
                    .desired_width(220.)
                    .char_limit(64),
            );
            if (response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                || icon(ui, "search", t("Find by emoji", "Найти по эмодзи"), false))
                && !self.search.trim().is_empty()
            {
                to = Some(Tab::Search(self.search.trim().to_owned()));
            }
            if icon(ui, "refresh", t("Refresh", "Обновить"), false) {
                self.listed = false;
                self.art.retain(|_, v| v.is_some());
                to = Some(self.tab.clone());
            }
        });
        if !self.packs.is_empty() {
            let query = self.search.to_lowercase();
            ScrollArea::horizontal()
                .id_salt("packs")
                .max_height(42.)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for pack in &self.packs {
                            if query.is_empty()
                                || pack.name.to_lowercase().contains(&query)
                                || self.tab == pack.tab
                            {
                                let name: String = pack.name.chars().take(24).collect();
                                if ui
                                    .selectable_label(self.tab == pack.tab, name)
                                    .on_hover_text(&pack.name)
                                    .clicked()
                                {
                                    self.search.clear();
                                    to = Some(pack.tab.clone());
                                }
                            }
                        }
                    });
                });
        }
        if let Some(tab) = to {
            self.navigate(link, tab);
        }
        if self.failed {
            ui.weak(t(
                "Unable to load stickers. Try refreshing.",
                "Не удалось загрузить стикеры. Обновите список.",
            ));
        } else if self.pending {
            ui.spinner();
        } else if self.rows.is_empty() {
            ui.weak(t("No stickers here yet", "Здесь пока нет стикеров"));
        } else {
            ScrollArea::vertical()
                .id_salt(format!("{:?}", self.tab))
                .max_height(234.)
                .show(ui, |ui| {
                    let mut i = 0;
                    while i < self.rows.len() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            for _ in 0..4 {
                                let Some(card) = self.rows.get(i).cloned() else {
                                    break;
                                };
                                i += 1;
                                let hit = self.draw(ui, link, &card, 76., true);
                                if enabled && hit.clicked() {
                                    d.sticker = Some(card.clone());
                                    ui.close();
                                }
                                let add = self.tab != Tab::Favorites;
                                hit.on_hover_cursor(CursorIcon::PointingHand)
                                    .context_menu(|ui| {
                                        if ui
                                            .button(if add {
                                                t("Add to favorites", "Добавить в избранное")
                                            } else {
                                                t("Remove from favorites", "Убрать из избранного")
                                            })
                                            .clicked()
                                        {
                                            self.ask(link, Job::Save(card, add));
                                            ui.close();
                                        }
                                    });
                            }
                        });
                    }
                });
        }
        if let Some((s, time)) = self.result
            && time.elapsed() < Duration::from_secs(3)
        {
            ui.weak(s);
            ui.ctx().request_repaint_after(Duration::from_secs(3));
        }
    }
    pub fn button(
        &mut self,
        ui: &mut Ui,
        link: &Link,
        d: &mut Draft,
        editor: Id,
        prefs: &Settings,
        live: bool,
    ) {
        let (r, button) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
        if button.hovered() {
            ui.painter().rect_filled(r, 10, white(25));
        }
        glyph(ui.painter(), r.center(), "smile", INK);
        let hit = button
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(t("Emoji & stickers", "Эмодзи и стикеры"));
        Popup::menu(&hit)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .align(RectAlign::TOP_END)
            .gap(10.)
            .frame(Frame::NONE)
            .show(|ui| {
                present::popup(
                    ui,
                    (prefs.menu_color, prefs.menu_alpha, prefs.menu_blur),
                    |ui| {
                        ui.set_width(334.);
                        ui.spacing_mut().item_spacing = vec2(4., 4.);
                        ui.spacing_mut().button_padding = vec2(8., 4.);
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(self.tab == Tab::Emoji, t("Emoji", "Эмодзи"))
                                .clicked()
                            {
                                self.navigate(link, Tab::Emoji);
                            }
                            if live {
                                if ui
                                    .selectable_label(
                                        self.tab == Tab::Recent,
                                        t("Recent", "Недавние"),
                                    )
                                    .clicked()
                                {
                                    self.navigate(link, Tab::Recent);
                                }
                                if ui
                                    .selectable_label(
                                        self.tab == Tab::Favorites,
                                        t("Favorites", "Избранные"),
                                    )
                                    .clicked()
                                {
                                    self.navigate(link, Tab::Favorites);
                                }
                            }
                            if icon(ui, "close", t("Close", "Закрыть"), false) {
                                ui.close();
                            }
                        });
                        ui.separator();
                        if self.tab == Tab::Emoji {
                            self.emoji_grid(ui, d, editor);
                        } else if live {
                            self.sticker_grid(ui, d, link);
                        }
                    },
                );
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emoji_inserts_at_character_cursor() {
        let ctx = Context::default();
        let id = Id::new("compose");
        let mut d = Draft {
            text: "😅 !".into(),
            ..Default::default()
        };
        let mut state = text_edit::TextEditState::default();
        state
            .cursor
            .set_char_range(Some(text::CCursorRange::one(text::CCursor::new(1))));
        state.store(&ctx, id);
        insert(&ctx, id, &mut d, "👨‍👧");
        insert(&ctx, id, &mut d, "🫶");
        assert_eq!(d.text, "😅👨‍👧🫶 !");
    }
    #[test]
    fn bounded_static_image() {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(512, 256, image::Rgba([4, 8, 2, 100]))
            .write_to(&mut bytes, image::ImageFormat::WebP)
            .unwrap();
        let img = decode_webp(bytes.get_ref()).unwrap();
        assert_eq!(img.size, [192, 96]);
        assert_eq!(img.pixels[0].a(), 100);
        assert!(decode_webp(&[1, 2, 3]).is_err());
    }
}
