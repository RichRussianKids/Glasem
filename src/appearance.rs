use super::*;
use crate::lang::t;

// Miniatures use the same pane order and dock positions as layout::workspace.
fn sample(ui: &mut Ui, mode: LayoutMode, name: &str, selected: bool, accent: Color32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(110., 68.), Sense::click());
    let p = ui.painter();
    let f = ui
        .ctx()
        .animate_bool_with_time(resp.id, selected || resp.hovered(), 0.14);
    p.rect_filled(r, 12, white((10. + f * 12.) as u8));
    if selected {
        p.rect_stroke(r, 12, Stroke::new(1.4_f32, accent), StrokeKind::Inside);
    }
    let mut a = r.shrink2(vec2(10., 8.));
    a.max.y -= 19.;
    let pane = |r: Rect, nav: bool| {
        p.rect_filled(r, 3, if nav { accent } else { white(96) });
    };
    let mut take = |w: f32, right: bool, nav: bool| {
        let mut rect = a;
        if right {
            rect.min.x = rect.max.x - w;
            a.max.x = rect.min.x - 3.;
        } else {
            rect.max.x = rect.min.x + w;
            a.min.x = rect.max.x + 3.;
        }
        pane(rect, nav);
    };
    match mode {
        LayoutMode::Glasem => {
            take(8., false, true);
            take(21., false, false);
        }
        LayoutMode::Mirror => {
            take(8., true, true);
            take(21., true, false);
        }
        LayoutMode::Middle => {
            take(21., false, false);
            take(8., false, true);
        }
        LayoutMode::Telegram => take(24., false, true),
        LayoutMode::Compact | LayoutMode::Studio => {
            let mut dock = a;
            if mode == LayoutMode::Compact {
                dock.min.y = dock.max.y - 5.;
                a.max.y -= 8.;
            } else {
                dock.max.y = dock.min.y + 5.;
                a.min.y += 8.;
            }
            pane(dock, true);
            let mut left = a;
            left.max.x = left.min.x + if mode == LayoutMode::Compact { 9. } else { 21. };
            pane(left, false);
            a.min.x = left.max.x + 3.;
        }
    }
    p.rect_filled(a, 4, white(36));
    for (y, right) in [(7., false), (14., true)] {
        let pos = if right {
            a.right_top() + vec2(-21., y)
        } else {
            a.left_top() + vec2(4., y)
        };
        p.rect_filled(Rect::from_min_size(pos, vec2(17., 4.)), 2, white(138));
    }
    label(
        p,
        r.center_bottom() - vec2(0., 13.),
        Align2::CENTER_CENTER,
        name,
        13.,
        selected,
        INK,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
fn balanced(p: &mut Settings) {
    p.frost = true;
    p.wallpaper = false;
    p.system_acrylic = false;
    p.blur = 14;
    p.opacity = 40;
    p.tint = 4;
    p.color = [36, 72, 105];
}
impl Glasem {
    pub fn appearance(&mut self, ui: &mut Ui, save: &mut bool) {
        let fallback = self.system_blur.fallback();
        let p = &mut self.prefs;
        ui.horizontal(|ui| {
            ui.strong(t("Glass", "Стекло"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(t("Restore live glass", "Вернуть живой фон"))
                    .clicked()
                {
                    balanced(p);
                    health::display_changed();
                    *save = true;
                }
            });
        });
        let mut mode = if p.wallpaper {
            2
        } else if p.system_acrylic {
            1
        } else {
            0
        };
        ui.horizontal(|ui| {
            for (n, title) in [
                (0, t("Live · Air", "Живой · Air")),
                (1, "Acrylic"),
                (2, t("Wallpaper", "Обои")),
            ] {
                if ui
                    .add_sized(
                        [108., 30.],
                        Button::new(title).corner_radius(10).selected(mode == n),
                    )
                    .clicked()
                {
                    mode = n;
                    p.system_acrylic = n == 1;
                    p.wallpaper = n == 2;
                    p.frost = true;
                    health::display_changed();
                    *save = true;
                }
            }
        });
        ui.weak(match mode {
            2 => t(
                "Static desktop wallpaper. Other windows will not appear.",
                "Статичные обои рабочего стола. Другие окна не видны.",
            ),
            1 => t(
                "Live windows · fixed Windows blur radius",
                "Живые окна · фиксированный радиус Windows",
            ),
            _ if fallback && p.frost => t(
                "Air is unavailable. System Acrylic is active.",
                "Air недоступен. Включено системное размытие.",
            ),
            _ => t(
                "Live windows behind each pane · Ctrl + Shift + B",
                "Окна под каждой панелью · Ctrl + Shift + B",
            ),
        });
        if !p.wallpaper && p.frost && !self.acrylic {
            ui.small(t(
                "Check Windows transparency effects.",
                "Проверьте эффекты прозрачности Windows.",
            ));
        }
        *save |= ui.checkbox(&mut p.frost, t("Blur", "Размытие")).changed();
        ui.add_enabled_ui(!p.system_acrylic, |ui| {
            if ui
                .add(
                    Slider::new(&mut p.blur, 1..=48)
                        .suffix(" px")
                        .text(t("Blur strength", "Сила размытия")),
                )
                .changed()
            {
                p.frost = true;
                *save = true;
            }
        });
        *save |= ui
            .add(
                Slider::new(&mut p.opacity, 12..=100)
                    .suffix("%")
                    .text(t("Glass shading", "Затемнение стекла")),
            )
            .changed();
        ui.horizontal(|ui| {
            *save |= ui.color_edit_button_srgb(&mut p.color).changed();
            *save |= ui
                .add(
                    Slider::new(&mut p.tint, 0..=80)
                        .suffix("%")
                        .text(t("Tint", "Тонировка")),
                )
                .changed();
        });
        if !p.wallpaper {
            let through = (100 - p.opacity.min(100)) as u16 * (100 - p.tint.min(80)) as u16 / 100;
            if through < 25 {
                ui.colored_label(
                    Color32::from_rgb(243, 192, 109),
                    crate::localized!(
                        "Only {through}% of the background is visible. Reduce shading or tint.",
                        "Видно всего {through}% фона. Уменьшите затемнение или тонировку."
                    ),
                );
            }
        }
        health::status(ui, p, fallback, self.acrylic);
        ui.separator();
        ui.strong(t("Layout", "Расположение"));
        Grid::new("layouts")
            .num_columns(3)
            .spacing([6., 5.])
            .show(ui, |ui| {
                for (i, (mode, name)) in LayoutMode::all().into_iter().enumerate() {
                    if sample(ui, mode, name, mode == p.layout, p.accent()).clicked() {
                        p.layout = mode;
                        *save = true;
                    }
                    if i % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
        ui.horizontal(|ui| {
            *save |= ui.color_edit_button_srgb(&mut p.accent_rgb).changed();
            *save |= ui
                .add(
                    Slider::new(&mut p.accent_alpha, 0..=100)
                        .suffix("%")
                        .text(t("Accent opacity", "Плотность акцента")),
                )
                .changed();
        });
        *save |= ui
            .add(
                Slider::new(&mut p.zoom, 70..=130)
                    .step_by(5.)
                    .suffix("%")
                    .text(t("Scale", "Масштаб")),
            )
            .changed();
        *save |= ui
            .add(
                Slider::new(&mut p.column_width, 540..=1560)
                    .step_by(20.)
                    .suffix(" px")
                    .text(t("Chat width", "Ширина чата")),
            )
            .changed();
        *save |= ui
            .add(
                Slider::new(&mut p.curve, 0..=40)
                    .suffix(" px")
                    .text(t("Panel corners", "Углы панелей")),
            )
            .changed();
        *save |= ui
            .add(
                Slider::new(&mut p.message_radius, 0..=22)
                    .text(t("Message corners", "Углы сообщений")),
            )
            .changed();
        *save |= ui
            .add(
                Slider::new(&mut p.avatar_radius, 0..=22)
                    .text(t("Avatar corners", "Углы аватаров")),
            )
            .changed();
    }
}
#[test]
fn reset_glass_keeps_layout_and_colors() {
    let mut p = Settings {
        layout: LayoutMode::Compact,
        accent_rgb: [5, 9, 10],
        wallpaper: true,
        system_acrylic: true,
        opacity: 100,
        frost: false,
        ..Default::default()
    };
    balanced(&mut p);
    assert!(!p.wallpaper && !p.system_acrylic && p.frost && p.opacity == 40 && p.blur == 14);
    assert!(p.layout == LayoutMode::Compact && p.accent_rgb == [5, 9, 10]);
}
