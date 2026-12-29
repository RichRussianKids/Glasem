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
        let menu = ui.add(Button::new("   ").min_size(vec2(34., 32.)).frame(false));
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
                    ui.separator();
                    let count = self.account.chats.iter().filter(|c| c.archived).count();
                    if ui.button("☆     Избранное").clicked() {
                        if let Some(chat) = self.account.chats.iter().find(|c| c.own_dialog) {
                            self.select(chat.id);
                        } else {
                            self.error = "Избранное пока не загружено".into();
                        }
                        ui.close();
                    }
                    if ui.button(format!("▣     Архив   ·   {count}")).clicked() {
                        self.account.filter = 5;
                        self.account.query.clear();
                        ui.close();
                    }
                    for (n, title) in [
                        (4, "♙     Контакты"),
                        (5, "☎     Звонки"),
                        (6, "▤     Папки чатов"),
                        (3, "⚙     Настройки"),
                        (1, "◈     AyuGram"),
                    ] {
                        if ui.button(title).clicked() {
                            self.open_settings(n);
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui
                        .checkbox(&mut self.prefs.ghost, "Режим призрака")
                        .changed()
                    {
                        self.save_prefs();
                    }
                    ui.menu_button("•••     Ещё", |ui| {
                        if ui.button("Оформление").clicked() {
                            self.open_settings(0);
                            ui.close();
                        }
                        if ui.button("Аккаунт и обновления").clicked() {
                            self.open_settings(2);
                            ui.close();
                        }
                        if self.account.stage == Stage::Chats
                            && ui.button("Обновить чаты").clicked()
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
            (0, "Все"),
            (1, "Личные"),
            (2, "Новые"),
            (3, "Группы"),
            (4, "Каналы"),
            (5, "Архив"),
        ];
        let choices = builtins[usize::from(self.prefs.hide_all)..1]
            .iter()
            .copied()
            .chain(self.account.folders.iter().map(|(i, n)| (*i, n.as_str())))
            .chain(builtins[1..].iter().copied());
        for (i, title) in choices {
            let active = self.account.filter == i;
            let col = if active { INK } else { DIM };
            let size = if across {
                vec2(
                    (title.chars().count() as f32 * 7. + 44.).clamp(74., 156.),
                    34.,
                )
            } else {
                vec2(ui.available_width(), 57.)
            };
            let (r, response) = ui.allocate_exact_size(size, Sense::click());
            if ui.is_rect_visible(r) {
                let p = ui.painter_at(r);
                if active || response.hovered() {
                    p.rect_filled(r, 12, if active { white(30) } else { white(15) });
                }
                let c = if across {
                    r.left_center() + vec2(17., 0.)
                } else {
                    r.center() - vec2(0., 9.)
                };
                let w = if across { 8. } else { 11. };
                p.rect_filled(Rect::from_center_size(c, vec2(w * 2., w * 1.35)), 3, col);
                p.rect_filled(
                    Rect::from_min_size(c - vec2(w, w * 0.9), vec2(w * 0.92, w * 0.55)),
                    2,
                    col,
                );
                let caption = if across {
                    snippet(title, 15)
                } else {
                    snippet(title, 9)
                };
                label(
                    &p,
                    if across {
                        c + vec2(14., 0.)
                    } else {
                        c + vec2(0., 21.)
                    },
                    if across {
                        Align2::LEFT_CENTER
                    } else {
                        Align2::CENTER_CENTER
                    },
                    caption,
                    if across { 13. } else { 11. },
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
                    ScrollArea::horizontal()
                        .id_salt("folder-dock")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| self.folders(ui, true));
                        });
                });
            });
    }
    fn list(&mut self, ctx: &Context, right: bool) {
        let panel = if right {
            SidePanel::right("chat-list-r")
        } else {
            SidePanel::left("chat-list-l")
        };
        let width = if self.compact {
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
        self.compact = mode == Compact || ctx.content_rect().width() < 760.;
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
                ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
                    ui.horizontal(|ui| self.folders(ui, true));
                });
            }
        });
    }
}
