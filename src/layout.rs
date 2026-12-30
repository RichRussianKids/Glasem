use super::*;
use LayoutMode::{Compact, Middle, Mirror, Studio, Telegram};

impl Glasem {
    pub fn portrait(&self, ui: &Ui, center: Pos2, r: f32, c: &Chat) {
        if let Some(texture) = self.account.avatars.get(&c.id) {
            Image::new(texture)
                .corner_radius(self.prefs.avatar_radius.min(r as u8))
                .paint_at(ui, Rect::from_center_size(center, Vec2::splat(2. * r)));
        } else {
            avatar(
                ui.painter(),
                center,
                r,
                c.id,
                &c.name,
                self.prefs.avatar_radius,
            );
        }
    }
    fn menu(&mut self, ui: &mut Ui) {
        ui.visuals_mut().button_frame = false;
        let menu = ui.add(Button::new("   ").min_size(vec2(34., 34.)).frame(false));
        let popup = Popup::menu(&menu);
        #[cfg(feature = "preview")]
        let popup = if self.ticks / 12 == 15 {
            popup.open(true)
        } else {
            popup
        };
        popup.frame(Frame::NONE).show(|ui| {
            present::popup(
                ui,
                (
                    self.prefs.menu_color,
                    self.prefs.menu_alpha,
                    self.prefs.menu_blur,
                ),
                |ui| {
                    self.identity(ui, false);
                    if message_menu::row(ui, "user", lang::t("Accounts", "Аккаунты")).clicked()
                    {
                        self.open_settings(9);
                        ui.close();
                    }
                    ui.separator();
                    let count = self.account.chats.iter().filter(|c| c.archived).count();
                    if message_menu::row(ui, "save", crate::lang::t("Saved Messages", "Избранное"))
                        .clicked()
                    {
                        if let Some(chat) = self.account.chats.iter().find(|c| c.own_dialog) {
                            self.select(chat.id);
                        } else {
                            self.error = crate::lang::t(
                                "Saved Messages has not loaded yet",
                                "Избранное пока не загружено",
                            )
                            .into();
                        }
                        ui.close();
                    }
                    if message_menu::row(
                        ui,
                        "archive",
                        &crate::localized!("Archived chats   ·   {count}", "Архив   ·   {count}"),
                    )
                    .clicked()
                    {
                        self.account.filter = 5;
                        self.account.query.clear();
                        ui.close();
                    }
                    for (n, kind, title) in [
                        (4, "user", crate::lang::t("Contacts", "Контакты")),
                        (5, "phone", crate::lang::t("Calls", "Звонки")),
                        (6, "folder", crate::lang::t("Chat folders", "Папки чатов")),
                        (3, "settings", crate::lang::t("Settings", "Настройки")),
                        (1, "ghost", "AyuGram"),
                    ] {
                        if message_menu::row(ui, kind, title).clicked() {
                            self.open_settings(n);
                            ui.close();
                        }
                    }
                    ui.separator();
                    let ghost = message_menu::row(
                        ui,
                        "ghost",
                        crate::lang::t("Ghost mode", "Режим призрака"),
                    );
                    if ghost.clicked() {
                        self.prefs.ghost = !self.prefs.ghost;
                        self.save_prefs();
                    }
                    let t = ui.ctx().animate_bool_with_time(
                        ghost.id.with("enabled"),
                        self.prefs.ghost,
                        0.16,
                    );
                    let c = ghost.rect.right_center() - vec2(23., 0.);
                    let p = ui.painter();
                    p.rect_filled(
                        Rect::from_center_size(c, vec2(34., 19.)),
                        10,
                        Color32::from_rgb(74, (85. + t * 114.) as u8, (102. + t * 68.) as u8),
                    );
                    p.circle_filled(c + vec2(-7.5 + 15. * t, 0.), 7., Color32::WHITE);
                    message_menu::sub(ui, "more", crate::lang::t("More", "Ещё"), |ui| {
                        if ui
                            .button(crate::lang::t("Appearance", "Оформление"))
                            .clicked()
                        {
                            self.open_settings(0);
                            ui.close();
                        }
                        if ui
                            .button(crate::lang::t(
                                "Account and updates",
                                "Аккаунт и обновления",
                            ))
                            .clicked()
                        {
                            self.open_settings(2);
                            ui.close();
                        }
                        if self.account.stage == Stage::Chats
                            && ui
                                .button(crate::lang::t("Refresh chats", "Обновить чаты"))
                                .clicked()
                        {
                            self.refresh();
                            ui.close();
                        }
                    });
                },
            );
        });
        let c = menu.rect.center();
        for y in [-5., 0., 5.] {
            ui.painter().line_segment(
                [c + vec2(-8., y), c + vec2(8., y)],
                Stroke::new(1.5_f32, INK),
            );
        }
    }
    fn folders(&mut self, ui: &mut Ui, across: bool) {
        let builtins = [
            (0, crate::lang::t("All", "Все")),
            (1, crate::lang::t("Private", "Личные")),
            (2, crate::lang::t("Unread", "Новые")),
            (3, crate::lang::t("Groups", "Группы")),
            (4, crate::lang::t("Channels", "Каналы")),
            (5, crate::lang::t("Archive", "Архив")),
        ];
        let choices = builtins[usize::from(self.prefs.hide_all)..1]
            .iter()
            .copied()
            .chain(self.account.folders.iter().map(|(i, n)| (*i, n.as_str())))
            .chain(builtins[1..].iter().copied());
        for (i, title) in choices {
            let active = self.account.filter == i;
            let caption = snippet(title, if across { 18 } else { 9 });
            let fs = if across { 14. } else { 11. };
            let text_width = ui
                .painter()
                .layout_no_wrap(caption.clone(), font(fs, true), INK)
                .size()
                .x;
            let size = if across {
                vec2((text_width + 46.).clamp(62., 192.), 34.)
            } else {
                vec2(ui.available_width(), 57.)
            };
            let (r, response) = ui.allocate_exact_size(size, Sense::click());
            if ui.is_rect_visible(r) {
                let p = ui.painter_at(r);
                let progress = ui
                    .ctx()
                    .animate_bool_with_time(response.id.with(i), active, 0.17);
                let hover = ui.ctx().animate_bool_with_time(
                    response.id.with("hover"),
                    response.hovered(),
                    0.12,
                );
                let col = white((171. + progress * 84. + hover * 22.).min(255.) as u8);
                p.rect_filled(
                    r,
                    11,
                    self.prefs
                        .accent()
                        .gamma_multiply(progress * 0.23 + hover * 0.1),
                );
                let c = if across {
                    r.left_center() + vec2(17., 0.)
                } else {
                    r.center() - vec2(0., 10.)
                };
                glyph(
                    &p,
                    c,
                    match i {
                        1 => "user",
                        5 => "archive",
                        _ => "folder",
                    },
                    col,
                );
                label(
                    &p,
                    if across {
                        r.left_center() + vec2(34., 0.)
                    } else {
                        c + vec2(0., 22.)
                    },
                    if across {
                        Align2::LEFT_CENTER
                    } else {
                        Align2::CENTER_CENTER
                    },
                    caption,
                    fs,
                    true,
                    col,
                );
            }
            if response
                .on_hover_text(title)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.account.filter = i;
                self.account.query.clear();
            }
        }
    }
    fn tile(&self, ui: &Ui, pad: f32) {
        self.glass
            .panel(ui.painter(), ui.max_rect().expand(pad), &self.prefs);
    }
    fn rail(&mut self, ctx: &Context, right: bool) {
        let panel = if right {
            SidePanel::right("folders-r")
        } else {
            SidePanel::left("folders-l")
        };
        panel
            .resizable(false)
            .exact_width(79.)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(15))
            .show(ctx, |ui| {
                self.tile(ui, 6.);
                ui.vertical_centered(|ui| self.menu(ui));
                ui.spacing_mut().item_spacing.y = 2.;
                ui.add_space(6.);
                ScrollArea::vertical()
                    .id_salt("folder-scroll")
                    .show(ui, |ui| self.folders(ui, false));
            });
    }
    fn folder_strip(&mut self, ui: &mut Ui, key: &str) {
        ScrollArea::horizontal()
            .id_salt(key)
            .max_height(34.)
            .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_height(34.);
                ui.spacing_mut().item_spacing.x = 4.;
                ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                    self.folders(ui, true)
                });
            });
    }
    fn dock(&mut self, ctx: &Context, bottom: bool) {
        let panel = if bottom {
            TopBottomPanel::bottom("folders-b")
        } else {
            TopBottomPanel::top("folders-t")
        };
        panel
            .exact_height(58.)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(12))
            .show(ctx, |ui| {
                self.tile(ui, 6.);
                ui.horizontal(|ui| {
                    self.menu(ui);
                    self.folder_strip(ui, "folder-dock");
                });
            });
    }
    fn list(&mut self, ctx: &Context, right: bool) {
        let panel = if right {
            SidePanel::right("chat-list-r")
        } else {
            SidePanel::left("chat-list-l")
        };
        let width = if self.account.global.open {
            (ctx.content_rect().width() * 0.32).clamp(280., 392.)
        } else if self.compact {
            88.
        } else {
            (ctx.content_rect().width() * 0.213).clamp(231., 338.)
        };
        panel
            .resizable(false)
            .exact_width(width)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(16))
            .show(ctx, |ui| {
                self.tile(ui, 8.);
                self.sidebar(ui);
            });
    }
    pub fn workspace(&mut self, ctx: &Context) {
        let mode = self.prefs.layout;
        self.compact =
            (mode == Compact || ctx.content_rect().width() < 760.) && !self.account.global.open;
        match mode {
            LayoutMode::Glasem => {
                self.rail(ctx, false);
                self.list(ctx, false);
            }
            Mirror => {
                self.rail(ctx, true);
                self.list(ctx, true);
            }
            Middle => {
                self.list(ctx, false);
                self.rail(ctx, false);
            }
            Telegram => self.list(ctx, false),
            Studio | Compact => {
                self.dock(ctx, mode == Compact);
                self.list(ctx, false);
            }
        }
        let r = ctx.available_rect().shrink(8.);
        self.glass
            .panel(&ctx.layer_painter(LayerId::background()), r, &self.prefs);
        self.thread(ctx);
    }
    pub fn embedded_folders(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.menu(ui);
            if !self.compact {
                self.folder_strip(ui, "tabs");
            }
        });
    }
}
