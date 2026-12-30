use super::*;
fn sections() -> [(&'static str, &'static str, [u8; 3]); 12] {
    [
        (
            crate::lang::t("Appearance", "Оформление"),
            "palette",
            [77, 158, 225],
        ),
        ("AyuGram", "ghost", [146, 110, 220]),
        (
            crate::lang::t("Account and updates", "Аккаунт и обновления"),
            "refresh",
            [83, 183, 135],
        ),
        (
            crate::lang::t("Settings", "Настройки"),
            "settings",
            [77, 129, 196],
        ),
        (
            crate::lang::t("Contacts", "Контакты"),
            "user",
            [229, 147, 56],
        ),
        (crate::lang::t("Calls", "Звонки"), "phone", [61, 180, 123]),
        (
            crate::lang::t("Chat folders", "Папки чатов"),
            "folder",
            [94, 144, 238],
        ),
        (
            crate::lang::t("Devices", "Устройства"),
            "device",
            [89, 183, 201],
        ),
        (
            crate::lang::t("Sound and camera", "Звук и камера"),
            "music",
            [190, 112, 212],
        ),
        (lang::t("Accounts", "Аккаунты"), "user", [66, 164, 235]),
        (
            lang::t("Notifications", "Уведомления"),
            "bell",
            [239, 137, 69],
        ),
        (
            lang::t("Local history", "Локальная история"),
            "archive",
            [127, 139, 220],
        ),
    ]
}
impl Glasem {
    pub fn open_settings(&mut self, n: usize) {
        self.tab = n;
        if n == 11 {
            self.account.journal = archive::Journal::for_chat(None);
        }
        self.settings = true;
        self.confirm_exit = false;
        self.account.settings_search.clear();
        if n == 7 && self.account.stage == Stage::Chats && self.pending.is_none() {
            self.request(Request::Devices);
        }
    }
    pub fn identity(&self, ui: &mut Ui, large: bool) {
        let me = self.account.chats.iter().find(|c| c.own_dialog);
        let name = me
            .map(|c| c.display_name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Glasem");
        let visible_name=name.trim_matches(|c:char| c.is_whitespace()||matches!(c as u32,0xad|0x115f|0x1160|0x180e|0x200b..=0x200f|0x202a..=0x202e|0x2060..=0x206f|0x2800|0x3164|0xfeff|0xffa0));
        let display = ui.fonts_mut(|f| {
            visible_name
                .chars()
                .filter(|&ch| f.has_glyph(&font(21., true), ch))
                .collect::<String>()
        });
        let name = display.trim();
        let subtitle = me
            .map(|c| {
                if c.username.is_empty() {
                    crate::lang::t("My profile", "Мой профиль").into()
                } else {
                    format!("@{}", c.username)
                }
            })
            .unwrap_or_default();
        if large {
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(88.), Sense::hover());
                if let Some(c) = me {
                    self.portrait(ui, r.center(), 43., c)
                } else {
                    gem(ui.painter(), r.center(), 28.);
                }
                if !name.is_empty() {
                    ui.label(RichText::new(name).strong().size(21.));
                }
                ui.colored_label(DIM, subtitle);
            });
        } else {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 51.), Sense::hover());
            if let Some(c) = me {
                self.portrait(ui, r.left_center() + vec2(23., 0.), 19., c)
            }
            let p = ui.painter_at(r);
            label(
                &p,
                r.min + vec2(51., 5.),
                Align2::LEFT_TOP,
                name,
                15.,
                true,
                INK,
            );
            label(
                &p,
                r.min + vec2(51., 26.),
                Align2::LEFT_TOP,
                subtitle,
                13.,
                false,
                DIM,
            );
        }
    }
    pub fn settings_section(&mut self, ui: &mut Ui, save: &mut bool) {
        match self.tab {
            3 => {
                self.identity(ui, true);
                ui.horizontal(|ui| {
                    ui.label(lang::t("Language", "Язык"));
                    if ui
                        .selectable_value(&mut self.prefs.russian, false, "English")
                        .changed()
                        || ui
                            .selectable_value(&mut self.prefs.russian, true, "Русский")
                            .changed()
                    {
                        lang::set(self.prefs.russian);
                        if matches!(self.prefs.edit_label.as_str(), "edited  " | "изм.  ") {
                            self.prefs.edit_label = lang::t("edited  ", "изм.  ").into();
                        }
                        for c in &mut self.account.chats {
                            if c.own_dialog {
                                c.name = lang::t("Saved Messages", "Избранное").into();
                            }
                        }
                        self.next_sync = Instant::now();
                        *save = true;
                    }
                });
                if !self.prefs.streamer
                    && let Some(info) = &self.account.identity
                    && let Some(dest) = profile::extras(ui, info)
                {
                    match dest {
                        profile::Extra::Channel(name) => {
                            self.account.resolve = Some(name);
                            self.settings = false;
                        }
                        profile::Extra::Gifts => {
                            self.account.gifts = Some(gifts::Gallery::profile(None))
                        }
                    }
                }
                ui.add_space(6.);
                ui.add(
                    TextEdit::singleline(&mut self.account.settings_search)
                        .hint_text(crate::lang::t("Search settings", "Поиск по разделам"))
                        .margin(Margin::symmetric(12, 9))
                        .desired_width(325.),
                );
                let q = self.account.settings_search.to_lowercase();
                for group in [&[0, 1, 11, 6][..], &[4, 5, 8][..], &[10, 9, 7, 2][..]] {
                    let ids: Vec<usize> = group
                        .iter()
                        .copied()
                        .filter(|n: &usize| sections()[*n].0.to_lowercase().contains(&q))
                        .collect();
                    if ids.is_empty() {
                        continue;
                    }
                    Frame::NONE
                        .fill(white(12))
                        .corner_radius(17)
                        .inner_margin(5)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            for n in ids {
                                let (name, symbol, [r, g, b]) = sections()[n];
                                let (row, response) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 46.),
                                    Sense::click(),
                                );
                                let p = ui.painter();
                                if response.hovered() {
                                    p.rect_filled(row, 12, white(16));
                                }
                                let center = row.left_center() + vec2(23., 0.);
                                p.rect_filled(
                                    Rect::from_center_size(center, Vec2::splat(28.)),
                                    9,
                                    Color32::from_rgb(r, g, b),
                                );
                                glyph(p, center, symbol, INK);
                                label(
                                    p,
                                    row.left_center() + vec2(51., 0.),
                                    Align2::LEFT_CENTER,
                                    name,
                                    15.,
                                    true,
                                    INK,
                                );
                                glyph(p, row.right_center() - vec2(17., 0.), "right", DIM);
                                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    self.open_settings(n);
                                }
                            }
                        });
                }
            }
            4 | 5 => {
                let calls = self.tab == 5;
                ui.label(if calls {
                    crate::lang::t("Choose who to call", "Выберите собеседника для звонка")
                } else {
                    crate::lang::t("Contacts in your chats", "Контакты в ваших чатах")
                });
                ui.add(
                    TextEdit::singleline(&mut self.account.settings_search)
                        .hint_text(crate::lang::t("Name or @username", "Имя или @username")),
                );
                let query = self
                    .account
                    .settings_search
                    .trim_start_matches('@')
                    .to_lowercase();
                let mut selected = None;
                for c in self
                    .account
                    .chats
                    .iter()
                    .filter(|c| if calls { self.callable(c) } else { c.contact })
                    .filter(|c| {
                        c.name.to_lowercase().contains(&query)
                            || c.username.to_lowercase().contains(&query)
                    })
                {
                    let (r, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(r, 10, white(16));
                    }
                    self.portrait(ui, r.left_center() + vec2(25., 0.), 20., c);
                    label(
                        &ui.painter_at(r),
                        r.left_center() + vec2(56., 0.),
                        Align2::LEFT_CENTER,
                        &c.name,
                        15.,
                        true,
                        INK,
                    );
                    if response.clicked() {
                        selected = Some(c.clone());
                    }
                }
                if let Some(c) = selected {
                    self.settings = false;
                    if calls {
                        self.account.dial = Some(c)
                    } else {
                        self.open_profile(&c);
                    }
                }
            }
            6 => {
                *save |= ui
                    .checkbox(
                        &mut self.prefs.hide_all,
                        crate::lang::t("Hide All folder", "Скрыть папку «Все»"),
                    )
                    .changed();
                if self.prefs.hide_all && self.account.filter == 0 {
                    self.account.filter = 1;
                }
                for (id, name) in &self.account.folders {
                    if ui
                        .selectable_label(self.account.filter == *id, name)
                        .clicked()
                    {
                        self.account.filter = *id;
                        self.account.query.clear();
                        self.settings = false;
                    }
                }
            }
            7 => {
                if let Some(rows) = &self.account.devices {
                    for (name, status) in rows {
                        ui.strong(name);
                        ui.colored_label(DIM, status);
                        ui.separator();
                    }
                }
                if self.account.stage != Stage::Chats {
                    ui.label(crate::lang::t(
                        "Telegram sign-in required",
                        "Требуется вход в Telegram",
                    ));
                } else if ui
                    .add_enabled(
                        self.pending.is_none(),
                        Button::new(crate::lang::t("Refresh list", "Обновить список")),
                    )
                    .clicked()
                {
                    self.request(Request::Devices);
                }
                if self.pending.is_some() {
                    ui.spinner();
                }
            }
            11 => {
                if let Some((id, mid)) = self.account.archive.journal(
                    ui,
                    &mut self.account.journal,
                    &self.account.chats,
                    &self.prefs,
                    self.pattern.as_ref(),
                ) && (self.pending.is_none()
                    || matches!(
                        self.pending,
                        Some(Request::History(..) | Request::Dialogs(_))
                    ))
                {
                    self.settings = false;
                    self.account.global.jump = Some((id, mid));
                    self.select(id);
                }
                if let Some((id, mid)) = self.account.journal.forgotten.take() {
                    if let Some(rows) = self.account.messages.get_mut(&id) {
                        rows.retain(|m| !m.deleted || m.id != mid);
                    }
                    if let Err(e) = self.account.archive.flush() {
                        self.error = e.to_string();
                    }
                }
            }
            10 => self.prefs.notifications.panel(ui, save),
            9 => accounts::panel(ui, &mut self.error, self.prefs.streamer),
            8 => {
                let (r, hit) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::click());
                let p = ui.painter();
                p.rect_filled(r, 14, white(14));
                label(
                    p,
                    r.left_center() + vec2(13., 0.),
                    Align2::LEFT_CENTER,
                    crate::lang::t("Receive private calls", "Принимать личные звонки"),
                    14.,
                    true,
                    INK,
                );
                let track =
                    Rect::from_center_size(r.right_center() - vec2(34., 0.), vec2(42., 24.));
                let on = self.prefs.incoming_calls;
                let t = ui.ctx().animate_bool_with_time(hit.id, on, 0.16);
                p.rect_filled(track, 12, if on { MINT } else { white(45) });
                p.circle_filled(
                    track.center() + vec2(t * 18. - 9., 0.),
                    9.,
                    if on { DEEP } else { INK },
                );
                if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.prefs.incoming_calls = !on;
                    self.voice_command(calls::Command::Incoming(self.prefs.incoming_calls));
                    *save = true;
                }
                devices::panel(ui, &mut self.prefs.device, save);
                if ui
                    .add_sized(
                        [ui.available_width(), 38.],
                        Button::new(crate::lang::t("Call history", "История звонков"))
                            .corner_radius(14),
                    )
                    .clicked()
                {
                    self.open_settings(5);
                }
            }
            _ => {}
        }
    }
    pub fn settings_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if self.tab != 3 && icon(ui, "left", crate::lang::t("Back", "Назад"), false) {
                self.open_settings(3);
            }
            ui.label(RichText::new(sections()[self.tab].0).strong().size(19.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, "close", crate::lang::t("Close", "Закрыть"), false) {
                    self.settings = false;
                }
            });
        });
        ui.separator();
    }
}
