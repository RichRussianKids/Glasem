use crate::art::{DIM, INK, MINT, font, white};
use anyhow::{Context, Result, ensure};
use eframe::egui::*;
use grammers_client::{Client, message::Message, tl};
use grammers_session::types::PeerRef;
use tl::enums as t;

#[derive(Clone, Default)]
struct Answer {
    key: Vec<u8>,
    text: String,
    count: Option<i32>,
    chosen: bool,
    correct: bool,
}

#[derive(Clone, Default)]
pub struct Poll {
    key: i64,
    pub question: String,
    answers: Vec<Answer>,
    total: Option<i32>,
    public: bool,
    quiz: bool,
    multiple: bool,
    locked: bool,
    hidden: bool,
    closed: bool,
    deadline: Option<i32>,
    solution: Option<String>,
}

fn text(t::TextWithEntities::Entities(value): &t::TextWithEntities) -> String {
    value.text.clone()
}

pub fn parse(m: &Message) -> Option<Box<Poll>> {
    let t::Message::Message(raw) = &m.raw else {
        return None;
    };
    let t::MessageMedia::Poll(media) = raw.media.as_ref()? else {
        return None;
    };
    let t::Poll::Poll(p) = &media.poll;
    let t::PollResults::Results(r) = &media.results;
    let mut answers = Vec::with_capacity(p.answers.len());
    for answer in &p.answers {
        let t::PollAnswer::Answer(a) = answer else {
            continue;
        };
        // Telegram can shuffle the options. Their opaque byte keys are stable.
        let result = r
            .results
            .iter()
            .flatten()
            .find_map(|t::PollAnswerVoters::Voters(v)| (v.option == a.option).then_some(v));
        answers.push(Answer {
            key: a.option.clone(),
            text: text(&a.text),
            count: result.and_then(|v| v.voters),
            chosen: result.is_some_and(|v| v.chosen),
            correct: result.is_some_and(|v| v.correct),
        });
    }
    Some(Box::new(Poll {
        key: p.id,
        question: text(&p.question),
        answers,
        total: r.total_voters,
        public: p.public_voters,
        quiz: p.quiz,
        multiple: p.multiple_choice,
        locked: p.revoting_disabled,
        hidden: p.hide_results_until_close,
        closed: p.closed,
        deadline: p.close_date.or_else(|| {
            p.close_period
                .filter(|&s| s > 0)
                .and_then(|s| raw.date.checked_add(s))
        }),
        solution: r.solution.clone(),
    }))
}

impl Poll {
    fn voted(&self) -> bool {
        self.answers.iter().any(|a| a.chosen)
    }
    fn ended(&self) -> bool {
        self.closed
            || self
                .deadline
                .is_some_and(|t| chrono::Utc::now().timestamp() >= i64::from(t))
    }
    fn can_retract(&self) -> bool {
        self.voted() && !self.ended() && !self.quiz && !self.locked
    }
    fn valid(&self, options: &[Vec<u8>]) -> bool {
        if options.is_empty() {
            return self.can_retract();
        }
        !self.ended()
            && !self.voted()
            && (self.multiple || options.len() == 1)
            && options
                .iter()
                .enumerate()
                .all(|(i, k)| !options[..i].contains(k) && self.answers.iter().any(|a| a.key == *k))
    }
    fn show_results(&self) -> bool {
        self.closed || (self.voted() && !self.hidden)
    }
    fn percentage(&self, answer: &Answer) -> Option<i32> {
        if !self.show_results() {
            return None;
        }
        let total = i64::from(self.total?);
        let voters = i64::from(answer.count?);
        (total > 0).then(|| ((100 * voters + total / 2) / total).clamp(0, 100) as i32)
    }
}

pub async fn vote(client: Client, peer: PeerRef, mid: i32, options: Vec<Vec<u8>>) -> Result<()> {
    let messages = client.get_messages_by_id(peer, &[mid]).await?;
    let poll = messages
        .first()
        .and_then(Option::as_ref)
        .and_then(parse)
        .context(crate::lang::t("Poll unavailable", "Опрос недоступен"))?;
    ensure!(
        poll.valid(&options),
        crate::lang::t(
            "Poll changed. Refresh the chat.",
            "Опрос изменился. Обновите переписку."
        )
    );
    client
        .invoke(&tl::functions::messages::SendVote {
            peer: peer.into(),
            msg_id: mid,
            options,
        })
        .await?;
    Ok(())
}

fn answer_row(ui: &mut Ui, poll: &Poll, answer: &Answer, marked: bool, active: bool) -> bool {
    let width = ui.available_width();
    let result = poll.percentage(answer);
    let right = if result.is_some() { 56. } else { 10. };
    let galley = ui.painter().layout(
        answer.text.clone(),
        font(15., false),
        INK,
        (width - 34. - right).max(12.),
    );
    let (r, hit) = ui.allocate_exact_size(
        vec2(width, (galley.size().y + 17.).max(40.)),
        if active {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter_at(r);
    let correct = poll.show_results() && poll.quiz && answer.correct;
    let wrong = poll.show_results()
        && poll.quiz
        && answer.chosen
        && !answer.correct
        && poll.answers.iter().any(|a| a.correct);
    let color = if wrong {
        Color32::from_rgb(255, 144, 157)
    } else if marked || correct {
        MINT
    } else {
        DIM
    };
    p.rect_filled(r, 10, white(if active && hit.hovered() { 35 } else { 14 }));
    let center = r.left_center() + vec2(17., -1.);
    let stroke = Stroke::new(1.5_f32, color);
    if poll.multiple {
        p.rect_stroke(
            Rect::from_center_size(center, Vec2::splat(16.)),
            5,
            stroke,
            StrokeKind::Inside,
        );
    } else {
        p.circle_stroke(center, 7.5, stroke);
    }
    if wrong {
        for dir in [-1., 1.] {
            let d = vec2(3., dir * 3.);
            p.line_segment([center - d, center + d], stroke);
        }
    } else if correct || marked {
        p.add(Shape::line(
            vec![
                center + vec2(-4., 0.),
                center + vec2(-1., 3.),
                center + vec2(4., -3.),
            ],
            stroke,
        ));
    }
    p.galley(
        r.left_center() + vec2(34., -galley.size().y / 2. - 1.),
        galley,
        INK,
    );
    if let Some(percent) = result {
        p.text(
            r.right_center() - vec2(9., 1.),
            Align2::RIGHT_CENTER,
            format!("{percent}%"),
            font(13., true),
            color,
        );
        if percent > 0 {
            let start = r.left_bottom() + vec2(9., -3.);
            p.line_segment(
                [
                    start,
                    start + vec2((width - 18.) * percent as f32 / 100., 0.),
                ],
                Stroke::new(2_f32, color),
            );
        }
    }
    if active {
        hit.on_hover_cursor(CursorIcon::PointingHand).clicked()
    } else {
        false
    }
}

pub fn render(
    ui: &mut Ui,
    poll: &Poll,
    id: i64,
    mid: i32,
    width: f32,
    enabled: bool,
) -> Option<Vec<Vec<u8>>> {
    let state = Id::new(("poll-options", id, mid, poll.key));
    let mut selected = ui
        .data_mut(|d| d.get_temp::<Vec<Vec<u8>>>(state))
        .unwrap_or_default();
    let ended = poll.ended();
    let voted = poll.voted();
    let mut send = None;
    if ended || voted {
        selected.clear();
    }
    selected.retain(|k| poll.answers.iter().any(|a| a.key == *k));
    ui.scope_builder(
        UiBuilder::new().layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_width(width.min(368.));
            ui.spacing_mut().item_spacing.y = 5.;
            ui.add(Label::new(RichText::new(&poll.question).font(font(16., true))).wrap());
            let mut tags = vec![if poll.quiz {
                crate::lang::t("Quiz", "Викторина")
            } else {
                crate::lang::t("Poll", "Опрос")
            }];
            tags.push(if poll.public {
                crate::lang::t("Public votes", "Голоса видны")
            } else {
                crate::lang::t("Anonymous", "Анонимно")
            });
            if ended {
                tags.push(crate::lang::t("Ended", "Завершён"));
            } else if poll.multiple {
                tags.push(crate::lang::t("Multiple answers", "Несколько вариантов"));
            }
            ui.label(RichText::new(tags.join(" · ")).size(12.).color(DIM));
            for answer in &poll.answers {
                let marked = answer.chosen || selected.contains(&answer.key);
                if answer_row(ui, poll, answer, marked, enabled && !ended && !voted) {
                    if marked {
                        selected.retain(|k| k != &answer.key);
                    } else {
                        if !poll.multiple {
                            selected.clear();
                        }
                        selected.push(answer.key.clone());
                    }
                }
            }
            if poll.hidden && !ended {
                ui.weak(crate::lang::t(
                    "Results available when finished",
                    "Результаты появятся после завершения",
                ));
            }
            if poll.show_results()
                && let Some(s) = &poll.solution
                && !s.is_empty()
            {
                ui.label(RichText::new(s).color(MINT));
            }
            if let Some(total) = poll.total {
                ui.label(
                    RichText::new(crate::localized!(
                        "Members · {total}",
                        "Участников · {total}"
                    ))
                    .size(13.)
                    .color(DIM),
                );
            }
            if !ended && (!voted || poll.can_retract()) {
                let caption = if voted {
                    crate::lang::t("Retract vote", "Отозвать голос")
                } else {
                    crate::lang::t("Vote", "Проголосовать")
                };
                let button = Button::new(RichText::new(caption).color(MINT))
                    .corner_radius(12)
                    .min_size(vec2(ui.available_width(), 34.));
                if ui
                    .add_enabled(enabled && poll.valid(&selected), button)
                    .clicked()
                {
                    send = Some(selected.clone());
                }
            }
        },
    );
    ui.data_mut(|d| d.insert_temp(state, selected));
    send
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Poll {
        Poll {
            answers: [vec![0, 255], vec![8]]
                .into_iter()
                .map(|key| Answer {
                    key,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
    #[test]
    fn validate_options_and_retraction() {
        let mut p = example();
        let choices = vec![vec![0, 255], vec![8]];
        assert!(p.valid(&choices[..1]));
        assert!(!p.valid(&choices));
        assert!(!p.valid(&[]));
        assert!(!p.valid(&[vec![1]]));
        p.multiple = true;
        assert!(p.valid(&choices));
        assert!(!p.valid(&[vec![8], vec![8]]));
        p.answers[0].chosen = true;
        assert!(p.valid(&[]));
        p.quiz = true;
        assert!(!p.valid(&[]));
        p.quiz = false;
        p.locked = true;
        assert!(!p.valid(&[]));
        p.locked = false;
        p.closed = true;
        assert!(!p.valid(&[]));
        p.answers[0].chosen = false;
        assert!(!p.valid(&choices));
    }
    #[test]
    fn hidden_results_and_rounding() {
        let mut p = example();
        p.total = Some(3);
        p.answers[0].count = Some(2);
        assert_eq!(p.percentage(&p.answers[0]), None);
        p.answers[0].chosen = true;
        assert_eq!(p.percentage(&p.answers[0]), Some(67));
        p.hidden = true;
        assert_eq!(p.percentage(&p.answers[0]), None);
        p.closed = true;
        assert_eq!(p.percentage(&p.answers[0]), Some(67));
        p.total = Some(0);
        assert_eq!(p.percentage(&p.answers[0]), None);
    }
}
