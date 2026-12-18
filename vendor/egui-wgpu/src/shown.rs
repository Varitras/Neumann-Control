//! Not part of egui: what a window shows, so that the same picture is not painted again.

use epaint::{ClippedPrimitive, Primitive};

/// Everything a window's picture is made of.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Picture<'a> {
    pub primitives: &'a [ClippedPrimitive],
    pub size_in_pixels: [u32; 2],
    pub pixels_per_point: f32,
    pub clear_color: [f32; 4],

    /// How often the textures, which all windows share, changed so far.
    pub texture_changes: u64,
}

/// The picture a window was last painted with.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    primitives: Vec<ClippedPrimitive>,
    size_in_pixels: [u32; 2],
    pixels_per_point: f32,
    clear_color: [f32; 4],
    texture_changes: u64,
}

impl Shown {
    pub fn new(picture: Picture<'_>) -> Self {
        Self {
            primitives: picture.primitives.to_vec(),
            size_in_pixels: picture.size_in_pixels,
            pixels_per_point: picture.pixels_per_point,
            clear_color: picture.clear_color,
            texture_changes: picture.texture_changes,
        }
    }

    pub fn is(&self, picture: Picture<'_>) -> bool {
        self.size_in_pixels == picture.size_in_pixels
            && self.pixels_per_point == picture.pixels_per_point
            && self.clear_color == picture.clear_color
            && self.texture_changes == picture.texture_changes
            && self.primitives.len() == picture.primitives.len()
            && core::iter::zip(&self.primitives, picture.primitives).all(paints_the_same)
    }
}

fn paints_the_same((before, now): (&ClippedPrimitive, &ClippedPrimitive)) -> bool {
    let same = match (&before.primitive, &now.primitive) {
        (Primitive::Mesh(before), Primitive::Mesh(now)) => before == now,
        (Primitive::Clear(before), Primitive::Clear(now)) => before == now,
        // A callback may paint something else each time.
        _ => false,
    };
    same && before.clip_rect == now.clip_rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use epaint::{Color32, Mesh, PaintCallback, Rect, pos2};
    use std::sync::Arc;

    fn rect(right: f32) -> Rect {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(right, 10.0))
    }

    fn bar(right: f32, color: Color32) -> ClippedPrimitive {
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(rect(right), color);
        ClippedPrimitive {
            clip_rect: rect(100.0),
            primitive: Primitive::Mesh(mesh),
        }
    }

    fn picture(primitives: &[ClippedPrimitive]) -> Picture<'_> {
        Picture {
            primitives,
            size_in_pixels: [200, 100],
            pixels_per_point: 2.0,
            clear_color: [0.0; 4],
            texture_changes: 3,
        }
    }

    #[test]
    fn the_same_picture_is_already_shown() {
        let shown = Shown::new(picture(&[bar(5.0, Color32::RED), bar(8.0, Color32::BLUE)]));
        // Laid out anew, as in every frame.
        let again = [bar(5.0, Color32::RED), bar(8.0, Color32::BLUE)];
        assert!(shown.is(picture(&again)));
    }

    #[test]
    fn anything_that_changes_the_picture_is_painted() {
        let before = [bar(5.0, Color32::RED)];
        let shown = Shown::new(picture(&before));
        let mut clipped = before.clone();
        clipped[0].clip_rect = rect(50.0);
        let same = picture(&before);
        let changed = [
            ("longer", picture(&[bar(6.0, Color32::RED)])),
            ("another colour", picture(&[bar(5.0, Color32::BLUE)])),
            ("another clip", picture(&clipped)),
            ("one more", picture(&[before[0].clone(), before[0].clone()])),
            ("none", picture(&[])),
            (
                "window size",
                Picture {
                    size_in_pixels: [201, 100],
                    ..same
                },
            ),
            (
                "scale",
                Picture {
                    pixels_per_point: 1.0,
                    ..same
                },
            ),
            (
                "background",
                Picture {
                    clear_color: [1.0; 4],
                    ..same
                },
            ),
            (
                "textures",
                Picture {
                    texture_changes: 4,
                    ..same
                },
            ),
        ]
        .map(|(name, next)| (name, shown.is(next)));
        assert!(changed.iter().all(|(_, same)| !same), "{changed:?}");
    }

    /// What a callback paints is not in the picture's description.
    #[test]
    fn a_paint_callback_is_always_painted() {
        let callback = [ClippedPrimitive {
            clip_rect: rect(10.0),
            primitive: Primitive::Callback(PaintCallback {
                rect: rect(10.0),
                callback: Arc::new(()),
            }),
        }];
        assert!(!Shown::new(picture(&callback)).is(picture(&callback)));
    }
}
