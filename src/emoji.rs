use eframe::egui::*;
use std::{collections::HashMap, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;

fn key(g: &str) -> String {
    g.chars()
        .filter(|&c| c != '\u{fe0f}')
        .map(|c| format!("{:04x}", c as u32))
        .collect::<Vec<_>>()
        .join("-")
}
fn candidate(c: char) -> bool {
    matches!(c as u32,0x1f000..=0x1faff|0x2300..=0x27ff|0x2194..=0x21ff|0x2b00..=0x2bff|0x20e3|0xfe0f|0x3030|0x3297|0x3299)
}
#[derive(Default)]
pub struct Emoji {
    pub apple: crate::apple::Source,
    cache: HashMap<String, Option<TextureHandle>>,
}
impl Emoji {
    fn fetch(&mut self, ctx: &Context, g: &str) -> Option<TextureId> {
        if let Some(texture) = self.cache.get(g) {
            return texture.as_ref().map(TextureHandle::id);
        }
        let key = key(g);
        let image = self.apple.sheet.as_ref()?.texture(ctx, &key);
        let id = image.as_ref().map(TextureHandle::id);
        self.cache.insert(g.to_owned(), image);
        id
    }
    // Substitute the rendered glyph quads only. The underlying text and cursor offsets stay intact.
    pub fn paint(&mut self, ctx: &Context) {
        if self.apple.tick(ctx) {
            self.cache.clear();
        }
        if self.cache.len() > 768 {
            self.cache.clear();
        }
        let mut layers = ctx.memory(|m| m.layer_ids().collect::<Vec<_>>());
        if !layers.contains(&LayerId::background()) {
            layers.push(LayerId::background());
        }
        let mut text = Vec::new();
        ctx.graphics(|graphics| {
            for layer in layers {
                if let Some(list) = graphics.get(layer) {
                    for (i, s) in list.all_entries().enumerate() {
                        if let Shape::Text(t) = &s.shape
                            && s.clip_rect.intersects(t.visual_bounding_rect())
                            && t.galley.text().chars().any(candidate)
                        {
                            text.push((layer, layers::ShapeIdx(i), s.clip_rect, t.clone()));
                        }
                    }
                }
            }
        });
        for (layer, index, clip, mut t) in text {
            let mut icons = Vec::new();
            let galley = Arc::make_mut(&mut t.galley);
            for row in &mut galley.rows {
                let string: String = row.glyphs.iter().map(|g| g.chr).collect();
                let mut start = 0;
                for cluster in string.graphemes(true) {
                    let end = start + cluster.chars().count();
                    let range = start..end;
                    start = end;
                    if !cluster.chars().any(candidate) || cluster.len() > 96 {
                        continue;
                    }
                    let Some(texture) = self.fetch(ctx, cluster) else {
                        continue;
                    };
                    let glyphs = &row.glyphs[range.clone()];
                    let first = glyphs[0].logical_rect();
                    let last = glyphs.last().unwrap().logical_rect();
                    let area = first
                        .union(last)
                        .translate(t.pos.to_vec2() + row.pos.to_vec2());
                    let size = area.height().min(area.width() + 1.).max(4.);
                    let rect = Rect::from_center_size(area.center(), Vec2::splat(size));
                    let row = Arc::make_mut(&mut row.row);
                    for g in &row.glyphs[range] {
                        if !g.uv_rect.is_nothing() {
                            let i = g.first_vertex as usize;
                            if let Some(quad) = row.visuals.mesh.vertices.get_mut(i..i + 4) {
                                for v in quad {
                                    v.color = Color32::TRANSPARENT;
                                }
                            }
                        }
                    }
                    icons.push(Shape::image(
                        texture,
                        rect,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    ));
                }
            }
            if !icons.is_empty() {
                icons.insert(0, Shape::Text(t));
                ctx.graphics_mut(|graphics| {
                    graphics.entry(layer).set(index, clip, Shape::Vec(icons))
                });
            }
        }
    }
}
#[test]
fn sprite_keys() {
    assert_eq!(key("❤️"), "2764");
    assert_eq!(key("👩‍💻"), "1f469-200d-1f4bb");
    assert_eq!(key("👍🏽"), "1f44d-1f3fd");
}
