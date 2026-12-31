use super::*;
use crate::{lang::t, network::Event};
use anyhow::Result;
use grammers_client::{
    Client,
    media::{Document, Photo, PhotoSize},
    tl,
};
use grammers_session::types::PeerRef;
use tl::functions::stories as api;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Active,
    Pinned,
    Archive,
    Avatars,
}
impl Kind {
    fn title(self) -> &'static str {
        match self {
            Self::Active => t("Stories", "Истории"),
            Self::Pinned => t("Highlights", "Закреплённые"),
            Self::Archive => t("Story archive", "Архив историй"),
            Self::Avatars => t("Profile photos", "Фото профиля"),
        }
    }
}
pub struct Slide {
    id: i32,
    date: i32,
    expires: i32,
    caption: String,
    video: bool,
    liked: bool,
    sizes: Vec<PhotoSize>,
}
pub struct Deck {
    chat: i64,
    kind: Kind,
    name: String,
    own: bool,
    rows: Vec<Slide>,
    index: usize,
    image: Option<TextureHandle>,
    cursor: i32,
}
pub enum Job {
    Load(Kind, i32),
    Image(usize, Vec<PhotoSize>),
    Like(i32, bool),
    Viewed(i32),
}
pub enum Reply {
    Rows(Vec<Slide>, i32),
    Image(usize, ColorImage),
    Liked(i32, bool),
    Seen,
}
pub async fn run(client: Client, peer: PeerRef, id: i64, job: Job) -> Result<Event> {
    use tl::enums::{
        MessageMedia, Reaction, StoryItem,
        stories::{PeerStories, Stories},
    };
    let reply = match job {
        Job::Viewed(mid) => {
            client
                .invoke(&api::IncrementStoryViews {
                    peer: peer.into(),
                    id: vec![mid],
                })
                .await?;
            Reply::Seen
        }
        Job::Like(mid, on) => {
            client
                .invoke(&api::SendReaction {
                    peer: peer.into(),
                    story_id: mid,
                    add_to_recent: false,
                    reaction: if on {
                        tl::types::ReactionEmoji {
                            emoticon: "❤".into(),
                        }
                        .into()
                    } else {
                        Reaction::Empty
                    },
                })
                .await?;
            Reply::Liked(mid, on)
        }
        Job::Image(index, sizes) => {
            Reply::Image(index, network::sized_preview(client, sizes, true).await?)
        }
        Job::Load(Kind::Avatars, _) => {
            let mut iter = client.iter_profile_photos(peer);
            let mut rows = vec![];
            while rows.len() < 100 {
                let Some(p) = iter.next().await? else { break };
                rows.push(Slide {
                    id: 0,
                    date: 0,
                    expires: 0,
                    caption: String::new(),
                    video: false,
                    liked: false,
                    sizes: p.thumbs(),
                });
            }
            Reply::Rows(rows, 0)
        }
        Job::Load(kind, offset_id) => {
            let (list, total) = if kind == Kind::Active {
                let PeerStories::Stories(r) = client
                    .invoke(&api::GetPeerStories { peer: peer.into() })
                    .await?;
                let tl::enums::PeerStories::Stories(s) = r.stories;
                (s.stories, 0)
            } else {
                let Stories::Stories(s) = if kind == Kind::Archive {
                    client
                        .invoke(&api::GetStoriesArchive {
                            peer: peer.into(),
                            offset_id,
                            limit: 40,
                        })
                        .await?
                } else {
                    client
                        .invoke(&api::GetPinnedStories {
                            peer: peer.into(),
                            offset_id,
                            limit: 40,
                        })
                        .await?
                };
                (s.stories, s.count)
            };
            let mut rows = vec![];
            let mut cursor = 0;
            let page_size = list.len();
            for item in list {
                let StoryItem::Item(s) = item else { continue };
                let s = *s;
                cursor = s.id;
                if kind == Kind::Active
                    && i64::from(s.expire_date) <= chrono::Utc::now().timestamp()
                {
                    continue;
                }
                let (video, sizes) = match s.media {
                    MessageMedia::Photo(p) if !p.spoiler => {
                        (false, Photo::from_raw_media(p).thumbs())
                    }
                    MessageMedia::Document(d) if !d.spoiler => {
                        (true, Document::from_raw_media(d).thumbs())
                    }
                    _ => continue,
                };
                rows.push(Slide{id:s.id,date:s.date,expires:s.expire_date,caption:s.caption.unwrap_or_default(),video,liked:matches!(s.sent_reaction,Some(Reaction::Emoji(e)) if e.emoticon.starts_with('❤')),sizes});
            }
            if page_size < 40 || total <= rows.len() as i32 || cursor == offset_id {
                cursor = 0;
            }
            Reply::Rows(rows, cursor)
        }
    };
    Ok(Event::Stories(id, reply))
}
impl Deck {
    fn new(c: &Chat, kind: Kind) -> Self {
        Self {
            chat: c.id,
            kind,
            name: c.name.clone(),
            own: c.own_dialog,
            rows: vec![],
            index: 0,
            image: None,
            cursor: 0,
        }
    }
    fn show(&mut self, n: usize) -> Option<Job> {
        let slide = self.rows.get(n)?;
        self.index = n;
        self.image = None;
        Some(Job::Image(n, slide.sizes.clone()))
    }
    pub fn accept(&mut self, ctx: &Context, id: i64, r: Reply) -> Option<Job> {
        if self.chat != id {
            return None;
        }
        match r {
            Reply::Rows(rows, next) => {
                let start = self.rows.len();
                for s in rows {
                    if self.kind == Kind::Avatars || !self.rows.iter().any(|a| a.id == s.id) {
                        self.rows.push(s);
                    }
                }
                self.cursor = if self.rows.len() > start { next } else { 0 };
                return self.show(start);
            }
            Reply::Image(n, img) if self.index == n => {
                let slide = self.rows.get(n)?;
                if self.kind == Kind::Active
                    && i64::from(slide.expires) <= chrono::Utc::now().timestamp()
                {
                    return None;
                }
                self.image = Some(ctx.load_texture("story-frame", img, TextureOptions::LINEAR));
                if !self.own && !slide.video && self.kind != Kind::Avatars {
                    return Some(Job::Viewed(slide.id));
                }
            }
            Reply::Liked(mid, on) => {
                if let Some(row) = self.rows.iter_mut().find(|r| r.id == mid) {
                    row.liked = on;
                }
            }
            _ => {}
        }
        None
    }
}
impl Glasem {
    pub fn story_buttons(&mut self, ui: &mut Ui, c: &Chat) {
        if self.account.stage != Stage::Chats || self.prefs.streamer {
            return;
        }
        if !self.prefs.hide_stories && !c.own_dialog && !c.bot && (!c.group || c.channel) {
            ui.small(t(
                "Story views are visible to the author, even in ghost mode.",
                "Автор видит просмотр истории даже в режиме призрака.",
            ));
        }
        ui.horizontal_wrapped(|ui| {
            for kind in [Kind::Active, Kind::Pinned, Kind::Archive, Kind::Avatars] {
                if (self.prefs.hide_stories && kind != Kind::Avatars)
                    || (kind == Kind::Archive && !c.own_dialog)
                    || (kind != Kind::Avatars && (c.bot || c.group && !c.channel))
                {
                    continue;
                }
                if ui
                    .add_enabled(
                        self.pending.is_none(),
                        Button::new(kind.title()).corner_radius(12),
                    )
                    .clicked()
                {
                    self.account.deck = Some(Deck::new(c, kind));
                    self.request(Request::Stories(c.id, Job::Load(kind, 0)));
                }
            }
        });
    }
    pub fn stories_ui(&mut self, ctx: &Context) {
        let Some(d) = &mut self.account.deck else {
            return;
        };
        let id = d.chat;
        let mut close = false;
        let mut job = None;
        let mut play = None;
        let busy = self.pending.is_some();
        let size = ctx.content_rect().size();
        let modal = Modal::new(Id::new("story-view"))
            .frame(
                Frame::new()
                    .inner_margin(16)
                    .fill(Color32::from_rgb(15, 22, 32))
                    .corner_radius(20),
            )
            .show(ctx, |ui| {
                ui.set_width((size.x - 60.).clamp(210., 440.));
                ui.horizontal(|ui| {
                    ui.strong(d.kind.title());
                    ui.weak(format!(
                        "{} / {}",
                        (d.index + 1).min(d.rows.len()),
                        d.rows.len()
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t("Close", "Закрыть")).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add(Label::new(RichText::new(&d.name).color(self.prefs.accent())).truncate());
                if !self.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &self.error);
                }
                let Some(s) = d.rows.get(d.index) else {
                    if busy {
                        ui.spinner();
                    } else if self.error.is_empty() {
                        ui.weak(t("Nothing to show", "Здесь пока пусто"));
                    } else if ui.button(t("Retry", "Повторить")).clicked() {
                        job = Some(Job::Load(d.kind, 0));
                    }
                    return;
                };
                let (liked, video, mid) = (s.liked, s.video, s.id);
                let expired = d.kind == Kind::Active
                    && i64::from(s.expires) <= chrono::Utc::now().timestamp();
                if d.kind == Kind::Active {
                    ctx.request_repaint_after(Duration::from_secs(1));
                }
                let mut next = false;
                if expired {
                    ui.weak(t("Expired", "Срок истёк"));
                } else {
                    if let Some(img) = &d.image {
                        let w = ui.available_width();
                        let h = (size.y - 280.).max(130.);
                        let scale = (w / img.size_vec2().x).min(h / img.size_vec2().y);
                        ui.vertical_centered(|ui| {
                            next = ui
                                .add(
                                    Image::new(img)
                                        .fit_to_exact_size(img.size_vec2() * scale)
                                        .corner_radius(12)
                                        .sense(Sense::click()),
                                )
                                .clicked();
                        });
                    } else if busy {
                        ui.spinner();
                    } else if ui.button(t("Retry preview", "Загрузить ещё раз")).clicked()
                    {
                        job = Some(Job::Image(d.index, s.sizes.clone()));
                    }
                    if s.video
                        && ((!busy && next)
                            || ui
                                .add_enabled(!busy, Button::new(t("Play video", "Смотреть видео")))
                                .clicked())
                    {
                        play = Some(cinema::Source::Story(s.id, !d.own));
                        next = false;
                    }
                    if s.date > 0
                        && let Some(date) = chrono::DateTime::from_timestamp(i64::from(s.date), 0)
                    {
                        ui.small(
                            date.with_timezone(&chrono::Local)
                                .format("%d.%m.%Y  %H:%M")
                                .to_string(),
                        );
                    }
                    ScrollArea::vertical()
                        .max_height(75.)
                        .id_salt(("caption", s.id))
                        .show(ui, |ui| {
                            if !s.caption.is_empty() {
                                ui.label(&s.caption);
                            }
                        });
                }
                ui.separator();
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let prev = ui
                            .add_enabled(d.index > 0, Button::new(t("Previous", "Назад")))
                            .clicked()
                            || ctx.input(|i| i.key_pressed(Key::ArrowLeft));
                        next |= ui
                            .add_enabled(
                                d.index + 1 < d.rows.len() || d.cursor != 0,
                                Button::new(t("Next", "Далее")),
                            )
                            .clicked()
                            || ctx.input(|i| i.key_pressed(Key::ArrowRight));
                        if !expired
                            && !d.own
                            && d.kind != Kind::Avatars
                            && d.image.is_some()
                            && !video
                            && ui
                                .selectable_label(
                                    liked,
                                    if liked {
                                        t("Unlike", "Убрать лайк")
                                    } else {
                                        t("Like", "Нравится")
                                    },
                                )
                                .clicked()
                        {
                            job = Some(Job::Like(mid, !liked));
                        }
                        if !busy {
                            if prev && d.index > 0 {
                                job = d.show(d.index - 1);
                            } else if next {
                                job = if d.index + 1 < d.rows.len() {
                                    d.show(d.index + 1)
                                } else if d.cursor != 0 {
                                    Some(Job::Load(d.kind, d.cursor))
                                } else {
                                    None
                                };
                            }
                        }
                    });
                });
            });
        if let Some(source) = play {
            self.play_video(ctx, id, source, false);
        } else if close || modal.should_close() {
            self.account.deck = None;
        } else if let Some(j) = job {
            self.request(Request::Stories(id, j));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn slide(id: i32) -> Slide {
        Slide {
            id,
            date: 0,
            expires: i32::MAX,
            caption: String::new(),
            video: false,
            liked: false,
            sizes: vec![],
        }
    }
    fn image(n: usize) -> Reply {
        Reply::Image(n, ColorImage::filled([2, 2], Color32::BLUE))
    }
    #[test]
    fn pages_deduplicate_and_reject_stale_frames() {
        let ctx = Context::default();
        let mut d = Deck::new(
            &Chat {
                id: 7,
                ..Default::default()
            },
            Kind::Pinned,
        );
        assert!(matches!(
            d.accept(&ctx, 7, Reply::Rows(vec![slide(5), slide(4)], 4)),
            Some(Job::Image(0, _))
        ));
        assert!(matches!(
            d.accept(&ctx, 7, Reply::Rows(vec![slide(4), slide(3)], 0)),
            Some(Job::Image(2, _))
        ));
        assert_eq!(d.rows.len(), 3);
        assert!(d.accept(&ctx, 7, image(1)).is_none());
        assert!(d.accept(&ctx, 6, image(2)).is_none());
        assert!(d.image.is_none());
        assert!(matches!(d.accept(&ctx, 7, image(2)), Some(Job::Viewed(3))));
        d.accept(&ctx, 7, Reply::Liked(3, true));
        assert!(d.rows[2].liked);
    }
    #[test]
    fn expired_own_and_video_previews_do_not_register_views() {
        let ctx = Context::default();
        let mut d = Deck::new(&Chat::default(), Kind::Active);
        d.rows.push(slide(3));
        d.rows[0].expires = 1;
        assert!(d.accept(&ctx, 0, image(0)).is_none());
        assert!(d.image.is_none());
        d.rows[0].expires = i32::MAX;
        d.rows[0].video = true;
        assert!(d.accept(&ctx, 0, image(0)).is_none());
        d.rows[0].video = false;
        d.own = true;
        assert!(d.accept(&ctx, 0, image(0)).is_none());
    }
    #[test]
    fn story_window_renders() {
        let mut app = test_app();
        let ctx = Context::default();
        let mut d = Deck::new(&Chat::default(), Kind::Avatars);
        d.rows.push(slide(1));
        d.accept(&ctx, 0, image(0));
        app.account.deck = Some(d);
        let out = ctx.run(Default::default(), |ctx| app.stories_ui(ctx));
        assert!(!out.shapes.is_empty());
    }
}
