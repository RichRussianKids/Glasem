//! Connection backoff. Only a dialog refresh, a current-history read or
//! polling the update stream may be retried. Never store or replay user actions.
use super::*;
use crate::lang::t;
use grammers_client::InvocationError;

pub fn minimum(error: &InvocationError) -> Option<Duration> {
    match error {
        InvocationError::Io(_) => Some(Duration::ZERO),
        InvocationError::Rpc(e) if (500..600).contains(&e.code) => Some(Duration::ZERO),
        InvocationError::Rpc(e)
            if e.code == 420 && matches!(e.name.as_str(), "FLOOD_WAIT" | "FLOOD_PREMIUM_WAIT") =>
        {
            e.value.map(|n| Duration::from_secs(u64::from(n) + 1))
        }
        _ => None,
    }
}
#[derive(Default)]
pub struct Backoff(u32);
impl Backoff {
    pub fn next(&mut self, minimum: Duration) -> Duration {
        self.0 = (self.0 + 1).min(6);
        minimum.max(Duration::from_secs((1 << self.0).min(60)))
    }
    pub fn clear(&mut self) {
        self.0 = 0;
    }
}
#[derive(Default)]
pub struct Recovery {
    backoff: Backoff,
    next: Option<(Instant, Option<i64>)>,
    pub stream_waiting: bool,
    pub stream_closed: bool,
}
impl Recovery {
    pub fn schedule(&mut self, now: Instant, minimum: Duration, history: Option<i64>) {
        let after = self.backoff.next(minimum);
        self.next = Some((now + after, history));
    }
    pub fn clear(&mut self) {
        self.next = None;
        self.backoff.clear();
    }
    pub fn success(&mut self, history: Option<i64>) {
        if self.next.is_some_and(|(_, id)| id == history) {
            self.next = None;
            self.backoff.clear();
        }
    }
    pub fn waiting(&self) -> bool {
        self.next.is_some()
    }
    pub fn due(&self, now: Instant, selected: Option<i64>) -> Option<Request> {
        let (at, history) = self.next?;
        if now < at {
            return None;
        }
        if let Some(id) = history
            && selected == Some(id)
        {
            Some(Request::History(id, 0, false))
        } else {
            Some(Request::Dialogs(false))
        }
    }
    pub fn resync(&mut self, selected: Option<i64>) {
        if let Some((_, history)) = &mut self.next
            && *history != selected
        {
            *history = None;
        }
    }
    pub fn status(&self, ctx: &Context) {
        let label = if self.stream_closed {
            t(
                "Live updates unavailable · Restart Glasem",
                "Нет живых обновлений · Перезапустите Glasem",
            )
            .to_owned()
        } else if let Some((deadline, _)) = self.next {
            let secs = deadline.saturating_duration_since(Instant::now()).as_secs();
            if secs > 0 {
                crate::localized!("Reconnecting in {secs}s", "Повтор через {secs} с")
            } else {
                t("Reconnecting…", "Подключение…").to_owned()
            }
        } else if self.stream_waiting {
            t("Restoring live updates…", "Восстанавливаем обновления…").to_owned()
        } else {
            return;
        };
        Area::new(Id::new("network_status"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0., 6.))
            .interactable(false)
            .show(ctx, |ui| {
                Frame::NONE
                    .corner_radius(13)
                    .inner_margin(Margin::symmetric(11, 5))
                    .fill(tint(16, 26, 38, 235))
                    .show(ui, |ui| {
                        ui.set_max_width(360.);
                        ui.label(
                            RichText::new(label)
                                .size(12.)
                                .color(Color32::from_rgb(245, 207, 146)),
                        );
                    });
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use grammers_client::sender::RpcError;
    #[test]
    fn only_temporary_failures_retry_and_respect_telegram() {
        let rpc = |code, name: &str, value| {
            InvocationError::Rpc(RpcError {
                code,
                name: name.to_string(),
                value,
                caused_by: None,
            })
        };
        assert_eq!(minimum(&rpc(500, "INTERNAL", None)), Some(Duration::ZERO));
        assert_eq!(
            minimum(&rpc(420, "FLOOD_WAIT", Some(121))),
            Some(Duration::from_secs(122))
        );
        assert_eq!(minimum(&rpc(420, "FLOOD_WAIT", None)), None);
        assert!(minimum(&rpc(401, "AUTH_KEY_UNREGISTERED", None)).is_none());
        assert!(minimum(&InvocationError::Dropped("closed")).is_none());
        let mut b = Backoff::default();
        for delay in [2, 4, 8, 16, 32, 60, 60] {
            assert_eq!(b.next(Duration::ZERO).as_secs(), delay);
        }
        assert_eq!(b.next(Duration::from_secs(173)).as_secs(), 173);
        b.clear();
        assert_eq!(b.next(Duration::ZERO).as_secs(), 2);
    }
    #[test]
    fn a_recovered_stream_never_replays_a_send_or_reads_another_chat() {
        let mut r = Recovery::default();
        let now = Instant::now();
        r.schedule(now, Duration::ZERO, Some(12));
        assert!(r.due(now, Some(12)).is_none());
        let later = now + Duration::from_secs(3);
        assert!(matches!(
            r.due(later, Some(12)),
            Some(Request::History(12, 0, false))
        ));
        r.resync(Some(13));
        assert!(matches!(
            r.due(later, Some(13)),
            Some(Request::Dialogs(false))
        ));
        r.success(None);
        assert!(!r.waiting());
    }
}
