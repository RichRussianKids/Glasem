use super::*;
pub fn groups<'a>(rows: impl Iterator<Item = &'a Bubble>) -> Vec<Vec<&'a Bubble>> {
    let mut groups: Vec<Vec<&Bubble>> = vec![];
    for m in rows {
        if m.album.is_some()
            && m.photo
            && m.filename.is_none()
            && let Some(last) = groups.last_mut()
            && last.len() < 10
            && last[0].album == m.album
            && last[0].photo
            && last[0].filename.is_none()
            && last[0].own == m.own
        {
            last.push(m);
        } else {
            groups.push(vec![m]);
        }
    }
    groups
}
fn cells(n: usize, w: f32) -> Vec<Rect> {
    let mut result = vec![];
    let mut left = n;
    while left > 0 {
        let cols = if n == 3 && left == 3 {
            1
        } else if left == 4 || left == 2 {
            2
        } else {
            left.min(3)
        };
        let h = if cols == 1 {
            w * 0.68
        } else if n == 3 {
            w * 0.28
        } else {
            w / cols as f32 * 0.87
        };
        let y = result.last().map_or(0., |r: &Rect| r.bottom() + 3.);
        let width = (w + 3.) / cols as f32;
        for i in 0..cols {
            result.push(Rect::from_min_size(
                pos2(i as f32 * width, y),
                vec2(width - 3., h),
            ));
        }
        left -= cols;
    }
    result
}
pub fn tile(ui: &mut Ui, r: Rect, img: Option<&TextureHandle>, radius: CornerRadius) {
    if let Some(img) = img {
        let s = img.size_vec2();
        let a = r.aspect_ratio() / (s.x / s.y);
        let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(a.min(1.), (1. / a).min(1.)));
        Image::new(img).uv(uv).corner_radius(radius).paint_at(ui, r);
    } else {
        ui.painter().rect_filled(r, radius, white(17));
        glyph(ui.painter(), r.center(), "photo", DIM);
    }
}
pub fn album(
    ui: &mut Ui,
    w: f32,
    items: &[&Bubble],
    mut lookup: impl FnMut(i32, bool) -> Option<TextureHandle>,
) -> Option<i32> {
    let cells = cells(items.len(), w.min(390.));
    let (r, _) = ui.allocate_exact_size(vec2(w.min(390.), cells.last()?.bottom()), Sense::hover());
    let mut over = None;
    for (m, cell) in items.iter().zip(cells) {
        let c = cell.translate(r.min.to_vec2());
        let img = lookup(m.id, ui.is_rect_visible(c));
        let l = c.left() <= r.left() + 1.;
        let t = c.top() <= r.top() + 1.;
        let b = c.bottom() >= r.bottom() - 1.;
        let right = c.right() >= r.right() - 1.;
        tile(
            ui,
            c,
            img.as_ref(),
            CornerRadius {
                nw: 11 * u8::from(l && t),
                ne: 11 * u8::from(right && t),
                sw: 11 * u8::from(l && b),
                se: 11 * u8::from(right && b),
            },
        );
        if ui.rect_contains_pointer(c) {
            over = Some(m.id);
            ui.ctx().set_cursor_icon(CursorIcon::ZoomIn);
        }
    }
    over
}
pub fn file(
    ui: &mut Ui,
    m: &Bubble,
    width: f32,
    mut lookup: impl FnMut(i32, bool) -> Option<TextureHandle>,
) -> (bool, bool) {
    let (r, _) = ui.allocate_exact_size(vec2(width.min(333.), 72.), Sense::hover());
    let image = if m.photo {
        lookup(m.id, ui.is_rect_visible(r))
    } else {
        None
    };
    let thumb = Rect::from_min_size(r.min + vec2(0., 3.), Vec2::splat(66.));
    if m.photo {
        tile(ui, thumb, image.as_ref(), CornerRadius::same(10));
    } else {
        ui.painter()
            .circle_filled(thumb.center(), 25., Color32::from_rgb(63, 151, 213));
        glyph(ui.painter(), thumb.center(), "download", INK);
    }
    let p = ui.painter_at(r);
    let at = r.min + vec2(77., 0.);
    let name = m
        .filename
        .as_deref()
        .unwrap_or(crate::lang::t("File", "Файл"));
    let mut job = text::LayoutJob::simple_singleline(name.into(), font(15., true), INK);
    job.wrap = epaint::text::TextWrapping::truncate_at_width((r.width() - 82.).max(40.));
    let g = ui.fonts_mut(|f| f.layout_job(job));
    p.galley(at + vec2(0., 4.), g, INK);
    label(
        &p,
        at + vec2(0., 34.),
        Align2::LEFT_CENTER,
        m.bytes.map(gallery::filesize).unwrap_or_default(),
        13.,
        false,
        DIM,
    );
    label(
        &p,
        at + vec2(0., 56.),
        Align2::LEFT_CENTER,
        crate::lang::t("Save as…", "Сохранить как…"),
        13.,
        true,
        MINT,
    );
    let hit = ui.rect_contains_pointer(r);
    let photo = m.photo && ui.rect_contains_pointer(thumb);
    if hit {
        ui.ctx().set_cursor_icon(if photo {
            CursorIcon::ZoomIn
        } else {
            CursorIcon::PointingHand
        });
    }
    (photo, hit && !photo)
}
#[test]
fn album_layout() {
    for n in 2..=10 {
        let rects = cells(n, 336.);
        assert_eq!(rects.len(), n);
        for (i, r) in rects.iter().enumerate() {
            assert!(r.right() <= 336.1 && rects[..i].iter().all(|other| !r.intersects(*other)));
        }
    }
    assert_eq!(cells(3, 336.)[0].width(), 336.);
}
#[test]
fn separates_documents_and_unrelated_photos() {
    let photo = |album| Bubble {
        album,
        photo: true,
        ..Default::default()
    };
    let rows = [
        photo(Some(5)),
        photo(Some(5)),
        Bubble {
            filename: Some("a.png".into()),
            ..photo(Some(5))
        },
        photo(Some(5)),
        photo(Some(6)),
        photo(None),
        photo(None),
    ];
    assert_eq!(
        groups(rows.iter()).iter().map(Vec::len).collect::<Vec<_>>(),
        [2, 1, 1, 1, 1, 1]
    );
}
