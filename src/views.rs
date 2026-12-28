use super::*;

fn field(ui: &mut Ui, value: &mut String, hint: &str, secret: bool) -> bool {
    let response = ui.add(
        TextEdit::singleline(value)
            .hint_text(hint)
            .password(secret)
            .desired_width(f32::INFINITY)
            .font(font(16., false))
            .background_color(tint(10, 12, 16, 115))
            .margin(12),
    );
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}
fn action(ui: &mut Ui, title: &str, enabled: bool) -> bool {
    let button = Button::new(RichText::new(title).font(font(15., true)).color(DEEP))
        .fill(MINT)
        .min_size(vec2(ui.available_width(), 43.))
        .corner_radius(12);
    ui.add_enabled(enabled, button)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}

impl Glasem {
    pub fn title(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let ctx = ui.ctx().clone();
            let (r, drag) = ui.allocate_exact_size(
                vec2(ui.available_width() - 220., 34.),
                Sense::click_and_drag(),
            );
            let c = r.left_center();
            gem(ui.painter(), c + vec2(19., 0.), 15.);
            label(
                ui.painter(),
                c + vec2(46., -1.),
                Align2::LEFT_CENTER,
                "Glasem",
                21.,
                true,
                INK,
            );
            if self.account.stage == Stage::Demo {
                let b = Rect::from_center_size(c + vec2(171., 0.), vec2(72., 23.));
                ui.painter().rect_filled(b, 10, white(23));
                label(
                    ui.painter(),
                    b.center(),
                    Align2::CENTER_CENTER,
                    "ДЕМО",
                    11.,
                    true,
                    MINT,
                );
            }
            if self.pending.is_some() {
                ui.put(
                    Rect::from_center_size(r.right_center() - vec2(18., 0.), Vec2::splat(18.)),
                    Spinner::new().color(MINT),
                );
            }
            let max = || {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(
                    !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                ))
            };
            if drag.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                max();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, "close", "Закрыть", false) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                if icon(ui, "max", "Развернуть или восстановить", false) {
                    max();
                }
                if icon(ui, "min", "Свернуть", false) {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                ui.add_space(8.);
                if icon(ui, "settings", "Настройки", self.settings) {
                    self.settings = !self.settings;
                    self.confirm_exit = false;
                }
                if icon(
                    ui,
                    "ghost",
                    "Режим призрака · без отметок о прочтении",
                    self.prefs.ghost,
                ) {
                    self.prefs.ghost = !self.prefs.ghost;
                    self.save_prefs();
                }
            });
        });
    }
    pub fn login(&mut self, ui: &mut Ui) {
        let busy = self.pending.is_some();
        let card = Rect::from_center_size(ui.max_rect().center() - vec2(0., 14.), vec2(406., 470.));
        ui.scope_builder(UiBuilder::new().max_rect(card), |ui| {
            Frame::NONE
                .corner_radius(24)
                .fill(tint(27, 30, 36, 164))
                .stroke(Stroke::new(1.0_f32, white(42)))
                .inner_margin(32)
                .show(ui, |ui| {
                    ui.set_width(340.);
                    ui.vertical_centered(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(70., 62.), Sense::hover());
                        gem(ui.painter(), r.center(), 29.);
                        ui.add_space(3.);
                        let a = &mut self.account;
                        let title = match a.stage {
                            Stage::Code => "Код из Telegram",
                            Stage::Password => "Облачный пароль",
                            _ => "Войти в Glasem",
                        };
                        ui.label(RichText::new(title).font(font(27., true)));
                        ui.add_space(7.);
                        let mut submit = false;
                        match a.stage {
                            Stage::Restore => {
                                if busy {
                                    ui.spinner();
                                    ui.label("Проверяем сеанс…");
                                } else if action(ui, "Повторить подключение", true)
                                {
                                    self.request(Request::Restore);
                                }
                                if !busy && ui.button("Открыть демо").clicked() {
                                    self.demo();
                                }
                                return;
                            }
                            Stage::Login => {
                                ui.hyperlink_to(
                                    "Получить API ID и API Hash ↗",
                                    "https://my.telegram.org/apps",
                                );
                                ui.add_space(12.);
                                submit |= field(ui, &mut a.id, "API ID", false);
                                submit |= field(ui, &mut a.hash, "API Hash", true);
                                submit |= field(ui, &mut a.phone, "Телефон с кодом страны", false);
                            }
                            Stage::Code => {
                                ui.label("Введите полученный код подтверждения");
                                submit = field(ui, &mut a.code, "Код", true);
                            }
                            Stage::Password => {
                                submit =
                                    field(ui, &mut a.password, "Пароль двухэтапной проверки", true);
                            }
                            _ => {}
                        }
                        ui.add_space(10.);
                        let login = a.stage == Stage::Login;
                        let click = action(
                            ui,
                            if busy {
                                "Подключение…"
                            } else if login {
                                "Получить код"
                            } else {
                                "Войти"
                            },
                            !busy,
                        );
                        if !busy && (click || submit) {
                            let req = match a.stage {
                                Stage::Login => Request::Login(
                                    a.id.trim().parse().unwrap_or_default(),
                                    a.hash.trim().into(),
                                    a.phone.replace([' ', '-', '(', ')'], ""),
                                ),
                                Stage::Code => Request::Code(a.code.trim().into()),
                                _ => Request::Password(std::mem::take(&mut a.password)),
                            };
                            self.request(req);
                        }
                        ui.add_space(5.);
                        if ui
                            .add_enabled(
                                !busy,
                                Button::new(if login {
                                    "Посмотреть демо без входа"
                                } else {
                                    "Начать заново"
                                })
                                .frame(false),
                            )
                            .clicked()
                        {
                            if login {
                                self.demo()
                            } else {
                                self.account = Account {
                                    stage: Stage::Login,
                                    ..Default::default()
                                };
                                self.error.clear();
                            }
                        }
                    });
                });
        });
    }
    pub fn preferences(&mut self, ctx: &Context) {
        let mut open = true;
        let mut save = false;
        Window::new("Настройки Glasem")
            .vscroll(true)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .default_width(354.)
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(22)
                    .corner_radius(18),
            )
            .show(ctx, |ui| {
                ui.set_width(350.);
                ui.spacing_mut().item_spacing.y = 8.;

                if self.acrylic {
                    save |= ui
                        .add(
                            Slider::new(&mut self.prefs.opacity, 12..=100)
                                .suffix(" %")
                                .text("Затемнение стекла"),
                        )
                        .changed();
                } else {
                    ui.label("Acrylic недоступен. Включён сплошной фон.");
                }
                save |= ui
                    .add(Slider::new(&mut self.prefs.size, 13.0..=23.0).text("Текст сообщений"))
                    .changed();
                ui.separator();
                save |= ui
                    .checkbox(&mut self.prefs.ghost, "Режим призрака")
                    .changed();
                ui.label(
                    RichText::new(
                        "Не отмечать чаты прочитанными. Статус «в сети» может быть виден.",
                    )
                    .color(DIM)
                    .size(13.),
                );
                ui.strong("История сообщений");
                let mut changed=ui.checkbox(&mut self.prefs.keep_deleted,"Сохранять удалённый текст").changed();
                changed |= ui.checkbox(&mut self.prefs.keep_edits,"Хранить предыдущие версии текста").changed();
                ui.small("До 1000 сообщений на этом ПК. Отключение очищает соответствующую историю. Для просмотра правок нажмите правой кнопкой на сообщение.");
                if changed {
                    self.account.archive.apply(&self.prefs);
                    for (&chat,rows) in &mut self.account.messages {
                        if !self.prefs.keep_deleted {rows.retain(|m|!m.deleted);}
                        for row in rows.iter().filter(|m|!m.deleted) {
                            self.account.archive.observe(chat,row,&self.prefs);
                        }
                    }
                    if let Err(e)=self.account.archive.flush(){self.error=e.to_string();}
                    save=true;
                }
                ui.label("Отправлять без звука");
                ui.horizontal(|ui| {
                    for (mode, title) in [
                        (Silent::Never, "Никогда"),
                        (Silent::InGhostMode, "В режиме призрака"),
                        (Silent::Always, "Всегда"),
                    ] {
                        save |= ui
                            .selectable_value(&mut self.prefs.silent, mode, title)
                            .changed();
                    }
                });
                save |= ui
                    .checkbox(&mut self.prefs.streamer, "Скрыть превью в списке чатов")
                    .changed();
                ui.label("Фильтр входящих · регулярное выражение");
                if ui
                    .add(
                        TextEdit::singleline(&mut self.prefs.pattern)
                            .char_limit(256)
                            .desired_width(340.)
                            .hint_text("Например, реклама|акция"),
                    )
                    .changed()
                {
                    self.pattern = compile(&self.prefs.pattern);
                    save = true;
                }
                if !self.prefs.pattern.is_empty() && self.pattern.is_none() {
                    ui.colored_label(Color32::LIGHT_RED, "Проверьте выражение. Фильтр выключен.");
                }
                save |= ui
                    .checkbox(&mut self.prefs.reversed, "Показывать только совпадения")
                    .changed();
                ui.separator();
                ui.label(
                    RichText::new(concat!("Glasem ",env!("CARGO_PKG_VERSION")," · Rust"))
                        .color(DIM)
                        .size(13.),
                );
                if self.pending.is_none() {
                    match self.account.stage {
                        Stage::Demo => {
                            if action(ui, "Выйти из демо", true) {
                                self.settings = false;
                                self.account = Account::default();
                                self.request(Request::Restore);
                            }
                        }
                        Stage::Chats => {
                            if self.confirm_exit {
                                if ui.button("Завершить сеанс на этом устройстве").clicked()
                                {
                                    self.request(Request::Logout);
                                    self.confirm_exit = false;
                                    self.settings = false;
                                }
                            } else if ui.button("Выйти из Telegram").clicked() {
                                self.confirm_exit = true;
                            }
                        }
                        _ => {}
                    }
                }
            });
        self.settings &= open;
        if save {
            self.save_prefs();
        }
    }

    pub fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space(4.);
            ui.label(RichText::new("Чаты").font(font(26., true)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.account.stage == Stage::Demo {
                    if ui
                        .add(Button::new(RichText::new("Ко входу").color(MINT)).frame(false))
                        .clicked()
                    {
                        self.account = Account::default();
                        self.request(Request::Restore);
                    }
                } else if icon(ui, "refresh", "Обновить", false) {
                    self.refresh();
                }
            });
        });
        ui.add_space(6.);
        Frame::NONE
            .corner_radius(13)
            .fill(tint(10, 11, 15, 84))
            .inner_margin(Margin::symmetric(5, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if icon(ui, "search", "Поиск диалогов", false) {
                        ui.memory_mut(|m| m.request_focus(Id::new("query")));
                    }
                    ui.add(
                        TextEdit::singleline(&mut self.account.query)
                            .id(Id::new("query"))
                            .hint_text("Поиск по чатам")
                            .frame(false)
                            .desired_width(f32::INFINITY),
                    );
                });
            });
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            for (i, title) in ["Все", "Личные", "Непрочитанные"].iter().enumerate()
            {
                let on = self.account.filter == i;
                if ui
                    .add(
                        Button::new(RichText::new(*title).font(font(13., true)).color(if on {
                            MINT
                        } else {
                            DIM
                        }))
                        .fill(if on { white(24) } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(12)
                        .min_size(vec2(48., 27.)),
                    )
                    .clicked()
                {
                    self.account.filter = i;
                }
            }
        });
        ui.add_space(6.);
        let q = self.account.query.trim().to_lowercase();
        let mut clicked = None;
        ScrollArea::vertical()
            .id_salt("dialogs")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                let mut shown = 0;
                for chat in &self.account.chats {
                    if !chat.name.to_lowercase().contains(&q)
                        || (self.account.filter == 1 && (chat.group || chat.channel))
                        || (self.account.filter == 2 && chat.unread == 0)
                    {
                        continue;
                    }
                    shown += 1;
                    let active = Some(chat.id) == self.account.selected;
                    let (r, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 71.), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let p = ui.painter();
                    if active || response.hovered() {
                        p.rect_filled(
                            r,
                            15,
                            if active {
                                tint(124, 229, 206, 40)
                            } else {
                                white(16)
                            },
                        );
                        if active {
                            p.rect_stroke(
                                r,
                                15,
                                Stroke::new(1.0_f32, tint(159, 248, 229, 68)),
                                StrokeKind::Inside,
                            );
                        }
                    }
                    avatar(p, r.left_center() + vec2(33., 0.), 22., chat.id, &chat.name);
                    let text =
                        p.with_clip_rect(r.shrink2(vec2(0., 5.)).with_max_x(r.right() - 54.));
                    label(
                        &text,
                        r.min + vec2(67., 22.),
                        Align2::LEFT_CENTER,
                        &chat.name,
                        15.5,
                        true,
                        INK,
                    );
                    let short = snippet(&chat.preview, 64);
                    let preview = if self.prefs.streamer
                        || filtered(
                            self.pattern.as_ref(),
                            self.prefs.reversed,
                            chat.own,
                            &chat.preview,
                        ) {
                        "••••••"
                    } else {
                        &short
                    };
                    let sub = p.with_clip_rect(
                        r.with_max_x(r.right() - if chat.unread > 0 { 44. } else { 12. }),
                    );
                    label(
                        &sub,
                        r.min + vec2(67., 46.),
                        Align2::LEFT_CENTER,
                        preview,
                        13.5,
                        false,
                        DIM,
                    );
                    label(
                        p,
                        r.right_top() + vec2(-12., 22.),
                        Align2::RIGHT_CENTER,
                        &chat.time,
                        11.5,
                        false,
                        if active { MINT } else { DIM },
                    );
                    if chat.unread > 0 {
                        let b = Rect::from_center_size(
                            r.right_bottom() - vec2(24., 24.),
                            vec2(if chat.unread > 99 { 31. } else { 22. }, 21.),
                        );
                        p.rect_filled(b, 11, MINT);
                        label(
                            p,
                            b.center(),
                            Align2::CENTER_CENTER,
                            if chat.unread > 99 {
                                "99+".into()
                            } else {
                                chat.unread.to_string()
                            },
                            12.,
                            true,
                            DEEP,
                        );
                    }
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        clicked = Some(chat.id);
                    }
                }
                if shown == 0 && self.pending.is_none() {
                    ui.label("Чаты не найдены");
                }
                if self.account.more && action(ui, "Загрузить ещё", self.pending.is_none())
                {
                    self.account.limit += 100;
                    self.refresh();
                }
            });
        if let Some(id) = clicked {
            self.select(id);
        }
    }
}
