//! Human-readable message metadata. Keep it transient and out of local history.
use super::*;
use crate::lang::t;
use grammers_client::{message::Message, tl};

#[derive(Clone)]
pub struct Info {
    pub sender: Option<i64>,
    pub views: Option<i32>,
    forwards: Option<i32>,
    sent: i32,
    edited: Option<i32>,
    pub has_caption: bool,
}
impl Info {
    pub fn parse(msg: &Message) -> Option<Box<Self>> {
        let tl::enums::Message::Message(v) = &msg.raw else {
            return None;
        };
        Some(Box::new(Self {
            sender: msg.sender_id().and_then(|id| id.bot_api_dialog_id()),
            views: v.views.filter(|v| *v >= 0),
            forwards: v.forwards.filter(|v| *v >= 0),
            sent: v.date,
            edited: v.edit_date,
            has_caption: !v.message.is_empty()
                && matches!(
                    v.media,
                    Some(
                        tl::enums::MessageMedia::Photo(_)
                            | tl::enums::MessageMedia::Document(_)
                            | tl::enums::MessageMedia::WebPage(_)
                    )
                ),
        }))
    }
}
pub fn compact(n: i32) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=9_999 => format!("{}.{:01}K", n / 1_000, n / 100 % 10),
        10_000..=999_999 => format!("{}K", n / 1_000),
        1_000_000..=999_999_999 => format!("{}.{:01}M", n / 1_000_000, n / 100_000 % 10),
        _ => format!("{}.{:01}B", n / 1_000_000_000, n / 100_000_000 % 10),
    }
}
pub fn views(p: &Painter, at: Pos2, s: &str) {
    let rect = p.text(at, Align2::RIGHT_CENTER, s, font(11.5, false), DIM);
    let center = rect.left_center() - vec2(11., 0.);
    let pts = (0..24)
        .map(|i| {
            let v = std::f32::consts::TAU * i as f32 / 24.;
            center + vec2(7. * v.cos(), 4.3 * v.sin() * v.sin().abs().sqrt())
        })
        .collect();
    p.add(Shape::closed_line(pts, Stroke::new(1.2_f32, DIM)));
    p.circle_filled(center, 2., DIM);
}
pub struct Card(Vec<(&'static str, String)>);
impl Card {
    pub fn new(id: i64, row: &Bubble, info: &Info) -> Self {
        let mut data = vec![
            (t("Message ID", "ID сообщения"), row.id.to_string()),
            (t("Chat ID", "ID чата"), id.to_string()),
        ];
        for (k, v) in [
            (t("Sent", "Отправлено"), Some(info.sent)),
            (t("Edited", "Изменено"), info.edited),
        ] {
            if let Some(utc) = v.and_then(|ts| chrono::DateTime::from_timestamp(i64::from(ts), 0)) {
                data.push((
                    k,
                    utc.with_timezone(&chrono::Local)
                        .format("%d.%m.%Y  %H:%M:%S")
                        .to_string(),
                ));
            }
        }
        if !row.sender.is_empty() {
            data.push((t("Author", "Автор"), row.sender.clone()));
        }
        if let Some(v) = info.sender {
            data.push((t("Sender ID", "ID отправителя"), v.to_string()));
        }
        if let Some(v) = row.reply {
            data.push((t("Reply to", "Ответ на"), v.to_string()));
        }
        if let Some(v) = info.views {
            data.push((t("Views", "Просмотры"), v.to_string()));
        }
        if let Some(v) = info.forwards {
            data.push((t("Forwards", "Пересылки"), v.to_string()));
        }
        if let Some(v) = &row.filename {
            data.push((t("File", "Файл"), v.clone()));
        }
        if let Some(v) = row.bytes {
            data.push((t("Size", "Размер"), gallery::filesize(v)));
        }
        Self(data)
    }
}
pub fn show(card: &mut Option<Card>, ctx: &Context) {
    let Some(c) = card.as_ref() else {
        return;
    };
    let mut close = false;
    let modal = Modal::new(Id::new("msg-details"))
        .frame(
            Frame::new()
                .fill(tint(22, 29, 39, 251))
                .corner_radius(18)
                .inner_margin(16),
        )
        .show(ctx, |ui| {
            ui.set_width(346.);
            ui.horizontal(|ui| {
                ui.heading(t("Message details", "О сообщении"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = icon(ui, "close", t("Close", "Закрыть"), false);
                });
            });
            ui.separator();
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 124.).max(125.))
                .show(ui, |ui| {
                    for (name, value) in &c.0 {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(282.);
                                ui.weak(*name);
                                ui.add(Label::new(value).wrap());
                            });
                            if icon(ui, "copy", t("Copy value", "Скопировать значение"), false)
                            {
                                ctx.copy_text(value.clone());
                            }
                        });
                        ui.add_space(5.);
                    }
                });
        });
    if close || modal.should_close() {
        *card = None;
    }
}
#[test]
fn view_counts_and_metadata() {
    assert_eq!(compact(999), "999");
    assert_eq!(compact(14029), "14K");
    assert_eq!(compact(1234567), "1.2M");
    let row = Bubble {
        id: 88,
        text: "private content".into(),
        ..Default::default()
    };
    let c = Card::new(
        -7,
        &row,
        &Info {
            sender: None,
            views: Some(14029),
            forwards: None,
            sent: 100,
            edited: None,
            has_caption: false,
        },
    );
    assert!(c.0.iter().all(|(_, v)| v != &row.text));
    assert!(c.0.iter().any(|(_, v)| v == "14029"));
}
