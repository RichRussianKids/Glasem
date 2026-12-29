use super::*;
const SECTIONS: [(&str, &str, [u8; 3]); 9] = [
    ("Оформление", "✦", [77, 158, 225]),
    ("AyuGram", "◈", [146, 110, 220]),
    ("Аккаунт и обновления", "↻", [83, 183, 135]),
    ("Настройки", "⚙", [77, 129, 196]),
    ("Контакты", "♙", [229, 147, 56]),
    ("Звонки", "☎", [61, 180, 123]),
    ("Папки чатов", "▤", [94, 144, 238]),
    ("Устройства", "▣", [89, 183, 201]),
    ("Звук и камера", "◉", [190, 112, 212]),
];
impl Glasem {
    pub fn open_settings(&mut self, n: usize) {
        self.tab = n;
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
        let subtitle = me
            .map(|c| {
                if c.username.is_empty() {
                    "Мой профиль".into()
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
                ui.label(RichText::new(name).strong().size(21.));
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
                ui.add_space(6.);
                ui.add(
                    TextEdit::singleline(&mut self.account.settings_search)
                        .hint_text("Поиск по разделам")
                        .margin(Margin::symmetric(12, 9))
                        .desired_width(325.),
                );
                let q = self.account.settings_search.to_lowercase();
                for group in [&[0, 1, 6][..], &[4, 5, 8][..], &[7, 2][..]] {
                    let ids: Vec<usize> = group
                        .iter()
                        .copied()
                        .filter(|n: &usize| SECTIONS[*n].0.to_lowercase().contains(&q))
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
                                let (name, symbol, [r, g, b]) = SECTIONS[n];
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
                                label(p, center, Align2::CENTER_CENTER, symbol, 17., true, INK);
                                label(
                                    p,
                                    row.left_center() + vec2(51., 0.),
                                    Align2::LEFT_CENTER,
                                    name,
                                    15.,
                                    true,
                                    INK,
                                );
                                label(
                                    p,
                                    row.right_center() - vec2(14., 0.),
                                    Align2::RIGHT_CENTER,
                                    "›",
                                    20.,
                                    false,
                                    DIM,
                                );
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
                    "Выберите собеседника для звонка"
                } else {
                    "Контакты в ваших чатах"
                });
                ui.add(
                    TextEdit::singleline(&mut self.account.settings_search)
                        .hint_text("Имя или @username"),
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
                    .checkbox(&mut self.prefs.hide_all, "Скрыть папку «Все»")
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
                    ui.label("Требуется вход в Telegram");
                } else if ui
                    .add_enabled(self.pending.is_none(), Button::new("Обновить список"))
                    .clicked()
                {
                    self.request(Request::Devices);
                }
                if self.pending.is_some() {
                    ui.spinner();
                }
            }
            8 => {
                if ui
                    .checkbox(&mut self.prefs.incoming_calls, "Принимать личные звонки")
                    .changed()
                {
                    self.voice_command(calls::Command::Incoming(self.prefs.incoming_calls));
                    *save = true;
                }
                ui.label("Микрофон и динамики Windows по умолчанию");
                ui.weak("Камера №1 · включается вручную в видеозвонке. При прямой связи собеседник может узнать ваш IP-адрес.");
                if ui.button("Звонки").clicked() {
                    self.open_settings(5);
                }
            }
            _ => {}
        }
    }
    pub fn settings_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if self.tab != 3 && ui.button("←").clicked() {
                self.open_settings(3);
            }
            ui.label(RichText::new(SECTIONS[self.tab].0).strong().size(19.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, "close", "Закрыть", false) {
                    self.settings = false;
                }
            });
        });
        ui.separator();
    }
}
