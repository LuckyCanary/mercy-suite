//! Paints egui's triangles into an image, to look at the window without a display.

use std::collections::HashMap;

use egui::epaint::{ClippedPrimitive, ImageData, Primitive, Vertex};
use egui::{Color32, ColorImage, Pos2, Rect, TextureId, TexturesDelta};

#[derive(Default)]
pub struct Canvas {
    textures: HashMap<TextureId, ColorImage>,
}

impl Canvas {
    pub fn take(&mut self, delta: &mut TexturesDelta) {
        for (id, change) in
            delta.set.iter().flat_map(|(id, all)| all.iter().map(move |one| (id, one)))
        {
            let ImageData::Color(image) = &change.image;
            let Some([left, top]) = change.pos else {
                self.textures.insert(*id, (**image).clone());
                continue;
            };
            let texture = self.textures.get_mut(id).expect("a texture to change");
            let [width, height] = image.size;
            for row in 0..height {
                let to = (top + row) * texture.size[0] + left;
                texture.pixels[to..to + width]
                    .copy_from_slice(&image.pixels[row * width..(row + 1) * width]);
            }
        }
        delta.clear();
    }

    /// As a binary PPM file.
    pub fn paint(&self, [width, height]: [usize; 2], shapes: &[ClippedPrimitive]) -> Vec<u8> {
        let mut pixels = vec![Color32::BLACK; width * height];
        for ClippedPrimitive { clip_rect, primitive } in shapes {
            let Primitive::Mesh(mesh) = primitive else { continue };
            let texture = &self.textures[&mesh.texture_id];
            for corners in mesh.indices.as_chunks::<3>().0 {
                let corners = [0, 1, 2].map(|corner| mesh.vertices[corners[corner] as usize]);
                fill(&mut pixels, width, height, *clip_rect, texture, corners);
            }
        }
        let mut file = format!("P6\n{width} {height}\n255\n").into_bytes();
        file.extend(pixels.iter().flat_map(|pixel| [pixel.r(), pixel.g(), pixel.b()]));
        file
    }
}

fn fill(
    pixels: &mut [Color32],
    width: usize,
    height: usize,
    clip: Rect,
    texture: &ColorImage,
    corners: [Vertex; 3],
) {
    let [a, b, c] = corners.map(|corner| corner.pos);
    let edge = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let area = edge(a, b, c);
    if area == 0.0 {
        return;
    }
    let bounds = Rect::from_points(&[a, b, c]).intersect(clip);
    let columns =
        bounds.left().max(0.0) as usize..(bounds.right().ceil().max(0.0) as usize).min(width);
    let rows =
        bounds.top().max(0.0) as usize..(bounds.bottom().ceil().max(0.0) as usize).min(height);
    for y in rows {
        for x in columns.clone() {
            let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            let shares = [edge(b, c, p) / area, edge(c, a, p) / area, edge(a, b, p) / area];
            if !clip.contains(p) || shares.iter().any(|share| *share < 0.0) {
                continue;
            }
            let mix = |of: fn(&Vertex) -> f32| -> f32 {
                corners.iter().zip(shares).map(|(corner, share)| of(corner) * share).sum()
            };
            let at = |place: f32, size: usize| ((place * size as f32) as usize).min(size - 1);
            let [across, down] = texture.size;
            let texel =
                texture.pixels[at(mix(|v| v.uv.y), down) * across + at(mix(|v| v.uv.x), across)];
            let tint = [
                mix(|v| f32::from(v.color.r())),
                mix(|v| f32::from(v.color.g())),
                mix(|v| f32::from(v.color.b())),
                mix(|v| f32::from(v.color.a())),
            ];
            let above: [f32; 4] =
                std::array::from_fn(|i| tint[i] * f32::from(texel.to_array()[i]) / 255.0);
            let below = &mut pixels[y * width + x];
            // Colours come multiplied by how opaque they are.
            let blend = |i: usize| {
                let below = f32::from(below.to_array()[i]);
                (above[i] + below * (1.0 - above[3] / 255.0)).round().min(255.0) as u8
            };
            *below = Color32::from_rgb(blend(0), blend(1), blend(2));
        }
    }
}
