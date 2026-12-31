use eframe::egui::*;
pub const INK: Color32 = Color32::from_rgb(248, 249, 250);
pub const DIM: Color32 = Color32::from_rgb(194, 199, 204);
pub const MINT: Color32 = Color32::from_rgb(148, 243, 217);
pub const DEEP: Color32 = Color32::from_rgb(12, 46, 46);
pub fn white(a: u8) -> Color32 {
    Color32::from_white_alpha(a)
}
pub fn tint(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name("strong".into()))
    } else {
        FontId::proportional(size)
    }
}
pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into()))
        .join("Fonts");
    for (name, file) in [
        ("regular", "segoeui.ttf"),
        ("bold", "seguisb.ttf"),
        ("symbols", "seguisym.ttf"),
        ("emoji", "seguiemj.ttf"),
        ("cjk", "msyh.ttc"),
        ("jp", "YuGothR.ttc"),
    ] {
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
        }
    }
    let mut regular = fonts.families[&FontFamily::Proportional].clone();
    for name in ["emoji", "symbols", "cjk", "jp"] {
        if fonts.font_data.contains_key(name) {
            regular.push(name.into());
        }
    }
    if fonts.font_data.contains_key("regular") {
        regular.insert(0, "regular".into());
    }
    fonts
        .families
        .insert(FontFamily::Proportional, regular.clone());
    if fonts.font_data.contains_key("bold") {
        regular.insert(0, "bold".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("strong".into()), regular);
    ctx.set_fonts(fonts);
    let mut v = Visuals::dark();
    v.override_text_color = Some(INK);
    v.selection.bg_fill = Color32::from_rgb(52, 120, 117);
    v.hyperlink_color = MINT;
    v.window_fill = Color32::from_rgb(35, 38, 43);
    v.popup_shadow = Shadow::NONE;
    for (state, alpha) in [
        (&mut v.widgets.inactive, 18),
        (&mut v.widgets.hovered, 34),
        (&mut v.widgets.active, 48),
        (&mut v.widgets.open, 38),
    ] {
        state.corner_radius = CornerRadius::same(11);
        state.bg_stroke = Stroke::NONE;
        state.weak_bg_fill = white(alpha);
        state.bg_fill = white(alpha + 6);
    }
    v.extreme_bg_color = tint(6, 12, 22, 148);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles.insert(TextStyle::Button, font(14., true));
        s.spacing.button_padding = vec2(12., 7.);
        s.spacing.interact_size.y = 30.;
        s.spacing.item_spacing = vec2(8., 6.);
    });
}
pub fn label(
    p: &Painter,
    pos: Pos2,
    align: Align2,
    text: impl ToString,
    size: f32,
    bold: bool,
    color: Color32,
) {
    p.text(pos, align, text, font(size, bold), color);
}
pub fn gem(p: &Painter, c: Pos2, r: f32) {
    let a = c + vec2(-0.94, -0.26) * r;
    let b = c + vec2(0.94, -0.89) * r;
    let d = c + vec2(0.40, 0.86) * r;
    let e = c + vec2(-0.18, 0.38) * r;
    let f = c + vec2(-0.26, 0.91) * r;
    let g = c + vec2(-0.45, 0.16) * r;
    for (pts, col) in [
        ([a, b, g], Color32::from_rgb(219, 255, 248)),
        ([g, b, f], Color32::from_rgb(76, 186, 178)),
        ([e, b, d], MINT),
        ([e, d, f], Color32::from_rgb(87, 161, 185)),
    ] {
        p.add(Shape::convex_polygon(pts.to_vec(), col, Stroke::NONE));
    }
}
pub fn avatar(p: &Painter, c: Pos2, r: f32, id: i64, name: &str, radius: u8) {
    let palette = [
        (76, 118, 161),
        (163, 101, 124),
        (79, 143, 130),
        (185, 121, 84),
        (122, 116, 173),
        (100, 131, 164),
        (147, 118, 95),
        (99, 142, 155),
    ];
    let (a, b, d) = palette[id.unsigned_abs() as usize % palette.len()];
    let rect = Rect::from_center_size(c, Vec2::splat(2. * r));
    p.rect_filled(rect, radius, Color32::from_rgb(a, b, d));
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, white(55)),
        StrokeKind::Inside,
    );
    let letters: String = name
        .split_whitespace()
        .take(2)
        .filter_map(|s| s.chars().next())
        .collect();
    label(
        p,
        c,
        Align2::CENTER_CENTER,
        letters.to_uppercase(),
        r * 0.75,
        true,
        INK,
    );
}
pub fn icon(ui: &mut Ui, kind: &str, tip: &str, on: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(34., 34.), Sense::click());
    let p = ui.painter();
    let c = r.center();
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, on || response.hovered(), 0.14);
    p.rect_filled(r, 11, white((t * 28.) as u8));
    let col = if on { MINT } else { INK };
    glyph(p, c, kind, col);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

pub fn glyph(p: &Painter, c: Pos2, kind: &str, col: Color32) {
    let pt = |x, y| c + vec2(x, y);
    let st = Stroke::new(1.65_f32, col);
    let path = |pts: &[(f32, f32)]| {
        p.line(pts.iter().map(|&(x, y)| pt(x, y)).collect(), st);
    };
    let rect = |x, y, w, h, r: u8| {
        p.rect_stroke(
            Rect::from_min_size(pt(x, y), vec2(w, h)),
            r,
            st,
            StrokeKind::Middle,
        );
    };
    let arc = |a: f32, b: f32, r: f32| {
        p.line(
            (0..=32)
                .map(|i| c + Vec2::angled(a + (b - a) * i as f32 / 32.) * r)
                .collect(),
            st,
        );
    };
    let stroke = Stroke::new(1.7_f32, col);
    let line = |x, y, u, v| {
        p.line_segment([c + vec2(x, y), c + vec2(u, v)], stroke);
    };
    match kind {
        "smile" => {
            p.circle_stroke(c, 9., st);
            for x in [-3., 3.] {
                p.circle_filled(pt(x, -2.5), 1.1, col);
            }
            arc(0.42, 2.72, 4.6);
        }
        "settings" => {
            for (y, x) in [(-6., -3.), (0., 4.), (6., -1.)] {
                line(-9., y, x - 2., y);
                line(x + 2., y, 9., y);
                p.circle_stroke(c + vec2(x, y), 2., stroke);
            }
        }
        "close" => {
            line(-5., -5., 5., 5.);
            line(5., -5., -5., 5.);
        }
        "min" => line(-6., 2., 6., 2.),
        "max" => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(11., 11.)),
                2,
                Stroke::new(1.25_f32, col),
                StrokeKind::Inside,
            );
        }
        "read" => {
            line(-7., 0., -2., 5.);
            line(-2., 5., 7., -5.);
        }
        "clear" => {
            line(-7., -4., 7., -4.);
            line(-2., -7., 2., -7.);
            path(&[(-5., -4.), (-4., 7.), (4., 7.), (5., -4.)]);
        }
        "leave" => {
            path(&[(0., -7.), (-7., -7.), (-7., 7.), (0., 7.)]);
            line(-2., 0., 8., 0.);
            path(&[(4., -4.), (8., 0.), (4., 4.)]);
        }
        "clock" => {
            p.circle_stroke(c, 7.5, Stroke::new(1.5_f32, col));
            line(0., -4., 0., 0.);
            line(0., 0., 3., 2.);
        }
        "reply" => {
            path(&[(-2., -6.), (-8., 0.), (-2., 6.)]);
            path(&[(-8., 0.), (1., 0.), (5., 1.), (7., 4.), (7., 7.)]);
        }
        "search" => {
            p.circle_stroke(c - vec2(1.5, 1.5), 6., stroke);
            line(3., 3., 8., 8.);
        }
        "bell" | "muted" => {
            path(&[
                (-8., 5.),
                (-6., 1.),
                (-6., -3.),
                (-5., -6.),
                (-3., -8.),
                (0., -9.),
                (3., -8.),
                (5., -6.),
                (6., -3.),
                (6., 1.),
                (8., 5.),
                (-8., 5.),
            ]);
            path(&[(-2., 8.), (0., 9.), (2., 8.)]);
            if kind == "muted" {
                line(-9., -9., 9., 9.);
            }
        }
        "phone" => {
            let points = [
                (-8., -8.),
                (-4., -9.),
                (-2., -4.),
                (-4., -2.),
                (-1., 2.),
                (2., 4.),
                (4., 2.),
                (9., 4.),
                (8., 8.),
                (4., 9.),
                (-1., 7.),
                (-6., 2.),
                (-9., -4.),
                (-8., -8.),
            ];
            p.add(Shape::line(
                points.into_iter().map(|(x, y)| c + vec2(x, y)).collect(),
                stroke,
            ));
        }
        "plus" => {
            line(-7., 0., 7., 0.);
            line(0., -7., 0., 7.);
        }
        "pin" => {
            line(-5., -6., 5., -6.);
            line(-3., -6., -3., -1.);
            line(3., -6., 3., -1.);
            line(-3., -1., -6., 3.);
            line(3., -1., 6., 3.);
            line(-6., 3., 6., 3.);
            line(0., 3., 0., 8.);
        }
        "ghost" => {
            let mut pts: Vec<_> = (0..=16)
                .map(|i| {
                    c + vec2(0., -1.)
                        + Vec2::angled(std::f32::consts::PI * (1. + i as f32 / 16.)) * 8.
                })
                .collect();
            for (x, y) in [
                (8., 8.),
                (4., 5.),
                (0., 8.),
                (-4., 5.),
                (-8., 8.),
                (-8., -1.),
            ] {
                pts.push(c + vec2(x, y));
            }
            p.add(Shape::line(pts, stroke));
            for x in [-3., 3.] {
                p.circle_filled(c + vec2(x, -1.), 1.25, col);
            }
        }
        "refresh" => {
            let pts = (0..=23)
                .map(|i| c + Vec2::angled(i as f32 * 0.24) * 7.)
                .collect();
            p.add(Shape::line(pts, stroke));
            line(5., -5., 5., -9.);
            line(5., -5., 1., -5.);
        }
        "photo" => {
            rect(-9., -8., 18., 16., 4);
            p.circle_filled(pt(4., -3.), 1.6, col);
            path(&[(-9., 4.), (-4., -1.), (1., 4.), (5., 1.), (9., 5.)]);
        }
        "video" => {
            rect(-10., -7., 13., 14., 3);
            path(&[(3., -2.), (9., -6.), (9., 6.), (3., 2.)]);
        }
        "file" => {
            path(&[
                (-7., -9.),
                (2., -9.),
                (7., -4.),
                (7., 9.),
                (-7., 9.),
                (-7., -9.),
            ]);
            path(&[(1., -9.), (1., -3.), (7., -3.)]);
        }
        "folder" => {
            path(&[
                (-9., -7.),
                (-3., -7.),
                (0., -4.),
                (9., -4.),
                (9., 7.),
                (-9., 7.),
                (-9., -7.),
            ]);
            line(-9., -1., 9., -1.);
        }
        "save" => path(&[
            (-6., 9.),
            (-6., -9.),
            (6., -9.),
            (6., 9.),
            (0., 4.),
            (-6., 9.),
        ]),
        "archive" => {
            rect(-9., -8., 18., 5., 1);
            rect(-8., -3., 16., 11., 2);
            line(-3., 1., 3., 1.);
        }
        "mic" => {
            rect(-4., -10., 8., 13., 4);
            arc(0., std::f32::consts::PI, 7.);
            line(0., 7., 0., 10.);
        }
        "gift" => {
            p.rect_stroke(
                Rect::from_center_size(c + vec2(0., 3.), vec2(15., 11.)),
                2,
                stroke,
                StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_center_size(c - vec2(0., 3.), vec2(18., 5.)),
                1,
                stroke,
                StrokeKind::Inside,
            );
            for x in [-3., 3.] {
                p.circle_stroke(c + vec2(x, -7.), 2.5, stroke);
            }
            line(0., -5., 0., 8.);
        }
        "music" => {
            arc(std::f32::consts::PI, std::f32::consts::TAU, 8.);
            rect(-8., 0., 5., 8., 2);
            rect(3., 0., 5., 8., 2);
        }
        "play" => {
            p.add(Shape::convex_polygon(
                vec![pt(-5., -7.), pt(-5., 7.), pt(7., 0.)],
                col,
                Stroke::NONE,
            ));
        }
        "link" => {
            let v = Vec2::angled(-std::f32::consts::FRAC_PI_4);
            for d in [-1., 1.] {
                let side = v * d;
                let normal = side.rot90();
                let base = c + side * 6.;
                let mut pts = vec![base - side * 5. - normal * 4.];
                pts.extend((0..=20).map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 20.;
                    base + side * a.sin() * 4. - normal * a.cos() * 4.
                }));
                pts.push(base - side * 5. + normal * 4.);
                p.line(pts, st);
            }
            line(-3., 3., 3., -3.);
        }
        "gif" => {
            rect(-11., -8., 22., 16., 4);
            path(&[
                (-3., -3.),
                (-7., -3.),
                (-7., 3.),
                (-3., 3.),
                (-3., 0.),
                (-5., 0.),
            ]);
            line(0., -3., 0., 3.);
            path(&[(3., 3.), (3., -3.), (7., -3.)]);
            line(3., 0., 6., 0.);
        }
        "left" | "right" => {
            let d = if kind == "right" { 1. } else { -1. };
            path(&[(-3. * d, -7.), (4. * d, 0.), (-3. * d, 7.)]);
        }
        "location" => {
            p.circle_stroke(pt(0., -2.), 3., st);
            path(&[
                (0., 10.),
                (-6., 2.),
                (-7., -3.),
                (-5., -7.),
                (0., -9.),
                (5., -7.),
                (7., -3.),
                (6., 2.),
                (0., 10.),
            ]);
        }
        "user" => {
            p.circle_stroke(pt(0., -5.), 4., st);
            path(&[
                (-8., 8.),
                (-8., 6.),
                (-6., 3.),
                (-3., 2.),
                (3., 2.),
                (6., 3.),
                (8., 6.),
                (8., 8.),
            ]);
        }
        "device" => {
            rect(-9., -8., 18., 13., 2);
            line(0., 5., 0., 9.);
            line(-5., 9., 5., 9.);
        }
        "edit" => {
            path(&[
                (-8., 8.),
                (-7., 3.),
                (5., -9.),
                (9., -5.),
                (-3., 7.),
                (-8., 8.),
            ]);
            line(2., -6., 6., -2.);
        }
        "more" => {
            for y in [-6., 0., 6.] {
                p.circle_filled(pt(0., y), 1.7, col);
            }
        }
        "qr" => {
            for (x, y) in [(-8., -8.), (2., -8.), (-8., 2.)] {
                rect(x, y, 6., 6., 1);
            }
            path(&[(2., 7.), (2., 2.), (7., 2.)]);
            line(6., 6., 8., 8.);
        }
        "rotate" => {
            arc(-2.35, 2.7, 8.);
            path(&[(-6., -10.), (-6., -5.), (-1., -5.)]);
        }
        "copy" => {
            p.rect_stroke(
                Rect::from_center_size(c + vec2(2., 2.), vec2(13., 15.)),
                3,
                stroke,
                StrokeKind::Inside,
            );
            line(-8., 5., -8., -9.);
            line(-8., -9., 5., -9.);
        }
        "download" => {
            line(0., -9., 0., 3.);
            path(&[(-5., -2.), (0., 3.), (5., -2.)]);
            path(&[(-8., 4.), (-8., 8.), (8., 8.), (8., 4.)]);
        }
        "shrink" => line(-7., 0., 7., 0.),
        "palette" => {
            arc(0., 5.2, 9.);
            path(&[(9., 0.), (5., 0.), (3., -2.), (4., -8.)]);
            for (x, y) in [(-4., -3.), (-4., 3.), (1., 5.)] {
                p.circle_filled(pt(x, y), 1.4, col);
            }
        }
        _ => {}
    }
}
pub fn dots(ui: &mut Ui, style: ([u8; 3], u8, u8), content: impl FnOnce(&mut Ui)) {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(r, 10, white(23));
    }
    glyph(ui.painter(), r.center(), "more", INK);
    Popup::menu(&response)
        .frame(Frame::NONE)
        .show(|ui| crate::present::popup(ui, style, content));
}

pub fn landscape(ui: &mut Ui, width: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width, width * 0.48), Sense::hover());
    let p = ui.painter_at(r);
    let pt = |x: f32, y: f32| pos2(r.left() + x * width, r.top() + y * r.height());
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| {
        let v = |i: usize| (a[i] * (1. - t) + b[i] * t) as u8;
        Color32::from_rgb(v(0), v(1), v(2))
    };
    for i in 0..100 {
        let t = i as f32 / 100.;
        let col = if t < 0.63 {
            mix([86., 99., 157.], [255., 184., 139.], t / 0.63)
        } else {
            mix([219., 154., 143.], [46., 68., 105.], (t - 0.63) / 0.37)
        };
        p.rect_filled(Rect::from_min_max(pt(0., t), pt(1., t + 0.012)), 0, col);
    }
    p.circle_filled(
        pt(0.64, 0.47),
        width * 0.063,
        Color32::from_rgb(255, 235, 180),
    );
    for (l, col) in [
        Color32::from_rgb(146, 107, 140),
        Color32::from_rgb(86, 82, 120),
        Color32::from_rgb(41, 52, 84),
    ]
    .into_iter()
    .enumerate()
    {
        let level = 0.61 + l as f32 * 0.05;
        for i in 0..120 {
            let x = i as f32 / 120.;
            let h = (x - 0.6).abs()
                * (0.68 - l as f32 * 0.09
                    + 0.12 * (x * 25. + l as f32 * 9.).sin()
                    + 0.044 * (x * 79.).cos());
            if h > 0.065 * l as f32 {
                p.rect_filled(
                    Rect::from_min_max(pt(x, level - h + 0.065 * l as f32), pt(x + 0.01, level)),
                    0,
                    col,
                );
            }
        }
    }
    for i in 0..27 {
        let y = 0.63 + i as f32 * 0.013;
        let x = 0.64 + 0.054 * (i as f32 * 7.).sin();
        p.line_segment(
            [pt(x - 0.03, y), pt(x + 0.03, y)],
            Stroke::new(1.0_f32, tint(255, 207, 147, 155 - i * 5)),
        );
    }
}

pub fn clipped_line(p: &Painter, pos: Pos2, text: &str, size: f32, bold: bool, color: Color32) {
    let mut job = text::LayoutJob::simple_singleline(text.to_owned(), font(size, bold), color);
    job.wrap = text::TextWrapping::truncate_at_width((p.clip_rect().right() - pos.x).max(1.));
    let g = p.layout_job(job);
    p.galley(pos - vec2(0., g.size().y * 0.5), g, color);
}
