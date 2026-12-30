use crate::{DIM, MINT};
use eframe::egui::*;
pub fn row(ui: &mut Ui, kind: &str, name: &str) -> Response {
    let response = ui.add(
        Button::new(format!("         {name}"))
            .frame_when_inactive(false)
            .corner_radius(10)
            .min_size(vec2(ui.available_width(), 34.)),
    );
    draw(&response, kind);
    response
}
pub fn sub(ui: &mut Ui, kind: &str, name: &str, content: impl FnOnce(&mut Ui)) {
    let response = ui.menu_button(format!("         {name}"), content).response;
    draw(&response, kind);
}
fn draw(response: &Response, kind: &str) {
    let p = response
        .ctx
        .layer_painter(response.layer_id)
        .with_clip_rect(response.rect);
    let center = response.rect.left_center() + vec2(18., 0.);
    let col = if response.hovered() { MINT } else { DIM };
    if matches!(
        kind,
        "clock"
            | "search"
            | "link"
            | "device"
            | "bell"
            | "muted"
            | "read"
            | "clear"
            | "leave"
            | "archive"
            | "user"
            | "phone"
            | "photo"
            | "file"
            | "folder"
            | "settings"
            | "ghost"
            | "more"
    ) {
        crate::art::glyph(&p, center, kind, col);
        return;
    }
    let stroke = Stroke::new(1.55_f32, col);
    let point = |x: f32, y: f32| center + vec2(x, y);
    let path = |points: &[(f32, f32)]| {
        p.line(points.iter().map(|&(x, y)| point(x, y)).collect(), stroke);
    };
    let box_at = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_min_size(point(x, y), vec2(w, h)),
            2,
            stroke,
            StrokeKind::Middle,
        );
    };
    match kind {
        "reply" => {
            path(&[(-2., -7.), (-8., -1.), (-2., 5.)]);
            path(&[(-8., -1.), (2., -1.), (5., 0.), (7., 3.), (7., 7.)]);
        }
        "send" => {
            path(&[(2., -7.), (8., -1.), (2., 5.)]);
            path(&[(8., -1.), (-2., -1.), (-5., 0.), (-7., 3.), (-7., 7.)]);
        }
        "copy" => {
            box_at(-3., -3., 10., 11.);
            path(&[(-6., 4.), (-8., 4.), (-8., -8.), (3., -8.), (3., -6.)]);
        }
        "save" => path(&[
            (-6., 8.),
            (-6., -8.),
            (6., -8.),
            (6., 8.),
            (0., 4.),
            (-6., 8.),
        ]),
        "pin" => {
            path(&[
                (-4., -7.),
                (4., -7.),
                (4., -1.),
                (7., 3.),
                (-7., 3.),
                (-4., -1.),
                (-4., -7.),
            ]);
            path(&[(0., 3.), (0., 8.)]);
        }
        "hide" => {
            p.circle_stroke(center, 7., stroke);
            path(&[(-5., 5.), (5., -5.)]);
        }
        "edit" => path(&[
            (-7., 7.),
            (-6., 3.),
            (4., -7.),
            (7., -4.),
            (-3., 6.),
            (-7., 7.),
        ]),
        "id" => {
            for x in [-3., 3.] {
                path(&[(x + 1., -7.), (x - 1., 7.)]);
                path(&[(-7., x), (7., x)]);
            }
        }
        "lang" => {
            p.circle_stroke(center, 8., stroke);
            path(&[(-8., 0.), (8., 0.)]);
            path(&[
                (0., -8.),
                (3., -4.),
                (3., 4.),
                (0., 8.),
                (-3., 4.),
                (-3., -4.),
                (0., -8.),
            ]);
        }
        _ => {
            p.circle_stroke(center, 8., stroke);
            path(&[(0., -5.), (0., 0.), (4., 2.)]);
        }
    }
}
