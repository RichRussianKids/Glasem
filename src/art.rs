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
    ] {
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
        }
    }
    let mut regular = fonts.families[&FontFamily::Proportional].clone();
    for name in ["emoji", "symbols"] {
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
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles.insert(TextStyle::Button, font(14., true));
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
    if on || response.hovered() {
        p.rect_filled(r, 11, white(24));
    }
    let col = if on { MINT } else { INK };
    let stroke = Stroke::new(1.7_f32, col);
    let line = |x, y, u, v| {
        p.line_segment([c + vec2(x, y), c + vec2(u, v)], stroke);
    };
    match kind {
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
        "search" => {
            p.circle_stroke(c - vec2(1.5, 1.5), 6., stroke);
            line(3., 3., 8., 8.);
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
        _ => {}
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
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
