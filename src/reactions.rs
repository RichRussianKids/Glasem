use super::*;
use grammers_client::{Client, tl};
use tl::functions::messages as api;
pub struct Item {
    label: String,
    title: String,
    id: Option<i64>,
    thumb: Option<grammers_client::media::PhotoSize>,
}
#[derive(Default)]
pub struct Catalog {
    premium: bool,
    items: Vec<Item>,
}
#[derive(Default)]
pub struct Picker {
    pub target: Option<(i64, i32)>,
    pub catalog: Catalog,
    query: String,
    pub search: Option<String>,
    pub found: Vec<Item>,
    pub loading: std::collections::HashSet<i64>,
    pub icons: HashMap<i64, Option<TextureHandle>>,
}
pub fn standard(s: &str) -> tl::enums::Reaction {
    tl::types::ReactionEmoji { emoticon: s.into() }.into()
}
async fn custom(client: &Client, ids: Vec<i64>) -> Vec<Item> {
    let mut items = vec![];
    for batch in ids.chunks(100) {
        if let Ok(docs) = client
            .invoke(&api::GetCustomEmojiDocuments {
                document_id: batch.to_vec(),
            })
            .await
        {
            for doc in docs {
                if let tl::enums::Document::Document(d) = &doc {
                    for a in &d.attributes {
                        if let tl::enums::DocumentAttribute::CustomEmoji(e) = a {
                            items.push(Item {
                                title: format!("Premium · {}", d.id),
                                label: e.alt.clone(),
                                thumb: grammers_client::media::Document::from_raw_media(
                                    tl::types::MessageMediaDocument {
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
                                    },
                                )
                                .thumbs()
                                .into_iter()
                                .filter(|v| v.size() > 0 && v.size() < 384 * 1024)
                                .max_by_key(|v| v.size()),
                                id: Some(d.id),
                            });
                            break;
                        }
                    }
                }
            }
        }
    }
    items
}
pub async fn search(c: &Client, q: &str) -> Vec<Item> {
    if let Ok(id) = q.parse::<i64>() {
        return custom(c, vec![id]).await;
    }
    if let Ok(tl::enums::EmojiList::List(l)) = c
        .invoke(&api::SearchCustomEmoji {
            emoticon: q.into(),
            hash: 0,
        })
        .await
    {
        return custom(c, l.document_id).await;
    }
    vec![]
}
pub async fn load(c: &Client, premium: bool) -> Catalog {
    let mut items = vec![];
    if let Ok(tl::enums::messages::AvailableReactions::Reactions(v)) =
        c.invoke(&api::GetAvailableReactions { hash: 0 }).await
    {
        for tl::enums::AvailableReaction::Reaction(r) in v.reactions {
            if !r.inactive && (premium || !r.premium) {
                items.push(Item {
                    label: r.reaction,
                    title: r.title,
                    id: None,
                    thumb: None,
                });
            }
        }
    }
    if premium
        && let Ok(tl::enums::messages::Reactions::Reactions(v)) = c
            .invoke(&api::GetRecentReactions { limit: 50, hash: 0 })
            .await
    {
        items.extend(
            custom(
                c,
                v.reactions
                    .into_iter()
                    .filter_map(|r| {
                        if let tl::enums::Reaction::CustomEmoji(e) = r {
                            Some(e.document_id)
                        } else {
                            None
                        }
                    })
                    .collect(),
            )
            .await,
        );
    }
    Catalog { premium, items }
}
impl Picker {
    pub fn matches(&self, q: &str) -> bool {
        self.target.is_some() && self.query.trim().to_lowercase() == q
    }
    pub fn show(
        &mut self,
        ctx: &Context,
        enabled: bool,
        link: &network::Link,
    ) -> Option<(i64, i32, tl::enums::Reaction)> {
        let (id, mid) = self.target?;
        let mut open = true;
        let mut selected = None;
        Window::new(crate::lang::t("Reactions", "Реакции"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(354.)
            .show(ctx, |ui| {
                if ui
                    .add(
                        TextEdit::singleline(&mut self.query)
                            .desired_width(f32::INFINITY)
                            .hint_text(crate::lang::t(
                                "Search by name or emoji",
                                "Поиск по названию или эмодзи",
                            )),
                    )
                    .changed()
                {
                    self.found.clear();
                    self.search = None;
                }
                let q = self.query.trim().to_lowercase();
                if self.catalog.premium
                    && !q.is_empty()
                    && ui
                        .button(crate::lang::t(
                            "Find Premium emoji by emoji or ID",
                            "Найти Premium по эмодзи или ID",
                        ))
                        .clicked()
                {
                    self.search = Some(q.clone());
                }
                if self.catalog.items.is_empty() {
                    ui.weak(crate::lang::t(
                        "Reaction catalog unavailable",
                        "Каталог реакций пока недоступен",
                    ));
                }
                ScrollArea::vertical().max_height(344.).show(ui, |ui| {
                    for (head, list) in
                        [("Premium", &self.found), ("Telegram", &self.catalog.items)]
                    {
                        if list.is_empty() {
                            continue;
                        }
                        if head == "Premium" {
                            ui.colored_label(MINT, head);
                        }
                        ui.spacing_mut().item_spacing = vec2(4., 4.);
                        ui.spacing_mut().button_padding = vec2(1., 1.);
                        ui.horizontal_wrapped(|ui| {
                            for item in list {
                                if head != "Premium"
                                    && !item.label.contains(&q)
                                    && !item.title.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                let button = if let Some(t) = item
                                    .id
                                    .and_then(|id| self.icons.get(&id))
                                    .and_then(Option::as_ref)
                                {
                                    Button::image(Image::new((t.id(), Vec2::splat(30.))))
                                } else {
                                    Button::new(RichText::new(&item.label).size(24.))
                                };
                                let response = ui
                                    .add_enabled(
                                        enabled,
                                        button.min_size(Vec2::splat(39.)).corner_radius(13),
                                    )
                                    .on_hover_text(&item.title);
                                if ui.is_rect_visible(response.rect)
                                    && let (Some(key), Some(thumb)) = (item.id, &item.thumb)
                                    && !self.icons.contains_key(&key)
                                    && self.loading.len() < 4
                                    && self.loading.insert(key)
                                {
                                    let _ = link
                                        .tx
                                        .send(Request::ReactionIcon(key, Box::new(thumb.clone())));
                                }
                                if response.clicked() {
                                    let r = if let Some(document_id) = item.id {
                                        tl::types::ReactionCustomEmoji { document_id }.into()
                                    } else {
                                        standard(&item.label)
                                    };
                                    selected = Some((id, mid, r));
                                }
                            }
                        });
                    }
                });
            });
        if !open || selected.is_some() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.target = None;
            self.query.clear();
            self.found.clear();
        }
        selected
    }
}
pub fn toggle(
    counts: &[tl::enums::ReactionCount],
    choice: &tl::enums::Reaction,
    premium: bool,
) -> Vec<tl::enums::Reaction> {
    use tl::enums::{Reaction, ReactionCount::Count};
    let mut ordered = counts
        .iter()
        .filter_map(|Count(c)| match &c.reaction {
            Reaction::Emoji(_) | Reaction::CustomEmoji(_) => {
                Some((c.chosen_order?, c.reaction.clone()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    ordered.sort_by_key(|r| r.0);
    let mut result = ordered.into_iter().map(|(_, r)| r).collect::<Vec<_>>();
    if let Some(i) = result.iter().position(|v| match (v, choice) {
        (Reaction::CustomEmoji(a), Reaction::CustomEmoji(b)) => a.document_id == b.document_id,
        (Reaction::Emoji(a), Reaction::Emoji(b)) => a.emoticon == b.emoticon,
        _ => false,
    }) {
        result.remove(i);
    } else {
        result.push(choice.clone());
    }
    let limit = if premium { 3 } else { 1 };
    result.drain(..result.len().saturating_sub(limit));
    result
}
#[test]
fn toggle_keeps_only_permitted_reactions() {
    let counts = ["🔥", "❤", "👍"].map(|s| {
        tl::enums::ReactionCount::Count(tl::types::ReactionCount {
            chosen_order: Some(1),
            reaction: standard(s),
            count: 1,
        })
    });
    assert_eq!(toggle(&counts, &standard("🔥"), true).len(), 2);
    assert_eq!(toggle(&counts, &standard("👏"), true).len(), 3);
    assert_eq!(toggle(&counts, &standard("👏"), false).len(), 1);
    assert!(toggle(&counts[..1], &standard("🔥"), false).is_empty());
}
