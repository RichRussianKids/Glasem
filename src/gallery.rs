use super::*;
use grammers_client::{Client, media::Media, tl};
use grammers_session::types::PeerRef;
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Media,
    Saved,
    Files,
    Links,
}
pub const PAGE: usize = 12;
pub struct Item {
    pub id: i32,
    pub text: String,
    pub image: Option<TextureHandle>,
    pub video: bool,
    pub photo: bool,
}
pub async fn load(
    client: &Client,
    peer: PeerRef,
    tab: Tab,
    offset: i32,
    ctx: &Context,
) -> anyhow::Result<Vec<Item>> {
    use tl::enums::{MessagesFilter as F, messages::Messages};
    let mut list = Vec::new();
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
                list.push((m.id, m.message, m.media.and_then(Media::from_raw)));
            }
        }
    } else {
        let filter = match tab {
            Tab::Media => F::InputMessagesFilterPhotoVideo,
            Tab::Files => F::InputMessagesFilterDocument,
            Tab::Links => F::InputMessagesFilterUrl,
            _ => unreachable!(),
        };
        let mut it = client
            .search_messages(peer)
            .filter(filter)
            .offset_id(offset)
            .limit(PAGE);
        while let Some(m) = it.next().await? {
            if matches!(&m.raw,tl::enums::Message::Message(r) if r.ttl_period.is_some()) {
                continue;
            }
            list.push((m.id(), m.text().to_owned(), m.media()));
        }
    }
    let mut out = vec![];
    for (id, mut text, media) in list {
        let mut video = false;
        let photo = matches!(media, Some(Media::Photo(_)));
        let thumbs = match media {
            Some(Media::Photo(p)) => p.thumbs(),
            Some(Media::Document(d)) => {
                video = d.mime_type().is_some_and(|s| s.starts_with("video/"));
                if let Some(name) = d.name() {
                    text = format!("{name}  {text}");
                }
                d.thumbs()
            }
            _ => vec![],
        };
        let mut image = None;
        if tab == Tab::Media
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
                "Фото"
            } else if video {
                "Видео"
            } else {
                "Вложение"
            }
            .to_owned();
        }
        out.push(Item {
            id,
            text,
            image,
            video,
            photo,
        });
    }
    Ok(out)
}
