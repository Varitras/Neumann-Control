use std::collections::HashMap;

use epaint::textures::{TextureFilter, TexturesDelta};
use epaint::{ClippedPrimitive, ImageData, Mesh, Primitive, TextureId, Vertex};

use crate::draw::{draw_rect, draw_triangle, Texture};

/// A tile is drawn again only when the shapes that touch it changed. 16 rows is about one line of
/// text, so a moving meter or a typed character redraws a handful of tiles.
const TILE_WIDTH: usize = 64;
const TILE_HEIGHT: usize = 16;
const HASH_FACTOR: u64 = 0x9E37_79B9_7F4A_7C15;
/// How far back a changed row looks for the rectangle of the row above to extend.
const MERGE_LOOKBACK: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PixelRect {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

impl PixelRect {
    pub(crate) fn intersect(self, other: Self) -> Option<Self> {
        let rect = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
    }
}

/// One axis-aligned rectangle of one colour (every glyph and most fills), or one triangle.
#[derive(Clone, Copy)]
pub(crate) struct Shape {
    /// A rectangle keeps its top-left and bottom-right corner in the first two places.
    /// Positions are in pixels.
    pub corners: [Vertex; 3],
    pub is_rect: bool,
    pub texture: TextureId,
    pub bounds: PixelRect,
}

/// The textures egui uploads, shared by every window, as on the GPU.
#[derive(Default)]
pub struct Textures {
    textures: HashMap<TextureId, Texture>,
}

impl Textures {
    pub fn update(&mut self, delta: &TexturesDelta) {
        for (id, deltas) in &delta.set {
            for delta in deltas {
                let ImageData::Color(image) = &delta.image;
                let [width, height] = image.resolution();
                let texels = image.pixels().iter().map(|color| color.to_array());
                let Some([left, top]) = delta.pos else {
                    let generation = self.textures.get(id).map_or(0, |old| old.generation) + 1;
                    let texture = Texture {
                        width,
                        height,
                        texels: texels.collect(),
                        nearest: delta.options.magnification == TextureFilter::Nearest,
                        generation,
                    };
                    self.textures.insert(*id, texture);
                    continue;
                };
                let Some(texture) = self.textures.get_mut(id) else {
                    continue;
                };
                // New glyphs fill a free part of the font atlas, so what is drawn stays right.
                // Any other texture changes under shapes already drawn.
                if *id != TextureId::default() {
                    texture.generation += 1;
                }
                let texels: Vec<_> = texels.collect();
                for (row, source) in texels.chunks_exact(width.max(1)).enumerate() {
                    let start = (top + row) * texture.width + left;
                    texture.texels[start..start + source.len()].copy_from_slice(source);
                }
            }
        }
    }

    pub fn free(&mut self, delta: &TexturesDelta) {
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    fn get(&self, id: &TextureId) -> Option<&Texture> {
        self.textures.get(id)
    }
}

/// The picture of one window, kept between frames.
#[derive(Default)]
pub struct Raster {
    width: usize,
    height: usize,
    /// 0x00RRGGBB, the layout of a 32-bit Windows bitmap.
    pixels: Vec<u32>,
    hashes: Vec<u64>,
    previous_hashes: Vec<u64>,
    bins: Vec<Vec<u32>>,
    shapes: Vec<Shape>,
}

impl Raster {
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    pub fn whole(&self) -> PixelRect {
        PixelRect {
            left: 0,
            top: 0,
            right: self.width,
            bottom: self.height,
        }
    }

    /// The next frame is drawn in full.
    pub fn forget_picture(&mut self) {
        self.previous_hashes.clear();
    }

    /// Draws the frame and returns the parts of the picture that changed.
    pub fn paint(
        &mut self,
        textures: &Textures,
        width: usize,
        height: usize,
        pixels_per_point: f32,
        clear: [u8; 3],
        primitives: &[ClippedPrimitive],
    ) -> Vec<PixelRect> {
        if (width, height) != (self.width, self.height) {
            (self.width, self.height) = (width, height);
            self.pixels.clear();
            self.pixels.resize(width * height, 0);
            self.previous_hashes.clear();
        }
        self.shapes.clear();
        for primitive in primitives {
            if let Primitive::Mesh(mesh) = &primitive.primitive {
                self.collect(
                    mesh,
                    primitive.clip_rect * pixels_per_point,
                    pixels_per_point,
                );
            }
        }
        let columns = width.div_ceil(TILE_WIDTH);
        let rows = height.div_ceil(TILE_HEIGHT);
        self.bin_shapes(textures, columns * rows, columns, clear);
        let clear = u32::from_be_bytes([0, clear[0], clear[1], clear[2]]);
        let mut changed = Vec::new();
        for row in 0..rows {
            let mut run: Option<PixelRect> = None;
            for column in 0..columns {
                let tile = row * columns + column;
                if self.previous_hashes.get(tile) == Some(&self.hashes[tile]) {
                    changed.extend(run.take());
                    continue;
                }
                let area = PixelRect {
                    left: column * TILE_WIDTH,
                    top: row * TILE_HEIGHT,
                    right: ((column + 1) * TILE_WIDTH).min(width),
                    bottom: ((row + 1) * TILE_HEIGHT).min(height),
                };
                self.draw_tile(textures, tile, area, clear);
                run = Some(run.map_or(area, |run| PixelRect {
                    right: area.right,
                    ..run
                }));
            }
            changed.extend(run);
        }
        std::mem::swap(&mut self.hashes, &mut self.previous_hashes);
        merge_rows(changed)
    }

    fn bin_shapes(&mut self, textures: &Textures, tiles: usize, columns: usize, clear: [u8; 3]) {
        self.bins.resize_with(tiles, Vec::new);
        self.bins.iter_mut().for_each(Vec::clear);
        self.hashes.clear();
        let clear_hash = u64::from(u32::from_le_bytes([clear[0], clear[1], clear[2], 1]));
        self.hashes.resize(tiles, clear_hash);
        for (index, shape) in self.shapes.iter().enumerate() {
            let generation = textures
                .get(&shape.texture)
                .map_or(0, |texture| texture.generation);
            let hash = hash_of(shape, generation);
            let bounds = shape.bounds;
            for row in bounds.top / TILE_HEIGHT..=(bounds.bottom - 1) / TILE_HEIGHT {
                for column in bounds.left / TILE_WIDTH..=(bounds.right - 1) / TILE_WIDTH {
                    let tile = row * columns + column;
                    self.hashes[tile] = mix(self.hashes[tile], hash);
                    self.bins[tile].push(index as u32);
                }
            }
        }
    }

    fn draw_tile(&mut self, textures: &Textures, tile: usize, area: PixelRect, clear: u32) {
        let width = self.width;
        for y in area.top..area.bottom {
            self.pixels[y * width + area.left..y * width + area.right].fill(clear);
        }
        for &index in &self.bins[tile] {
            let shape = &self.shapes[index as usize];
            let Some(texture) = textures.get(&shape.texture) else {
                continue;
            };
            let Some(area) = shape.bounds.intersect(area) else {
                continue;
            };
            if shape.is_rect {
                draw_rect(&mut self.pixels, width, shape, texture, area);
            } else {
                draw_triangle(&mut self.pixels, width, shape, texture, area);
            }
        }
    }

    fn collect(&mut self, mesh: &Mesh, clip: epaint::emath::Rect, pixels_per_point: f32) {
        let pixel = |value: f32, limit: usize| (value.round().max(0.0) as usize).min(limit);
        let clip = PixelRect {
            left: pixel(clip.min.x, self.width),
            top: pixel(clip.min.y, self.height),
            right: pixel(clip.max.x, self.width),
            bottom: pixel(clip.max.y, self.height),
        };
        let vertex = |index: u32| {
            let mut vertex = mesh.vertices[index as usize];
            vertex.pos.x *= pixels_per_point;
            vertex.pos.y *= pixels_per_point;
            vertex
        };
        let mut rest = mesh.indices.as_slice();
        while let [first, second, third, ..] = *rest {
            let corners = [vertex(first), vertex(second), vertex(third)];
            // egui writes a rectangle as two triangles: 0 1 2 and 2 1 3.
            let opposite = match *rest {
                [_, _, _, fourth, fifth, sixth, ..] if (fourth, fifth) == (third, second) => {
                    Some(vertex(sixth))
                }
                _ => None,
            };
            let rect_corner = opposite.filter(|last| is_plain_rect(&corners, last));
            rest = &rest[if rect_corner.is_some() { 6 } else { 3 }..];
            let is_rect = rect_corner.is_some();
            let corners = rect_corner.map_or(corners, |last| [corners[0], last, last]);
            let (mut low, mut high) = (corners[0].pos, corners[0].pos);
            for corner in &corners[1..] {
                low = low.min(corner.pos);
                high = high.max(corner.pos);
            }
            let touched = PixelRect {
                left: low.x.floor().max(0.0) as usize,
                top: low.y.floor().max(0.0) as usize,
                right: high.x.ceil().max(0.0) as usize,
                bottom: high.y.ceil().max(0.0) as usize,
            };
            if let Some(bounds) = touched.intersect(clip) {
                self.shapes.push(Shape {
                    corners,
                    is_rect,
                    texture: mesh.texture_id,
                    bounds,
                });
            }
        }
    }
}

fn is_plain_rect([top_left, top_right, bottom_left]: &[Vertex; 3], bottom_right: &Vertex) -> bool {
    let positions_line_up = top_left.pos.y == top_right.pos.y
        && top_left.pos.x == bottom_left.pos.x
        && top_right.pos.x == bottom_right.pos.x
        && bottom_left.pos.y == bottom_right.pos.y
        && top_left.pos.x <= bottom_right.pos.x
        && top_left.pos.y <= bottom_right.pos.y;
    let texture_lines_up = top_left.uv.y == top_right.uv.y
        && top_left.uv.x == bottom_left.uv.x
        && top_right.uv.x == bottom_right.uv.x
        && bottom_left.uv.y == bottom_right.uv.y;
    let one_colour = [top_right, bottom_left, bottom_right]
        .iter()
        .all(|corner| corner.color == top_left.color);
    positions_line_up && texture_lines_up && one_colour
}

fn mix(hash: u64, value: u64) -> u64 {
    (hash.rotate_left(5) ^ value).wrapping_mul(HASH_FACTOR)
}

fn hash_of(shape: &Shape, generation: u64) -> u64 {
    let texture = match shape.texture {
        TextureId::Managed(id) => id,
        TextureId::User(id) => !id,
    };
    let bounds = &shape.bounds;
    let mut hash = mix(mix(generation, texture), u64::from(shape.is_rect));
    hash = mix(hash, (bounds.left as u64) << 32 | bounds.top as u64);
    hash = mix(hash, (bounds.right as u64) << 32 | bounds.bottom as u64);
    for corner in &shape.corners {
        let position = u64::from(corner.pos.x.to_bits()) << 32 | u64::from(corner.pos.y.to_bits());
        let texture_position =
            u64::from(corner.uv.x.to_bits()) << 32 | u64::from(corner.uv.y.to_bits());
        hash = mix(hash, position);
        hash = mix(hash, texture_position);
        hash = mix(hash, u64::from(u32::from_le_bytes(corner.color.to_array())));
    }
    hash
}

/// Equal runs of neighbouring tile rows become one rectangle: fewer calls to the window system.
fn merge_rows(runs: Vec<PixelRect>) -> Vec<PixelRect> {
    let mut merged: Vec<PixelRect> = Vec::new();
    for run in runs {
        let above = merged.iter_mut().rev().take(MERGE_LOOKBACK).find(|rect| {
            rect.bottom == run.top && rect.left == run.left && rect.right == run.right
        });
        match above {
            Some(above) => above.bottom = run.bottom,
            None => merged.push(run),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use epaint::emath::{pos2, vec2, Rect};
    use epaint::textures::TextureOptions;
    use epaint::{Color32, ColorImage, ImageDelta};

    use super::*;

    const WIDTH: usize = 300;
    const HEIGHT: usize = 200;
    const CLEAR: [u8; 3] = [20, 20, 20];
    const FONT: TextureId = TextureId::Managed(0);
    const PICTURE: TextureId = TextureId::User(1);
    const FONT_SIZE: usize = 32;

    /// A fixed-seed generator: the same scenes in every run.
    struct Numbers(u64);

    impl Numbers {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }

        fn below(&mut self, limit: u64) -> u64 {
            self.next() % limit
        }

        fn coordinate(&mut self, limit: usize) -> f32 {
            self.below(limit as u64 * 4) as f32 / 4.0 + self.below(7) as f32 / 9.0
        }

        fn colour(&mut self) -> Color32 {
            let alpha = [255, 255, 128, 40][self.below(4) as usize];
            Color32::from_rgba_unmultiplied(
                self.below(256) as u8,
                self.below(256) as u8,
                self.below(256) as u8,
                alpha,
            )
        }
    }

    fn textures() -> TexturesDelta {
        let mut delta = TexturesDelta::default();
        let font: Vec<Color32> = (0..FONT_SIZE * FONT_SIZE)
            .map(|index| match index {
                // Solid fills sample the font texture at `WHITE_UV`, as in egui's atlas.
                0 => Color32::WHITE,
                _ => Color32::from_white_alpha((index * 37 % 256) as u8),
            })
            .collect();
        delta.set.entry(FONT).or_default().push(ImageDelta::full(
            ColorImage::new([FONT_SIZE, FONT_SIZE], font),
            TextureOptions::LINEAR,
        ));
        delta.set.entry(PICTURE).or_default().push(ImageDelta::full(
            ColorImage::filled([4, 4], Color32::from_rgb(200, 30, 30)),
            TextureOptions::NEAREST,
        ));
        delta
    }

    fn primitive(clip: Rect, mesh: Mesh) -> ClippedPrimitive {
        ClippedPrimitive {
            clip_rect: clip,
            primitive: Primitive::Mesh(mesh),
        }
    }

    fn whole_window() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(WIDTH as f32, HEIGHT as f32))
    }

    fn triangle(mesh: &mut Mesh, corners: [(f32, f32); 3], colours: [Color32; 3]) {
        let start = mesh.vertices.len() as u32;
        for ((x, y), color) in corners.into_iter().zip(colours) {
            mesh.vertices.push(Vertex {
                pos: pos2(x, y),
                uv: epaint::WHITE_UV,
                color,
            });
        }
        mesh.indices.extend([start, start + 1, start + 2]);
    }

    fn scene(numbers: &mut Numbers, shapes: usize) -> Vec<ClippedPrimitive> {
        let mut primitives = Vec::new();
        for _ in 0..shapes {
            let clip = if numbers.below(4) == 0 {
                Rect::from_min_size(
                    pos2(numbers.coordinate(WIDTH), numbers.coordinate(HEIGHT)),
                    vec2(numbers.coordinate(WIDTH), numbers.coordinate(HEIGHT)),
                )
            } else {
                whole_window()
            };
            let texture = if numbers.below(5) == 0 { PICTURE } else { FONT };
            let mut mesh = Mesh::with_texture(texture);
            let left = numbers.coordinate(WIDTH);
            let top = numbers.coordinate(HEIGHT);
            let rect = Rect::from_min_size(
                pos2(left, top),
                vec2(1.0 + numbers.coordinate(60), 1.0 + numbers.coordinate(30)),
            );
            match numbers.below(3) {
                0 => {
                    let white = Rect::from_min_max(epaint::WHITE_UV, epaint::WHITE_UV);
                    mesh.add_rect_with_uv(rect, white, numbers.colour());
                }
                1 => {
                    let texels = Rect::from_min_size(
                        pos2(
                            numbers.below(16) as f32 / 32.0,
                            numbers.below(16) as f32 / 32.0,
                        ),
                        vec2(0.25, 0.25),
                    );
                    mesh.add_rect_with_uv(rect, texels, numbers.colour());
                }
                _ => {
                    let mut corner = || (numbers.coordinate(WIDTH), numbers.coordinate(HEIGHT));
                    let corners = [corner(), corner(), corner()];
                    let colours = [numbers.colour(), numbers.colour(), numbers.colour()];
                    triangle(&mut mesh, corners, colours);
                }
            }
            primitives.push(primitive(clip, mesh));
        }
        primitives
    }

    /// Applies `delta` and marks it handled, as epaint asks of every delta.
    fn apply(textures: &mut Textures, mut delta: TexturesDelta) {
        textures.update(&delta);
        delta.clear();
    }

    fn loaded_textures() -> Textures {
        let mut loaded = Textures::default();
        apply(&mut loaded, textures());
        loaded
    }

    fn painted_alone(primitives: &[ClippedPrimitive]) -> Vec<u32> {
        let mut raster = Raster::default();
        raster.paint(&loaded_textures(), WIDTH, HEIGHT, 1.0, CLEAR, primitives);
        raster.pixels
    }

    #[test]
    fn drawing_only_changed_tiles_gives_the_picture_of_a_full_redraw() {
        let mut numbers = Numbers(7);
        let (textures, mut raster) = (loaded_textures(), Raster::default());
        let mut primitives = scene(&mut numbers, 40);
        for frame in 0..150 {
            // Most frames change a few shapes, as moving meters and typing do.
            for _ in 0..numbers.below(4) {
                let index = numbers.below(primitives.len() as u64) as usize;
                primitives[index] = scene(&mut numbers, 1).remove(0);
            }
            // A new colour in the same place, as a selected or highlighted cell.
            if numbers.below(3) == 0 {
                let index = numbers.below(primitives.len() as u64) as usize;
                if let Primitive::Mesh(mesh) = &mut primitives[index].primitive {
                    let colour = numbers.colour();
                    mesh.vertices
                        .iter_mut()
                        .for_each(|vertex| vertex.color = colour);
                }
            }
            if numbers.below(10) == 0 {
                let other = numbers.below(primitives.len() as u64) as usize;
                primitives.swap(0, other);
            }
            raster.paint(&textures, WIDTH, HEIGHT, 1.0, CLEAR, &primitives);
            assert!(raster.pixels == painted_alone(&primitives), "frame {frame}");
        }
    }

    #[test]
    fn an_unchanged_frame_sends_nothing_and_a_new_glyph_only_its_tiles() {
        let mut numbers = Numbers(3);
        let (textures, mut raster) = (loaded_textures(), Raster::default());
        let mut primitives = scene(&mut numbers, 30);
        assert_eq!(
            raster.paint(&textures, WIDTH, HEIGHT, 1.0, CLEAR, &primitives),
            [raster.whole()]
        );
        assert!(raster
            .paint(&textures, WIDTH, HEIGHT, 1.0, CLEAR, &primitives)
            .is_empty());

        let mut glyph = Mesh::with_texture(FONT);
        let cell = Rect::from_min_size(pos2(70.0, 20.0), vec2(8.0, 16.0));
        glyph.add_rect_with_uv(
            cell,
            Rect::from_min_size(pos2(0.0, 0.0), vec2(0.25, 0.5)),
            Color32::WHITE,
        );
        primitives.push(primitive(whole_window(), glyph));
        let changed = raster.paint(&textures, WIDTH, HEIGHT, 1.0, CLEAR, &primitives);
        let tile = PixelRect {
            left: 64,
            top: 16,
            right: 128,
            bottom: 48,
        };
        assert_eq!(changed, [tile]);
    }

    fn uniform_coverage(primitives: &[ClippedPrimitive], inside: PixelRect) -> Vec<u32> {
        let pixels = painted_alone(primitives);
        let mut values: Vec<u32> = (inside.top..inside.bottom)
            .flat_map(|y| (inside.left..inside.right).map(move |x| (x, y)))
            .map(|(x, y)| pixels[y * WIDTH + x])
            .collect();
        values.sort_unstable();
        values.dedup();
        values
    }

    const HALF_RED: Color32 = Color32::from_rgba_premultiplied(128, 0, 0, 128);

    #[test]
    fn triangles_sharing_an_edge_draw_each_pixel_once() {
        // Corners off the pixel grid: a gap shows as background, an overlap as a darker red.
        let (left, top, right, bottom) = (10.37, 5.61, 120.73, 90.29);
        let mut mesh = Mesh::default();
        triangle(
            &mut mesh,
            [(left, top), (right, top), (left, bottom)],
            [HALF_RED; 3],
        );
        triangle(
            &mut mesh,
            [(right, top), (right, bottom), (left, bottom)],
            [HALF_RED; 3],
        );
        let inside = PixelRect {
            left: 11,
            top: 6,
            right: 120,
            bottom: 90,
        };
        assert_eq!(
            uniform_coverage(&[primitive(whole_window(), mesh)], inside).len(),
            1
        );
    }

    #[test]
    fn an_edge_through_pixel_centres_gives_each_pixel_to_one_triangle() {
        // The diagonal runs through the centres of (10, 5), (11, 6) and so on.
        let (left, top, right, bottom) = (10.5, 5.5, 100.5, 95.5);
        let mut mesh = Mesh::default();
        triangle(
            &mut mesh,
            [(left, top), (right, top), (right, bottom)],
            [HALF_RED; 3],
        );
        triangle(
            &mut mesh,
            [(left, top), (right, bottom), (left, bottom)],
            [HALF_RED; 3],
        );
        let inside = PixelRect {
            left: 11,
            top: 6,
            right: 100,
            bottom: 95,
        };
        assert_eq!(
            uniform_coverage(&[primitive(whole_window(), mesh)], inside).len(),
            1
        );
    }

    #[test]
    fn a_rectangle_next_to_a_triangle_leaves_no_seam() {
        // The shared edge lies a hair right of a pixel centre and off the sub-pixel grid.
        let edge = 40.5 + 1.0 / 600.0;
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(
            Rect::from_min_max(pos2(10.0, 10.0), pos2(edge, 60.0)),
            HALF_RED,
        );
        triangle(
            &mut mesh,
            [(edge, 10.0), (90.0, 10.0), (edge, 60.0)],
            [HALF_RED; 3],
        );
        triangle(
            &mut mesh,
            [(90.0, 10.0), (90.0, 60.0), (edge, 60.0)],
            [HALF_RED; 3],
        );
        let inside = PixelRect {
            left: 10,
            top: 10,
            right: 90,
            bottom: 60,
        };
        assert_eq!(
            uniform_coverage(&[primitive(whole_window(), mesh)], inside).len(),
            1
        );
    }

    #[test]
    fn a_shape_far_larger_than_the_window_is_still_drawn() {
        let reach = 1.0e7;
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(
            Rect::from_min_max(pos2(-reach, -reach), pos2(reach, reach)),
            Color32::RED,
        );
        let mut fan = Mesh::default();
        triangle(
            &mut fan,
            [(-reach, -reach), (reach, -reach), (-reach, 3.0 * reach)],
            [Color32::BLUE; 3],
        );
        let pixels = painted_alone(&[
            primitive(whole_window(), mesh),
            primitive(whole_window(), fan),
        ]);
        assert!(
            pixels.iter().all(|&pixel| pixel == 0x0000_00FF),
            "{:x}",
            pixels[0]
        );
    }

    #[test]
    fn a_picture_changed_in_place_is_drawn_again() {
        let (mut textures, mut raster) = (loaded_textures(), Raster::default());
        let mut mesh = Mesh::with_texture(PICTURE);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(40.0, 40.0));
        mesh.add_rect_with_uv(
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let primitives = [primitive(whole_window(), mesh)];
        raster.paint(&textures, WIDTH, HEIGHT, 1.0, CLEAR, &primitives);
        let mut delta = TexturesDelta::default();
        let green = ColorImage::filled([4, 4], Color32::from_rgb(10, 200, 10));
        delta
            .set
            .entry(PICTURE)
            .or_default()
            .push(ImageDelta::partial([0, 0], green, TextureOptions::NEAREST));
        apply(&mut textures, delta);
        let changed = raster.paint(&textures, WIDTH, HEIGHT, 1.0, CLEAR, &primitives);
        assert!(!changed.is_empty());
        assert_eq!(raster.pixels[WIDTH + 1], 0x000A_C80A);
    }
}
