use epaint::Vertex;

use crate::raster::{PixelRect, Shape};

/// Sub-pixel steps per pixel, as on GPUs: edges shared by two triangles, or by a triangle and a
/// rectangle, meet without gap or overlap.
const SUBPIXELS: i128 = 256;
const OPAQUE: u32 = 255;
/// How close a texture step must be to one texel per pixel, and a sample to a texel's centre,
/// to copy texels without filtering (glyphs drawn at their own size).
const ONE_TO_ONE_TOLERANCE: f32 = 1e-3;
const TEXEL_CENTRE_TOLERANCE: f32 = 0.02;

pub(crate) struct Texture {
    pub width: usize,
    pub height: usize,
    /// Premultiplied RGBA.
    pub texels: Vec<[u8; 4]>,
    pub nearest: bool,
    pub generation: u64,
}

impl Texture {
    /// `x` and `y` in texels, filtered like the GPU's sampler.
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let texel = |x: i64, y: i64| {
            let x = x.clamp(0, self.width as i64 - 1) as usize;
            let y = y.clamp(0, self.height as i64 - 1) as usize;
            self.texels[y * self.width + x].map(f32::from)
        };
        if self.texels.is_empty() {
            return [0.0; 4];
        }
        if self.nearest {
            return texel(x.floor() as i64, y.floor() as i64);
        }
        let (x, y) = (x - 0.5, y - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (right_part, bottom_part) = (x - left, y - top);
        let (left, top) = (left as i64, top as i64);
        let corners = [
            texel(left, top),
            texel(left + 1, top),
            texel(left, top + 1),
            texel(left + 1, top + 1),
        ];
        std::array::from_fn(|channel| {
            let upper =
                corners[0][channel] + (corners[1][channel] - corners[0][channel]) * right_part;
            let lower =
                corners[2][channel] + (corners[3][channel] - corners[2][channel]) * right_part;
            upper + (lower - upper) * bottom_part
        })
    }
}

fn multiply(first: u32, second: u32) -> u32 {
    (first * second + OPAQUE / 2) / OPAQUE
}

/// `source` is premultiplied RGBA; the target is 0x00RRGGBB.
fn blend(target: &mut u32, source: [u32; 4]) {
    let [red, green, blue, alpha] = source;
    if alpha >= OPAQUE {
        *target = red << 16 | green << 8 | blue;
        return;
    }
    let keep = OPAQUE - alpha;
    let channel = |shift: u32, value: u32| {
        (value + multiply(*target >> shift & 0xFF, keep)).min(OPAQUE) << shift
    };
    *target = channel(16, red) | channel(8, green) | channel(0, blue);
}

fn tint(texel: [u8; 4], color: [u8; 4]) -> [u32; 4] {
    std::array::from_fn(|channel| multiply(u32::from(texel[channel]), u32::from(color[channel])))
}

fn rounded(texel: [f32; 4]) -> [u8; 4] {
    texel.map(|value| value.round() as u8)
}

fn fill(row: &mut [u32], source: [u32; 4]) {
    if source[3] >= OPAQUE {
        row.fill(source[0] << 16 | source[1] << 8 | source[2]);
    } else {
        row.iter_mut().for_each(|pixel| blend(pixel, source));
    }
}

/// The first pixel whose centre lies at or after `edge`, with the edge on the sub-pixel grid
/// the triangles use, so a rectangle and a triangle sharing an edge agree on every pixel.
fn first_pixel_after(edge: f32) -> usize {
    let edge = (f64::from(edge) * SUBPIXELS as f64).round() as i128;
    let half = SUBPIXELS / 2;
    (edge - half + SUBPIXELS - 1).div_euclid(SUBPIXELS).max(0) as usize
}

pub(crate) fn draw_rect(
    pixels: &mut [u32],
    stride: usize,
    shape: &Shape,
    texture: &Texture,
    area: PixelRect,
) {
    let [from, to, _] = &shape.corners;
    let inside = PixelRect {
        left: first_pixel_after(from.pos.x),
        top: first_pixel_after(from.pos.y),
        right: first_pixel_after(to.pos.x),
        bottom: first_pixel_after(to.pos.y),
    };
    let Some(area) = area.intersect(inside) else {
        return;
    };
    let color = from.color.to_array();
    let size = (texture.width as f32, texture.height as f32);
    let step_x = (to.uv.x - from.uv.x) * size.0 / (to.pos.x - from.pos.x);
    let step_y = (to.uv.y - from.uv.y) * size.1 / (to.pos.y - from.pos.y);
    let u = from.uv.x * size.0 + (area.left as f32 + 0.5 - from.pos.x) * step_x;
    let v = from.uv.y * size.1 + (area.top as f32 + 0.5 - from.pos.y) * step_y;
    let rows = area.top..area.bottom;
    if from.uv == to.uv {
        let source = tint(rounded(texture.sample(u, v)), color);
        for y in rows {
            fill(
                &mut pixels[y * stride + area.left..y * stride + area.right],
                source,
            );
        }
        return;
    }
    let on_texel = |value: f32, step: f32| {
        (step - 1.0).abs() < ONE_TO_ONE_TOLERANCE
            && (value.fract() - 0.5).abs() < TEXEL_CENTRE_TOLERANCE
    };
    let columns = area.right - area.left;
    let (first_x, first_y) = (u.max(0.0) as usize, v.max(0.0) as usize);
    let inside_texture =
        first_x + columns <= texture.width && first_y + (area.bottom - area.top) <= texture.height;
    if on_texel(u, step_x) && on_texel(v, step_y) && inside_texture {
        for y in rows {
            let start = (first_y + y - area.top) * texture.width + first_x;
            let row = &mut pixels[y * stride + area.left..y * stride + area.right];
            for (pixel, &texel) in row.iter_mut().zip(&texture.texels[start..start + columns]) {
                if texel != [0; 4] {
                    blend(pixel, tint(texel, color));
                }
            }
        }
        return;
    }
    for y in rows {
        let v = v + (y - area.top) as f32 * step_y;
        for x in area.left..area.right {
            let texel = texture.sample(u + (x - area.left) as f32 * step_x, v);
            blend(&mut pixels[y * stride + x], tint(rounded(texel), color));
        }
    }
}

type Point = (i128, i128);

/// Twice the signed area of the triangle `from`, `to`, `point`.
fn edge(from: Point, to: Point, point: Point) -> i128 {
    (to.0 - from.0) * (point.1 - from.1) - (to.1 - from.1) * (point.0 - from.0)
}

pub(crate) fn draw_triangle(
    pixels: &mut [u32],
    stride: usize,
    shape: &Shape,
    texture: &Texture,
    area: PixelRect,
) {
    let fixed = |value: f32| (f64::from(value) * SUBPIXELS as f64).round() as i128;
    let position = |corner: &Vertex| (fixed(corner.pos.x), fixed(corner.pos.y));
    let mut corners = shape.corners;
    let mut double_area = edge(
        position(&corners[0]),
        position(&corners[1]),
        position(&corners[2]),
    );
    if double_area < 0 {
        corners.swap(1, 2);
        double_area = -double_area;
    }
    if double_area == 0 {
        return;
    }
    let points = corners.each_ref().map(position);
    let edges = [
        (points[1], points[2]),
        (points[2], points[0]),
        (points[0], points[1]),
    ];
    // A centre exactly on an edge belongs to the triangle whose top or left edge it is.
    let bias = edges.map(|((from_x, from_y), (to_x, to_y))| {
        let top_or_left = (from_y == to_y && to_x > from_x) || to_y < from_y;
        i128::from(!top_or_left)
    });
    let start = (
        area.left as i128 * SUBPIXELS + SUBPIXELS / 2,
        area.top as i128 * SUBPIXELS + SUBPIXELS / 2,
    );
    let mut row_weights = edges.map(|(from, to)| edge(from, to, start));
    let along_x = edges.map(|((_, from_y), (_, to_y))| -(to_y - from_y) * SUBPIXELS);
    let along_y = edges.map(|((from_x, _), (to_x, _))| (to_x - from_x) * SUBPIXELS);
    let one_texel = corners[0].uv == corners[1].uv && corners[1].uv == corners[2].uv;
    let one_colour = corners[0].color == corners[1].color && corners[0].color == corners[2].color;
    let size = (texture.width as f32, texture.height as f32);
    let flat = texture.sample(corners[0].uv.x * size.0, corners[0].uv.y * size.1);
    if one_texel && one_colour {
        // Every solid fill: one span per row holds exactly the pixels the test below would take.
        let source = tint(rounded(flat), corners[0].color.to_array());
        let columns = (area.right - area.left) as i128;
        for y in area.top..area.bottom {
            let (mut first, mut end) = (0, columns);
            for index in 0..3 {
                let (weight, slope) = (row_weights[index] - bias[index], along_x[index]);
                if slope > 0 {
                    let steps_to_inside =
                        (-weight).div_euclid(slope) + i128::from((-weight).rem_euclid(slope) != 0);
                    first = first.max(steps_to_inside);
                } else if slope < 0 {
                    end = end.min(weight.div_euclid(-slope) + 1);
                } else if weight < 0 {
                    end = 0;
                }
            }
            if first < end {
                let row = y * stride + area.left;
                fill(
                    &mut pixels[row + first as usize..row + end as usize],
                    source,
                );
            }
            for index in 0..3 {
                row_weights[index] += along_y[index];
            }
        }
        return;
    }
    let scale = 1.0 / double_area as f64;
    let colours = corners
        .each_ref()
        .map(|corner| corner.color.to_array().map(f32::from));
    for y in area.top..area.bottom {
        let mut weights = row_weights;
        for pixel in &mut pixels[y * stride + area.left..y * stride + area.right] {
            if (0..3).all(|index| weights[index] >= bias[index]) {
                let part = weights.map(|weight| (weight as f64 * scale) as f32);
                let texel = if one_texel {
                    flat
                } else {
                    let at = |pick: fn(&Vertex) -> f32| {
                        (0..3)
                            .map(|index| pick(&corners[index]) * part[index])
                            .sum::<f32>()
                    };
                    texture.sample(
                        at(|corner| corner.uv.x) * size.0,
                        at(|corner| corner.uv.y) * size.1,
                    )
                };
                blend(
                    pixel,
                    std::array::from_fn(|channel| {
                        let colour = (0..3)
                            .map(|index| colours[index][channel] * part[index])
                            .sum::<f32>();
                        (colour * texel[channel] / 255.0).round() as u32
                    }),
                );
            }
            for index in 0..3 {
                weights[index] += along_x[index];
            }
        }
        for index in 0..3 {
            row_weights[index] += along_y[index];
        }
    }
}
