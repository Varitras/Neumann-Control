use crate::raster::PixelRect;

/// The part of the window GDI draws into, as `GetClipBox` reports it; it changes when parts of
/// the window go off the screen or come back, or when the window is minimised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipBox {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Decides which parts of the picture go to the window. Only changed tiles are sent, unless the
/// window may not hold the last picture any more.
#[derive(Default)]
pub struct Delivery {
    /// `None` while the window's content is unknown.
    shown_with: Option<ClipBox>,
}

impl Delivery {
    /// The next frame sends the whole picture.
    pub fn forget(&mut self) {
        self.shown_with = None;
    }

    /// GDI drops what falls outside the screen; once more of the window shows, all of it is sent.
    pub fn rects(
        &mut self,
        changed: Vec<PixelRect>,
        clip: ClipBox,
        whole: PixelRect,
    ) -> Vec<PixelRect> {
        let window_kept_picture = self.shown_with == Some(clip);
        self.shown_with = Some(clip);
        if window_kept_picture {
            changed
        } else {
            vec![whole]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: PixelRect = PixelRect {
        left: 0,
        top: 0,
        right: 100,
        bottom: 50,
    };
    const CLIP: ClipBox = ClipBox {
        left: 0,
        top: 0,
        right: 100,
        bottom: 50,
    };
    const ROW: PixelRect = PixelRect {
        left: 0,
        top: 16,
        right: 64,
        bottom: 32,
    };

    #[test]
    fn the_first_frame_sends_everything_and_the_next_only_changes() {
        let mut delivery = Delivery::default();
        assert_eq!(delivery.rects(vec![ROW], CLIP, WHOLE), [WHOLE]);
        assert_eq!(delivery.rects(vec![ROW], CLIP, WHOLE), [ROW]);
        assert!(delivery.rects(Vec::new(), CLIP, WHOLE).is_empty());
    }

    #[test]
    fn a_window_back_on_the_screen_gets_everything() {
        let mut delivery = Delivery::default();
        delivery.rects(Vec::new(), CLIP, WHOLE);
        let half_off = ClipBox { left: 40, ..CLIP };
        assert_eq!(delivery.rects(vec![ROW], half_off, WHOLE), [WHOLE]);
        assert_eq!(delivery.rects(vec![ROW], CLIP, WHOLE), [WHOLE]);
        assert_eq!(delivery.rects(vec![ROW], CLIP, WHOLE), [ROW]);
    }

    #[test]
    fn a_forgotten_picture_is_sent_whole() {
        let mut delivery = Delivery::default();
        delivery.rects(Vec::new(), CLIP, WHOLE);
        delivery.forget();
        assert_eq!(delivery.rects(vec![ROW], CLIP, WHOLE), [WHOLE]);
    }
}
