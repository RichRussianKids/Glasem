use super::*;
use grammers_client::{Client, media::Media, tl};
use grammers_session::types::PeerRef;
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Media,
    Photos,
    Videos,
    Saved,
    Files,
    Links,
    Music,
    Voice,
    Gif,
}
pub const PAGE: usize = 12;
pub fn saved() -> [(Tab, &'static str, &'static str); 7] {
    [
        (Tab::Photos, "photo", crate::lang::t("Photos", "Фотографии")),
        (Tab::Videos, "video", crate::lang::t("Video", "Видео")),
        (Tab::Files, "file", crate::lang::t("Files", "Файлы")),
        (
            Tab::Music,
            "music",
            crate::lang::t("Audio files", "Аудиофайлы"),
        ),
        (Tab::Links, "link", crate::lang::t("Links", "Ссылки")),
        (
            Tab::Voice,
            "mic",
            crate::lang::t("Voice messages", "Голосовые сообщения"),
        ),
        (Tab::Gif, "gif", "GIF"),
    ]
}
impl Tab {
    pub fn grid(self) -> bool {
        matches!(self, Self::Media | Self::Photos | Self::Videos)
    }
    fn filter(self) -> tl::enums::MessagesFilter {
        use tl::enums::MessagesFilter as F;
        match self {
            Self::Photos => F::InputMessagesFilterPhotos,
            Self::Videos => F::InputMessagesFilterVideo,
            Self::Media => F::InputMessagesFilterPhotoVideo,
            Self::Files => F::InputMessagesFilterDocument,
            Self::Music => F::InputMessagesFilterMusic,
            Self::Voice => F::InputMessagesFilterVoice,
            Self::Gif => F::InputMessagesFilterGif,
            Self::Links => F::InputMessagesFilterUrl,
            Self::Saved => F::InputMessagesFilterEmpty,
        }
    }
}
#[derive(Default)]
pub struct Counts {
    pub chats: Option<i32>,
    pub values: [Option<i32>; 7],
}
pub async fn counts(client: &Client) -> Counts {
    use tl::enums::{
        InputPeer,
        messages::{SavedDialogs, SearchCounter},
    };
    use tl::functions::messages::{GetSavedDialogs, GetSearchCounters};
    let mut result = Counts::default();
    if let Ok(rows) = client
        .invoke(&GetSearchCounters {
            peer: InputPeer::PeerSelf,
            saved_peer_id: None,
            top_msg_id: None,
            filters: saved().iter().map(|(tab, ..)| tab.filter()).collect(),
        })
        .await
    {
        for SearchCounter::Counter(row) in rows {
            if let Some(i) = saved().iter().position(|(t, ..)| {
                std::mem::discriminant(&t.filter()) == std::mem::discriminant(&row.filter)
            }) {
                result.values[i] = Some(row.count);
            }
        }
    }
    result.chats = match client
        .invoke(&GetSavedDialogs {
            exclude_pinned: false,
            parent_peer: None,
            offset_date: 0,
            offset_id: 0,
            offset_peer: InputPeer::Empty,
            limit: 1,
            hash: 0,
        })
        .await
    {
        Ok(SavedDialogs::Slice(r)) => Some(r.count),
        Ok(SavedDialogs::Dialogs(r)) => Some(r.dialogs.len() as i32),
        _ => None,
    };
    result
}
pub struct Item {
    pub total: Option<usize>,
    pub filename: Option<String>,
    pub id: i32,
    pub name: String,
    pub info: String,
    pub date: String,
    pub url: Option<String>,
    pub text: String,
    pub image: Option<TextureHandle>,
    pub video: bool,
    pub photo: bool,
    pub concealed: bool,
}
pub async fn load(
    client: &Client,
    peer: PeerRef,
    tab: Tab,
    offset: i32,
    ctx: &Context,
) -> anyhow::Result<Vec<Item>> {
    use tl::enums::messages::Messages;
    let mut list = Vec::new();
    let mut total = None;
    if tab == Tab::Saved {
        let r = client
            .invoke(&tl::functions::messages::GetSavedHistory {
                peer: peer.into(),
                offset_id: offset,
                offset_date: 0,
                add_offset: 0,
                limit: PAGE as i32,
                max_id: 0,
                min_id: 0,
                hash: 0,
                parent_peer: None,
            })
            .await?;
        let rows = match r {
            Messages::Messages(v) => v.messages,
            Messages::Slice(v) => v.messages,
            Messages::ChannelMessages(v) => v.messages,
            _ => vec![],
        };
        for r in rows {
            if let tl::enums::Message::Message(m) = r {
                list.push((
                    m.id,
                    m.date as i64,
                    m.message,
                    m.media.and_then(Media::from_raw),
                ));
            }
        }
    } else {
        let filter = tab.filter();
        let mut it = client
            .search_messages(peer)
            .filter(filter)
            .offset_id(offset)
            .limit(PAGE);
        while let Some(m) = it.next().await? {
            if matches!(&m.raw,tl::enums::Message::Message(r) if r.ttl_period.is_some()) {
                continue;
            }
            let mut text = m.text().to_owned();
            if tab == Tab::Links
                && let Some(entities) = m.fmt_entities()
            {
                for entity in entities {
                    if let tl::enums::MessageEntity::TextUrl(u) = entity
                        && !text.contains(&u.url)
                    {
                        text.push('\n');
                        text.push_str(&u.url);
                    }
                }
            }
            list.push((m.id(), m.date().as_second(), text, m.media()));
        }
        if offset == 0 && !list.is_empty() {
            total = it.total().await.ok();
        }
    }
    let mut out = vec![];
    for (id, stamp, mut text, media) in list {
        let date = chrono::DateTime::from_timestamp(stamp, 0)
            .unwrap_or_default()
            .with_timezone(&chrono::Local)
            .format("%d.%m.%y  %H:%M")
            .to_string();
        let mut name = String::new();
        let mut info = String::new();
        let mut filename = None;
        let mut url = text.split_whitespace().find_map(|s| {
            url::Url::parse(s.trim_end_matches(['.', ',', ')']))
                .ok()
                .filter(|u| {
                    matches!(u.scheme(), "http" | "https")
                        && u.has_host()
                        && u.username().is_empty()
                })
        });
        if tab == Tab::Links
            && let Some(u) = &url
        {
            name = u.host_str().unwrap_or_default().into();
            info = text.replace(u.as_str(), "");
        }

        let mut video = false;
        let photo = matches!(&media, Some(Media::Photo(p)) if p.ttl_seconds().is_none())
            || (tab == Tab::Files
                && matches!(&media,Some(Media::Document(d)) if d.raw.ttl_seconds.is_none() && matches!(d.mime_type(),Some("image/png"|"image/jpeg"|"image/webp"))));
        let concealed = crate::outbox::concealed(media.as_ref());
        let thumbs = match media {
            Some(Media::Photo(p)) if !p.is_spoiler() && p.ttl_seconds().is_none() => p.thumbs(),
            Some(Media::WebPage(w)) if tab == Tab::Links => {
                if let tl::enums::WebPage::Page(p) = w.raw.webpage {
                    if let Ok(link) = url::Url::parse(&p.url)
                        && matches!(link.scheme(), "https" | "http")
                        && link.username().is_empty()
                    {
                        name = link.host_str().unwrap_or_default().into();
                        url = Some(link);
                    }
                    if let Some(desc) = p.description.or(p.title) {
                        info = desc;
                    }
                    p.photo
                        .map(|p| grammers_client::media::Photo::from_raw(p).thumbs())
                        .unwrap_or_default()
                } else {
                    vec![]
                }
            }
            Some(Media::Document(d)) => {
                filename = d
                    .name()
                    .filter(|n| {
                        !n.is_empty()
                            && n.len() <= 200
                            && !n.contains(['/', '\\', ':'])
                            && !n.chars().any(char::is_control)
                    })
                    .map(str::to_owned);
                video = d.mime_type().is_some_and(|s| s.starts_with("video/"));
                name = d.name().unwrap_or_default().to_owned();
                if let Some(size) = d.size() {
                    info = filesize(size);
                }
                if matches!(tab, Tab::Music | Tab::Voice) {
                    if let Some(t) = d.audio_title() {
                        name = if let Some(p) = d.performer() {
                            format!("{p} — {t}")
                        } else {
                            t.into()
                        };
                    }
                    if name.is_empty() {
                        name = crate::lang::t("Voice message", "Голосовое сообщение").into();
                    }
                    if let Some(t) = d.duration() {
                        let n = t as u64;
                        info = format!("{}:{:02}", n / 60, n % 60);
                    }
                }
                if !name.is_empty() {
                    text = format!("{name}\n{text}");
                }
                if d.is_spoiler() || d.raw.ttl_seconds.is_some() {
                    vec![]
                } else {
                    d.thumbs()
                }
            }
            _ => vec![],
        };
        let mut image = None;
        if tab != Tab::Saved
            && let Some(t) = thumbs
                .iter()
                .filter(|s| (1..=196608).contains(&s.size()))
                .min_by_key(|s| s.size().abs_diff(16000))
        {
            let mut download = client.iter_download(t);
            if let Ok(Ok(Some(bytes))) =
                tokio::time::timeout(Duration::from_millis(1500), download.next()).await
            {
                let mut reader =
                    image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(2048);
                limits.max_image_height = Some(2048);
                reader.limits(limits);
                if let Ok(pic) = reader.decode() {
                    let pix = pic
                        .resize_to_fill(176, 176, image::imageops::FilterType::Triangle)
                        .into_rgba8();
                    image = Some(ctx.load_texture(
                        "shared",
                        ColorImage::from_rgba_unmultiplied([176, 176], &pix),
                        TextureOptions::LINEAR,
                    ));
                }
            }
        }
        if text.trim().is_empty() {
            text = if photo {
                crate::lang::t("Photo", "Фото")
            } else if video {
                crate::lang::t("Video", "Видео")
            } else {
                crate::lang::t("Attachment", "Вложение")
            }
            .to_owned();
        }
        if name.is_empty() {
            name = snippet(&text, 70);
        }
        out.push(Item {
            total,
            filename,
            date,
            name,
            info,
            url: url.map(Into::into),
            id,
            text,
            image,
            video,
            photo,
            concealed,
        });
    }
    Ok(out)
}

pub fn filesize(n: usize) -> String {
    let mut size = n as f64;
    let mut unit = crate::lang::t("B", "Б");
    for u in [
        crate::lang::t("KB", "КБ"),
        crate::lang::t("MB", "МБ"),
        crate::lang::t("GB", "ГБ"),
    ] {
        if size < 1024. {
            break;
        }
        size /= 1024.;
        unit = u;
    }
    format!("{size:.1} {unit}")
}
pub fn tile(ui: &mut Ui, item: &Item, tab: Tab) -> Response {
    let link = tab == Tab::Links;
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), if link { 78. } else { 58. }),
        Sense::click(),
    );
    let p = ui.painter_at(r);
    let point = r.left_center() + vec2(25., 0.);
    let icon = Rect::from_center_size(point, Vec2::splat(40.));
    if response.hovered() {
        p.rect_filled(r, 12, white(16));
    }
    let audio = matches!(tab, Tab::Voice | Tab::Music);
    let ext = item
        .name
        .rsplit_once('.')
        .map(|x| x.1.to_lowercase())
        .unwrap_or_default();
    let badge = if link {
        item.name.chars().take(1).collect::<String>().to_uppercase()
    } else {
        snippet(&ext, 4)
    };
    let color = match ext.as_str() {
        "zip" | "rar" | "7z" => Color32::from_rgb(221, 132, 34),
        "pdf" => Color32::from_rgb(204, 76, 88),
        "png" | "jpg" | "webp" => Color32::from_rgb(58, 160, 146),
        _ => Color32::from_rgb(126, 107, 218),
    };
    if let Some(t) = &item.image {
        Image::new(t).corner_radius(8).paint_at(ui, icon);
    } else {
        p.rect_filled(icon, if audio { 20 } else { 8 }, color);
        if audio || tab == Tab::Saved {
            glyph(&p, point, if audio { "play" } else { "save" }, INK);
        } else {
            label(
                &p,
                point,
                Align2::CENTER_CENTER,
                badge,
                if link || audio { 21. } else { 13. },
                true,
                INK,
            );
        }
    }
    let left = r.left() + 55.;
    let y = r.top() + 9.;
    let line = |s: &str, dy: f32, sz: f32, strong: bool, color: Color32, right: f32| {
        let p = ui.painter_at(Rect::from_min_max(
            pos2(left, y + dy),
            pos2(r.right() - right, y + dy + 19.),
        ));
        label(
            &p,
            pos2(left, y + dy),
            Align2::LEFT_TOP,
            s.replace(['\n', '\r'], " "),
            sz,
            strong,
            color,
        );
    };
    line(&item.name, 0., 15., true, INK, if link { 70. } else { 6. });
    if link {
        label(
            &p,
            pos2(r.right() - 6., y),
            Align2::RIGHT_TOP,
            item.date.split_whitespace().next().unwrap_or(""),
            12.,
            false,
            DIM,
        );
        line(&item.info, 20., 13., false, DIM, 4.);
        line(item.url.as_deref().unwrap_or(""), 39., 13., false, MINT, 4.);
    } else {
        let detail = if item.info.is_empty() {
            item.date.clone()
        } else {
            format!("{}  ·  {}", item.info, item.date)
        };
        line(&detail, 21., 13., false, DIM, 4.);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}
#[test]
fn units() {
    assert_eq!(filesize(1572864), "1.5 МБ");
}
pub struct Player {
    pub sink: rodio::Sink,
    pub tempo: Option<std::sync::Arc<crate::tempo::Control>>,
    _stream: rodio::OutputStream,
    pub title: String,
    pub source: (i64, i32),
    pub duration: Option<Duration>,
}
pub enum Track {
    Voice(Vec<f32>),
    Music(Vec<u8>),
}
pub fn track(data: Vec<u8>) -> anyhow::Result<Track> {
    if data.get(28..36) != Some(b"OpusHead") {
        return Ok(Track::Music(data));
    }
    let mut page = &data[..];
    let mut count = 0;
    while !page.is_empty() {
        anyhow::ensure!(
            page.starts_with(b"OggS") && page.len() >= 27,
            crate::lang::t("Invalid recording", "Неверная запись")
        );
        let n = page[26] as usize;
        anyhow::ensure!(
            page.len() >= 27 + n,
            crate::lang::t("Incomplete recording", "Неполная запись")
        );
        let sizes = &page[27..27 + n];
        count += sizes.iter().filter(|v| **v != 255).count();
        anyhow::ensure!(
            count <= 6000,
            crate::lang::t(
                "Voice message too long",
                "Слишком длинное голосовое сообщение"
            )
        );
        let length = 27 + n + sizes.iter().map(|n| *n as usize).sum::<usize>();
        anyhow::ensure!(
            page.len() >= length,
            crate::lang::t("Incomplete recording", "Неполная запись")
        );
        page = &page[length..];
    }
    let (samples, _) = crangram_voip::audio::decode_voice_note(&data)?;
    Ok(Track::Voice(samples))
}
impl Player {
    pub fn new(id: i64, mid: i32, data: Track, title: String) -> anyhow::Result<Self> {
        use rodio::Source;
        let stream = rodio::OutputStreamBuilder::from_device(
            crate::devices::device(false).ok_or_else(|| {
                anyhow::anyhow!(crate::lang::t(
                    "Speakers unavailable",
                    "Динамики недоступны"
                ))
            })?,
        )?
        .open_stream()?;
        let sink = rodio::Sink::connect_new(stream.mixer());
        let mut tempo = None;
        let duration = match data {
            Track::Music(bytes) => {
                let source = rodio::Decoder::try_from(std::io::Cursor::new(bytes))?;
                let duration = source.total_duration();
                sink.append(source);
                duration
            }
            Track::Voice(samples) => {
                let (source, control) = crate::tempo::Speech::new(samples);
                tempo = Some(control);
                let duration = source.total_duration();
                sink.append(source);
                duration
            }
        };
        Ok(Self {
            sink,
            _stream: stream,
            tempo,
            title,
            source: (id, mid),
            duration,
        })
    }
}

#[cfg(feature = "preview")]
pub fn samples(tab: Tab) -> Vec<Item> {
    let names = match tab {
        Tab::Files => [
            "Летняя поездка.zip",
            "Наброски.webp",
            "Календарь.pdf",
            "Проект.svg",
            "Финал.png",
            "Glasem.zip",
        ],
        Tab::Music => [
            "Дорога к морю",
            "Огни города",
            "Летнее утро",
            "Ночные улицы",
            "Прибой",
            "До рассвета",
        ],
        _ => [
            "telegram.org",
            "github.com",
            "rust-lang.org",
            "t.me",
            "docs.rs",
            "egui.rs",
        ],
    };
    names
        .iter()
        .enumerate()
        .map(|(i, name)| Item {
            id: i as i32 + 1,
            total: Some(6),
            name: name.to_string(),
            filename: None,
            text: name.to_string(),
            photo: false,
            concealed: false,
            video: false,
            date: format!("{}.12.26  14:26", 28 - i),
            info: match tab {
                Tab::Music => format!("{}:28", i + 1),
                Tab::Links => "Материалы для проекта Glasem".into(),
                _ => filesize(168300 * (i + 1)),
            },
            url: (tab == Tab::Links).then(|| format!("https://{name}/")),
            image: None,
        })
        .collect()
}
