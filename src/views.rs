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
            // Layered windows pass zero-alpha pixels through to other apps.
            // Keep the title drag target hittable without tinting the panel gaps.
            if matches!(self.account.stage, Stage::Demo | Stage::Chats) {
                let mid = r.right_center() - vec2(30., 0.);
                ui.painter().line_segment(
                    [mid - vec2(11., 0.), mid + vec2(11., 0.)],
                    Stroke::new(3_f32, white(105)),
                );
            } else {
                ui.painter().rect_filled(r, 0, Color32::from_black_alpha(1));
            }
            if !matches!(self.account.stage, Stage::Chats | Stage::Demo) {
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
            }
            if self.account.stage == Stage::Demo {
                let b = Rect::from_center_size(c + vec2(39., 0.), vec2(72., 23.));
                ui.painter().rect_filled(b, 10, tint(12, 21, 34, 190));
                label(
                    ui.painter(),
                    b.center(),
                    Align2::CENTER_CENTER,
                    crate::lang::t("DEMO", "ДЕМО"),
                    11.,
                    true,
                    MINT,
                );
            }
            if self.pending.is_some() {
                ui.painter().line_segment(
                    [
                        r.right_center() - vec2(35., 0.),
                        r.right_center() - vec2(25., 0.),
                    ],
                    Stroke::new(2_f32, self.prefs.accent()),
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
                if icon(ui, "close", crate::lang::t("Close", "Закрыть"), false) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                if icon(
                    ui,
                    "max",
                    crate::lang::t("Maximize or restore", "Развернуть или восстановить"),
                    false,
                ) {
                    max();
                }
                if icon(ui, "min", crate::lang::t("Minimize", "Свернуть"), false) {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                ui.add_space(8.);
                if icon(
                    ui,
                    "settings",
                    crate::lang::t("Settings", "Настройки"),
                    self.settings,
                ) {
                    if self.settings {
                        self.settings = false;
                    } else {
                        self.open_settings(3);
                    }
                    self.confirm_exit = false;
                }
                if icon(
                    ui,
                    "ghost",
                    crate::lang::t(
                        "Ghost mode · No read receipts",
                        "Режим призрака · без отметок о прочтении",
                    ),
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
        if let Some((code, expires)) = &self.account.qr {
            let size = code.width();
            let px = ui.ctx().pixels_per_point();
            let unit = (232. * px / (size + 8) as f32).floor().max(1.) / px;
            ui.vertical_centered(|ui| {
                ui.add_space(((ui.available_height() - 400.) / 2.).max(4.));
                ui.heading(crate::lang::t("Sign in to Glasem", "Войти в Glasem"));
                ui.add_space(16.);
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::splat(unit * (size + 8) as f32), Sense::hover());
                ui.painter().rect_filled(rect, 12, Color32::WHITE);
                if i64::from(*expires) > chrono::Local::now().timestamp() {
                    for y in 0..size {
                        for x in 0..size {
                            if code[(x, y)] == qrcode::Color::Dark {
                                let at = rect.min + vec2((x + 4) as f32, (y + 4) as f32) * unit;
                                let at = pos2((at.x * px).round() / px, (at.y * px).round() / px);
                                ui.painter().rect_filled(
                                    Rect::from_min_size(at, Vec2::splat(unit)),
                                    0,
                                    Color32::BLACK,
                                );
                            }
                        }
                    }
                } else {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        crate::lang::t("Refreshing code…", "Обновляю код…"),
                        font(15., false),
                        DEEP,
                    );
                }
                ui.add_space(14.);
                ui.label(crate::lang::t(
                    "Telegram on your phone → Settings → Devices",
                    "Telegram на телефоне → Настройки → Устройства",
                ));
                ui.label(crate::lang::t(
                    "Tap Link Desktop Device and scan this code.",
                    "Нажмите «Подключить устройство» и отсканируйте код.",
                ));
            });
            ui.vertical_centered(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        Button::new(crate::lang::t(
                            "Log in by phone",
                            "Войти по номеру телефона",
                        )),
                    )
                    .clicked()
                {
                    self.request(Request::CancelQr);
                }
            });
            return;
        }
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
                            Stage::Code => crate::lang::t("Telegram code", "Код из Telegram"),
                            Stage::Password => crate::lang::t("Cloud password", "Облачный пароль"),
                            _ => crate::lang::t("Sign in to Glasem", "Войти в Glasem"),
                        };
                        ui.label(RichText::new(title).font(font(27., true)));
                        ui.add_space(7.);
                        let mut submit = false;
                        match a.stage {
                            Stage::Restore => {
                                if busy {
                                    ui.spinner();
                                    ui.label(crate::lang::t(
                                        "Connecting to Telegram…",
                                        "Подключаемся к Telegram…",
                                    ));
                                } else if action(
                                    ui,
                                    crate::lang::t("Reconnect", "Повторить подключение"),
                                    true,
                                ) {
                                    self.request(Request::Restore);
                                }
                                if !busy
                                    && ui
                                        .button(crate::lang::t("Open demo", "Открыть демо"))
                                        .clicked()
                                {
                                    self.demo();
                                }
                                return;
                            }
                            Stage::Login => {
                                submit = field(
                                    ui,
                                    &mut a.phone,
                                    crate::lang::t(
                                        "Phone with country code",
                                        "Телефон с кодом страны",
                                    ),
                                    false,
                                );
                            }
                            Stage::Code => {
                                ui.label(crate::lang::t(
                                    "Enter the confirmation code",
                                    "Введите полученный код подтверждения",
                                ));
                                submit =
                                    field(ui, &mut a.code, crate::lang::t("Code", "Код"), true);
                            }
                            Stage::Password => {
                                submit = field(
                                    ui,
                                    &mut a.password,
                                    crate::lang::t(
                                        "Two-step verification password",
                                        "Пароль двухэтапной проверки",
                                    ),
                                    true,
                                );
                            }
                            _ => {}
                        }
                        ui.add_space(10.);
                        let login = a.stage == Stage::Login;
                        let click = action(
                            ui,
                            if busy {
                                crate::lang::t("Connecting…", "Подключение…")
                            } else if login {
                                crate::lang::t("Get code", "Получить код")
                            } else {
                                crate::lang::t("Sign in", "Войти")
                            },
                            !busy,
                        );
                        if !busy && (click || submit) {
                            let req = match a.stage {
                                Stage::Login => {
                                    Request::Login(a.phone.replace([' ', '-', '(', ')'], ""))
                                }
                                Stage::Code => Request::Code(a.code.trim().into()),
                                _ => Request::Password(std::mem::take(&mut a.password)),
                            };
                            self.request(req);
                        }
                        ui.add_space(5.);
                        if ui
                            .add_enabled(
                                !busy,
                                Button::new(crate::lang::t(
                                    "Log in by QR code",
                                    "Войти по QR-коду",
                                ))
                                .frame(false),
                            )
                            .clicked()
                        {
                            self.account = Account::default();
                            self.request(Request::Qr);
                        }
                    });
                });
        });
    }
    pub fn preferences(&mut self, ctx: &Context) {
        let mut open = true;
        let mut save = false;
        Window::new(crate::lang::t("Glasem settings","Настройки Glasem"))
            .id(Id::new(("preferences",self.tab)))
            .vscroll(true)
            .open(&mut open)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .default_width(354.)
            .default_height((ctx.content_rect().height()-110.).clamp(235.,625.))
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(17).fill(tint(18,21,28,253))
                    .stroke(Stroke::new(1_f32,white(24))).corner_radius(24),
            )
            .show(ctx, |ui| {
                ui.set_width(350.);
                ui.spacing_mut().item_spacing.y = 8.;

                ui.spacing_mut().button_padding=vec2(8.,6.);
                ui.visuals_mut().selection.bg_fill=self.prefs.accent().gamma_multiply(0.35);
                self.settings_header(ui);
                if self.tab>=3{self.settings_section(ui,&mut save);}
                else if self.tab==0 {
                    Grid::new("layouts").num_columns(3).spacing([6.,5.]).show(ui,|ui|{
                        for (i,(mode,name)) in LayoutMode::all().into_iter().enumerate(){
                            if ui.add_sized([110.,30.],Button::new(name).selected(mode==self.prefs.layout)).clicked(){
                                self.prefs.layout=mode;save=true;
                            }
                            if i%3==2{ui.end_row();}
                        }
                    });
                    save|=ui.add(Slider::new(&mut self.prefs.zoom,70..=130).step_by(5.).suffix("%").text(crate::lang::t("Scale","Масштаб"))).changed();
                    save|=ui.add(Slider::new(&mut self.prefs.curve,0..=40).suffix(" px").text(crate::lang::t("Panel corners","Углы панелей"))).changed();
                    save|=ui.add(Slider::new(&mut self.prefs.message_radius,0..=22).text(crate::lang::t("Message corners","Углы сообщений"))).changed();
                    save|=ui.add(Slider::new(&mut self.prefs.avatar_radius,0..=22).text(crate::lang::t("Avatar corners","Углы аватаров"))).changed();
                    save|=ui.checkbox(&mut self.prefs.frost,crate::lang::t("Blur","Размытие")).changed();
                    if !self.prefs.wallpaper{if ui.checkbox(&mut self.prefs.system_acrylic,crate::lang::t("System Acrylic","Системный Acrylic")).changed(){self.prefs.frost=true;save=true;}ui.weak(crate::lang::t("Switch glass mode  ·  Ctrl + Shift + B","Сменить режим стекла  ·  Ctrl + Shift + B"));}
                    ui.horizontal(|ui|{
                        save|=ui.selectable_value(&mut self.prefs.wallpaper,false,crate::lang::t("Live background","Живой фон")).changed();
                        save|=ui.selectable_value(&mut self.prefs.wallpaper,true,crate::lang::t("Static wallpaper","Статичные обои")).changed();
                    });
                    if !self.prefs.wallpaper&&self.prefs.frost&&!self.acrylic{ui.small(crate::lang::t("Check transparency effects in Windows settings.","Windows не включила размытие. Проверьте эффекты прозрачности."));}
                    ui.horizontal(|ui|{save|=ui.color_edit_button_srgb(&mut self.prefs.accent_rgb).changed();save|=ui.add(Slider::new(&mut self.prefs.accent_alpha,0..=100).suffix("%").text(crate::lang::t("Accent opacity","Непрозрачность акцента"))).changed();});if ui.add(Slider::new(&mut self.prefs.blur,1..=48).suffix(" px").text(crate::lang::t("Blur strength","Сила размытия"))).changed(){self.prefs.frost=true;self.prefs.system_acrylic=false;save=true;}
if !self.prefs.wallpaper&&self.system_blur.fallback(){ui.small(if self.prefs.system_acrylic{crate::lang::t("Acrylic · Move the slider to switch to Air","Acrylic · переместите ползунок для перехода в Air")}else{crate::lang::t("Air unavailable. Windows uses a fixed radius.","Air недоступен. Windows использует фиксированный радиус.")});}
                    ui.horizontal(|ui|{
                        save|=ui.color_edit_button_srgb(&mut self.prefs.color).changed();
                        save|=ui.add(Slider::new(&mut self.prefs.tint,0..=80).suffix("%").text("Tint")).changed();
                    });
                    save |= ui
                        .add(
                            Slider::new(&mut self.prefs.opacity, 12..=100)
                                .suffix(" %")
                                .text(crate::lang::t("Glass shading","Затемнение стекла")),
                        )
                        .changed();
                save |= ui
                    .add(Slider::new(&mut self.prefs.size, 13.0..=23.0).text(crate::lang::t("Message text","Текст сообщений")))
                    .changed();
                ui.separator();
                self.emoji.apple.settings(ui);
                ui.strong(crate::lang::t("Pop-up menus","Всплывающие меню"));
                ui.horizontal(|ui|{save|=ui.color_edit_button_srgb(&mut self.prefs.menu_color).changed();ui.label(crate::lang::t("Tint color","Цвет тонировки"));});
                save|=ui.add(Slider::new(&mut self.prefs.menu_alpha,70..=255).text(crate::lang::t("Opacity","Плотность"))).changed();
                save|=ui.add(Slider::new(&mut self.prefs.menu_blur,0..=32).text(crate::lang::t("Blur","Размытие")).suffix(" px")).changed();
                if ui.button(crate::lang::t("Reset appearance","Сбросить оформление")).clicked(){
                    let p=&mut self.prefs;
                    let d=Settings::default();
                    p.accent_rgb=d.accent_rgb;p.accent_alpha=d.accent_alpha;p.menu_alpha=d.menu_alpha;p.menu_color=d.menu_color;p.menu_blur=d.menu_blur;
                    p.layout=d.layout;p.zoom=d.zoom;p.curve=d.curve;p.blur=d.blur;p.wallpaper=d.wallpaper;
                    p.color=d.color;p.tint=d.tint;p.frost=d.frost;p.opacity=d.opacity;p.size=d.size;
                    p.avatar_radius=d.avatar_radius;p.message_radius=d.message_radius;save=true;
                }
                }else if self.tab==1 {
                save |= ui
                    .checkbox(&mut self.prefs.ghost, crate::lang::t("Ghost mode","Режим призрака"))
                    .changed();
                if ui.checkbox(&mut self.prefs.offline,crate::lang::t("Request offline status when enabled","Запрашивать статус «не в сети» при включении")).changed(){
                    if self.prefs.offline&&self.prefs.ghost&&self.account.stage==Stage::Chats{let _=self.link.tx.send(Request::Offline);}
                    save=true;
                }
                if !self.prefs.ghost_chats.is_empty(){
ui.collapsing(format!("{} · {}",crate::lang::t("Always hide reads","Всегда скрывать прочтение"),self.prefs.ghost_chats.len()),|ui|{
self.prefs.ghost_chats.retain(|id|{
let name=self.account.chats.iter().find(|c|c.id==*id).map_or_else(||id.to_string(),|c|c.name.clone());
let remove=ui.horizontal(|ui|{let r=ui.button(crate::lang::t("Remove","Убрать")).clicked();ui.label(name);r}).inner;
save|=remove;!remove
});});
}
save|=ui.checkbox(&mut self.prefs.mark_after_send,crate::lang::t("Mark as read after sending, even in ghost mode","Отмечать прочитанным после отправки даже в режиме призрака")).changed();
                ui.label(
                    RichText::new(
                        crate::lang::t("Keep chats unread. You may still appear online.","Не отмечать чаты прочитанными. Статус «в сети» может быть виден."),
                    )
                    .color(DIM)
                    .size(13.),
                );
                ui.strong(crate::lang::t("Private calls · beta","Личные звонки · бета"));
                if ui.checkbox(&mut self.prefs.incoming_calls,crate::lang::t("Receive private calls in Glasem","Принимать личные звонки в Glasem")).changed(){
                    self.voice_command(crate::calls::Command::Incoming(self.prefs.incoming_calls));
                    save=true;
                }
                ui.small(crate::lang::t("While Glasem is running. Direct connections may reveal your IP address. Enable the camera manually.","Только при запущенном Glasem. При прямом соединении собеседник может узнать ваш IP-адрес. Камера включается вручную."));
                ui.strong(crate::lang::t("Message history","История сообщений"));
                save|=ui.checkbox(&mut self.prefs.dim_deleted,crate::lang::t("Dim deleted messages","Приглушать удалённые сообщения")).changed();
                save|=ui.checkbox(&mut self.prefs.save_bots,crate::lang::t("Also save history for bots","Сохранять историю и для ботов")).changed();
                save|=ui.checkbox(&mut self.prefs.local_drafts,lang::t("Keep text drafts on this PC","Сохранять текстовые черновики на этом ПК")).changed();
ui.weak(lang::t("Protected by Windows. Files and edits are excluded.","Защищено Windows. Вложения и текст текущей правки не сохраняются."));
ui.separator();
if message_menu::row(ui,"archive",lang::t("Browse local history","Локальная история")).clicked(){self.open_settings(11);}
if !self.prefs.archive_excluded.is_empty(){ui.collapsing(format!("{} · {}",lang::t("Excluded chats","Исключённые чаты"),self.prefs.archive_excluded.len()),|ui|{
self.prefs.archive_excluded.retain(|id|{let name=self.account.chats.iter().find(|c|c.id==*id).map_or_else(||id.to_string(),|c|c.name.clone());
let remove=ui.horizontal(|ui|{let r=ui.button(lang::t("Resume","Возобновить")).clicked();ui.label(name);r}).inner;save|=remove;!remove});});}
let mut changed=ui.checkbox(&mut self.prefs.keep_deleted,crate::lang::t("Keep deleted text","Сохранять удалённый текст")).changed();
                changed |= ui.checkbox(&mut self.prefs.keep_edits,crate::lang::t("Keep earlier text versions","Хранить предыдущие версии текста")).changed();
                ui.small(crate::lang::t("Up to 1,000 messages on this PC. Turning an option off clears its history. Right-click a message to view edits.","До 1000 сообщений на этом ПК. Отключение очищает соответствующую историю. Для просмотра правок нажмите правой кнопкой на сообщение."));
                if changed {
                    self.account.archive.apply(&self.prefs);
                    for (&chat,rows) in &mut self.account.messages {
                        if !self.prefs.keep_deleted {rows.retain(|m|!m.deleted);}
                        if !self.prefs.save_bots&&self.account.chats.iter().any(|c|c.id==chat&&c.bot){continue;}
                        for row in rows.iter().filter(|m|!m.deleted) {
                            self.account.archive.observe(chat,row,&self.prefs);
                        }
                    }
                    if let Err(e)=self.account.archive.flush(){self.error=e.to_string();}
                    save=true;
                }
                ui.label(crate::lang::t("Send silently","Отправлять без звука"));
                ui.horizontal(|ui| {
                    for (mode, title) in [
                        (Silent::Never, crate::lang::t("Never","Никогда")),
                        (Silent::InGhostMode, crate::lang::t("In ghost mode","В режиме призрака")),
                        (Silent::Always, crate::lang::t("Always","Всегда")),
                    ] {
                        save |= ui
                            .selectable_value(&mut self.prefs.silent, mode, title)
                            .changed();
                    }
                });
                save |= ui
                    .checkbox(&mut self.prefs.streamer, crate::lang::t("Hide chat previews","Скрыть превью в списке чатов"))
                    .changed();
                ui.label(crate::lang::t("Incoming filter · Regular expression","Фильтр входящих · регулярное выражение"));
                if ui
                    .add(
                        TextEdit::singleline(&mut self.prefs.pattern)
                            .char_limit(256)
                            .desired_width(340.)
                            .hint_text(crate::lang::t("Example, promo.*","Например, реклама|акция")),
                    )
                    .changed()
                {
                    self.pattern = compile(&self.prefs.pattern);
                    save = true;
                }
                if !self.prefs.pattern.is_empty() && self.pattern.is_none() {
                    ui.colored_label(Color32::LIGHT_RED, crate::lang::t("Check your expression. Filter disabled.","Проверьте выражение. Фильтр выключен."));
                }
                save |= ui
                    .checkbox(&mut self.prefs.reversed, crate::lang::t("Only show matches","Показывать только совпадения"))
                    .changed();
                ui.separator();
                ui.separator();ui.strong(crate::lang::t("Chats and messages","Чаты и сообщения"));
                save|=ui.checkbox(&mut self.prefs.show_id,crate::lang::t("Show peer ID","Показывать ID собеседника")).changed();
                save|=ui.checkbox(&mut self.prefs.seconds,crate::lang::t("Show seconds in timestamps","Секунды во времени сообщений")).changed();
                ui.horizontal(|ui|{
                    ui.label(crate::lang::t("Edit label","Метка правки"));
                    save|=ui.add(TextEdit::singleline(&mut self.prefs.edit_label).char_limit(10).desired_width(112.).hint_text(crate::lang::t("Hidden","Скрыта"))).changed();
                    if ui.small_button(crate::lang::t("Reset","Сбросить")).clicked(){self.prefs.edit_label=Settings::default().edit_label;save=true;}
                });
                save|=ui.checkbox(&mut self.prefs.filter_zalgo,crate::lang::t("Remove stacked marks (Zalgo)","Убирать нагромождения знаков (Zalgo)")).changed();
                ui.horizontal_wrapped(|ui|{
                    ui.label(crate::lang::t("Reactions","Реакции"));
                    save|=ui.checkbox(&mut self.prefs.private_reactions,crate::lang::t("Private","Личные")).changed();
                    save|=ui.checkbox(&mut self.prefs.group_reactions,crate::lang::t("Groups","Группы")).changed();
                    save|=ui.checkbox(&mut self.prefs.channel_reactions,crate::lang::t("Channels","Каналы")).changed();
                });
                save|=ui.checkbox(&mut self.prefs.show_attach,crate::lang::t("Attachment button","Кнопка вложений")).changed();
                if ui.checkbox(&mut self.prefs.hide_all,crate::lang::t("Hide All folder","Скрыть папку «Все»")).changed(){
                    if self.prefs.hide_all&&self.account.filter==0 {self.account.filter=1;}
                    save=true;
                }
                save|=ui.checkbox(&mut self.prefs.hide_unread,crate::lang::t("Hide unread counts","Скрывать счётчики непрочитанных")).changed();
                save|=ui.checkbox(&mut self.prefs.no_webpage,crate::lang::t("Disable link previews","Отправлять ссылки без предпросмотра")).changed();
                ui.separator();
                }else{
                save|=ui.checkbox(&mut self.prefs.auto,crate::lang::t("Update Glasem automatically","Автообновление Glasem")).changed();
                ui.small(crate::lang::t("Check GitHub for stable Rust builds at startup and install on exit.","Проверять стабильные сборки Rust на GitHub при запуске. Устанавливать при выходе."));
                if self.prefs.auto{ui.label(self.updater.status);}
                ui.label(
                    RichText::new(concat!("Glasem ",env!("CARGO_PKG_VERSION")," · Rust"))
                        .color(DIM)
                        .size(13.),
                );
                if self.pending.is_none() {
                    match self.account.stage {
                        Stage::Demo => {
                            if action(ui, crate::lang::t("Exit demo","Выйти из демо"), true) {
                                self.settings = false;
                                self.account = Account::default();
                                self.request(Request::Restore);
                            }
                        }
                        Stage::Chats => {
                            if self.account.call.is_some(){
                                ui.weak(crate::lang::t("End the call before logging out.","Чтобы выйти, завершите звонок."));
                            }else if self.confirm_exit {
                                if ui.button(crate::lang::t("Log out on this device","Завершить сеанс на этом устройстве")).clicked()
                                {
                                    self.request(Request::Logout);
                                    self.confirm_exit = false;
                                    self.settings = false;
                                }
                            } else if ui.button(crate::lang::t("Log out of Telegram","Выйти из Telegram")).clicked() {
                                self.confirm_exit = true;
                            }
                        }
                        _ => {}
                    }
                }
                }
                if self.tab!=3 && ui.add_sized([ui.available_width(),38.],Button::new(RichText::new(crate::lang::t("Done","Готово")).color(self.prefs.accent())).corner_radius(14).fill(self.prefs.accent().gamma_multiply(0.14))).clicked(){self.open_settings(3);}
            });
        self.settings &= open;
        let dirty = Id::new("preferences-dirty");
        if save {
            ctx.data_mut(|d| d.insert_temp(dirty, true));
        }
        if !ctx.input(|i| i.pointer.any_down())
            && ctx.data_mut(|d| d.remove_temp::<bool>(dirty)).is_some()
        {
            self.save_prefs();
        }
    }

    pub fn sidebar(&mut self, ui: &mut Ui) {
        if self.prefs.layout == LayoutMode::Telegram {
            self.embedded_folders(ui);
        }
        if self.compact {
            ui.vertical_centered(|ui| {
                if icon(
                    ui,
                    "search",
                    crate::lang::t("Search · Ctrl+F", "Поиск · Ctrl+F"),
                    false,
                ) {
                    self.start_search(ui.ctx());
                }
            });
        } else {
            ui.add_space(5.);
            Frame::NONE
                .corner_radius(8)
                .fill(tint(4, 10, 19, 183))
                .inner_margin(Margin::symmetric(5, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        if icon(
                            ui,
                            "search",
                            crate::lang::t("Find chats", "Поиск диалогов"),
                            false,
                        ) {
                            self.start_search(ui.ctx());
                        }
                        let input = ui.add(
                            TextEdit::singleline(&mut self.account.query)
                                .id(Id::new("query"))
                                .hint_text(crate::lang::t("Search", "Поиск"))
                                .frame(false)
                                .desired_width((ui.available_width() - 63.).max(40.)),
                        );
                        if input.changed() {
                            self.account.global.open = true;
                        }
                        if self.account.global.open {
                            if icon(
                                ui,
                                "close",
                                crate::lang::t("Close search", "Закрыть поиск"),
                                false,
                            ) {
                                self.close_search();
                            }
                        } else if self.account.stage == Stage::Demo {
                            if ui.small_button(crate::lang::t("Log in", "Вход")).clicked() {
                                self.account = Account::default();
                                self.request(Request::Restore);
                            }
                        } else if let Some(me) =
                            self.account.chats.iter().find(|c| c.own_dialog).cloned()
                        {
                            let (r, button) =
                                ui.allocate_exact_size(Vec2::splat(32.), Sense::click());
                            self.portrait(ui, r.center(), 14., &me);
                            if button
                                .on_hover_text(crate::lang::t("Profile", "Профиль"))
                                .clicked()
                            {
                                self.open_profile(&me);
                            }
                        } else if icon(ui, "refresh", crate::lang::t("Refresh", "Обновить"), false)
                        {
                            self.refresh();
                        }
                    });
                });
        }
        ui.add_space(10.);
        self.search_tick(ui);
        let mut hit = None;
        let q = self.account.query.trim().to_lowercase();
        let mut clicked = None;
        let mut profile = None;
        ScrollArea::vertical()
            .id_salt(("dialogs", &q))
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                let mut shown = 0;
                for chat in &self.account.chats {
                    if if q.is_empty() {
                        !folders::visible(chat, self.account.filter)
                    } else {
                        !global::matches(chat, &q)
                    } {
                        continue;
                    }
                    shown += 1;
                    let active = Some(chat.id) == self.account.selected;
                    let (_, r) = ui.allocate_space(vec2(
                        ui.available_width(),
                        if self.compact { 60. } else { 57. },
                    ));
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let response =
                        ui.interact(r, ui.id().with(("dialog", chat.id)), Sense::click());
                    let p = ui.painter();
                    let anim =
                        ui.ctx()
                            .animate_bool_with_time(response.id.with(chat.id), active, 0.18);
                    let hover = ui.ctx().animate_bool_with_time(
                        response.id.with("hover"),
                        response.hovered(),
                        0.12,
                    );
                    p.rect_filled(r, 15, self.prefs.accent().gamma_multiply(anim * 0.23));
                    p.rect_filled(r, 15, white((hover * 18.) as u8));
                    Popup::context_menu(&response)
                        .frame(Frame::NONE)
                        .show(|ui| {
                            present::popup(
                                ui,
                                (
                                    self.prefs.menu_color,
                                    self.prefs.menu_alpha,
                                    self.prefs.menu_blur,
                                ),
                                |ui| {
                                    if let Some(a) = dialog::menu(ui, chat, &self.account.folders) {
                                        self.account.dialog.choice = Some((chat.clone(), a));
                                    }
                                },
                            )
                        });
                    if self.compact {
                        self.portrait(ui, r.center(), 22., chat);

                        if response.on_hover_text(&chat.name).clicked() {
                            clicked = Some(chat.id);
                        }
                        continue;
                    }
                    let center = r.left_center() + vec2(27., 0.);
                    self.portrait(ui, center, 22., chat);

                    if response.clicked()
                        && response
                            .interact_pointer_pos()
                            .is_some_and(|point| point.distance(center) <= 22.)
                    {
                        profile = Some(chat.clone());
                    }
                    let text =
                        p.with_clip_rect(r.shrink2(vec2(0., 5.)).with_max_x(r.right() - 54.));
                    clipped_line(&text, r.min + vec2(56., 17.), &chat.name, 15.5, true, INK);
                    let short = snippet(&self.prefs.display(&chat.preview), 64);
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
                    let sub = p.with_clip_rect(r.with_max_x(
                        r.right()
                            - if !self.prefs.hide_unread && chat.unread > 0 {
                                44.
                            } else {
                                12.
                            },
                    ));
                    if !self.prefs.streamer
                        && let Some(d) = self
                            .account
                            .vault
                            .parked
                            .get(&chat.id)
                            .or_else(|| self.account.drafts.get(&chat.id))
                        && (!d.text.trim().is_empty() || d.has_attachment())
                    {
                        let description = if d.text.trim().is_empty() {
                            lang::t("Attachment", "Вложение").into()
                        } else {
                            snippet(&d.text, 52)
                        };
                        let caption = lang::t("Draft", "Черновик");
                        let color = Color32::from_rgb(255, 154, 138);
                        let at = r.min + vec2(56., 39.);
                        clipped_line(&sub, at, caption, 13.5, true, color);
                        let dx = sub
                            .layout_no_wrap(caption.to_owned(), font(13.5, true), color)
                            .size()
                            .x
                            + 6.;
                        clipped_line(&sub, at + vec2(dx, 0.), &description, 13.5, false, DIM);
                    } else {
                        clipped_line(&sub, r.min + vec2(56., 39.), preview, 13.5, false, DIM);
                    }
                    label(
                        p,
                        r.right_top() + vec2(-6., 17.),
                        Align2::RIGHT_CENTER,
                        &chat.time,
                        11.5,
                        false,
                        if active { self.prefs.accent() } else { DIM },
                    );
                    if !self.prefs.hide_unread && chat.unread > 0 {
                        let b = Rect::from_center_size(
                            r.right_bottom() - vec2(20., 17.),
                            vec2(if chat.unread > 99 { 31. } else { 22. }, 21.),
                        );
                        p.rect_filled(b, 11, white(189));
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
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked()
                        && profile.is_none()
                    {
                        clicked = Some(chat.id);
                    }
                }
                if !q.is_empty() && self.account.stage == Stage::Chats {
                    hit = self.results(ui);
                } else if shown == 0 && self.pending.is_none() {
                    ui.label(crate::lang::t("No chats found", "Чаты не найдены"));
                }
                if matches!(self.pending, Some(Request::Dialogs(true))) {
                    ui.spinner();
                }
            });
        if let Some((ch, mid)) = hit {
            self.open_hit(ch, mid);
            return;
        }
        if let Some(chat) = profile {
            self.open_profile(&chat);
        }
        if let Some(id) = clicked {
            if self.account.global.open {
                self.close_search();
            }
            self.select(id);
        }
    }
}
