//! Colour maths for the colour wheel, free of egui so it can be tested on its own.

/// Hue in degrees (0..360), saturation and value 0..=1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsv {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

pub const FULL_TURN: f32 = 360.0;
/// The hue circle in six sectors of 60 degrees, red at 0, green at 2, blue at 4.
const SECTOR: f32 = 60.0;
const SECTORS: f32 = 6.0;
const GREEN_SECTOR: f32 = 2.0;
const BLUE_SECTOR: f32 = 4.0;
/// Where each channel's ramp starts on the sector scale (the usual HSV-to-RGB formula).
const RED_OFFSET: f32 = 5.0;
const GREEN_OFFSET: f32 = 3.0;
const BLUE_OFFSET: f32 = 1.0;
const CHANNEL_MAX: f32 = 255.0;

/// Red, green and blue.
pub fn hsv_of(rgb: [u8; 3]) -> Hsv {
    let [red, green, blue] = rgb.map(|channel| f32::from(channel) / CHANNEL_MAX);
    let max = red.max(green).max(blue);
    let spread = max - red.min(green).min(blue);
    let sector = if spread == 0.0 {
        0.0
    } else if max == red {
        ((green - blue) / spread).rem_euclid(SECTORS)
    } else if max == green {
        (blue - red) / spread + GREEN_SECTOR
    } else {
        (red - green) / spread + BLUE_SECTOR
    };
    let saturation = if max == 0.0 { 0.0 } else { spread / max };
    Hsv {
        hue: sector * SECTOR,
        saturation,
        value: max,
    }
}

pub fn rgb_of(hsv: Hsv) -> [u8; 3] {
    let channel = |offset: f32| {
        let position = (offset + hsv.hue.rem_euclid(FULL_TURN) / SECTOR) % SECTORS;
        let ramp = position.min(BLUE_SECTOR - position).clamp(0.0, 1.0);
        let level = hsv.value - hsv.value * hsv.saturation * ramp;
        (level * CHANNEL_MAX).round() as u8
    };
    [
        channel(RED_OFFSET),
        channel(GREEN_OFFSET),
        channel(BLUE_OFFSET),
    ]
}

/// `x`, `y` relative to the wheel's centre in units of its radius, y pointing down; returns
/// (hue, saturation) with the hue measured from the right towards the bottom. A point outside
/// the disc counts as its edge.
pub fn wheel_pick(x: f32, y: f32) -> (f32, f32) {
    let hue = y.atan2(x).to_degrees().rem_euclid(FULL_TURN);
    (hue, x.hypot(y).min(1.0))
}

/// The point of (hue, saturation) on the wheel, in units of its radius.
pub fn wheel_point(hue: f32, saturation: f32) -> (f32, f32) {
    let angle = hue.to_radians();
    (angle.cos() * saturation, angle.sin() * saturation)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE: f32 = 0.01;

    fn close(left: f32, right: f32) -> bool {
        (left - right).abs() < TOLERANCE
    }

    #[test]
    fn rgb_round_trips_through_hsv() {
        for rgb in [
            [255, 0, 0],
            [0xa3, 0xa0, 0xd8],
            [0x20, 0x20, 0x60],
            [255, 0xd4, 0],
            [0, 0, 0],
            [255, 255, 255],
        ] {
            assert_eq!(rgb_of(hsv_of(rgb)), rgb, "{rgb:?}");
        }
    }

    /// Hues in every sector, each off the sector's centre.
    #[test]
    fn every_sector_gets_its_hue() {
        for (rgb, hue) in [
            ([0, 255, 0], 120.0),
            ([0, 255, 128], 150.12),
            ([128, 255, 0], 89.88),
            ([0, 0, 255], 240.0),
            ([128, 0, 255], 270.12),
            ([0, 128, 255], 209.88),
            // Every channel apart from 0 and 255, so no term of the sector formula drops out.
            ([64, 200, 128], 148.235),
            ([128, 64, 200], 268.235),
            ([200, 128, 64], 28.235),
            ([200, 64, 128], 331.765),
        ] {
            let found = hsv_of(rgb).hue;
            assert!(close(found, hue), "{rgb:?}: {found}");
        }
    }

    #[test]
    fn pure_red_is_hue_zero() {
        let hsv = hsv_of([255, 0, 0]);
        assert!(close(hsv.hue, 0.0) && close(hsv.saturation, 1.0) && close(hsv.value, 1.0));
    }

    #[test]
    fn the_wheel_centre_is_grey() {
        assert!(close(wheel_pick(0.0, 0.0).1, 0.0));
    }

    #[test]
    fn the_wheel_edge_is_full() {
        let (hue, saturation) = wheel_pick(1.0, 0.0);
        assert!(close(hue, 0.0) && close(saturation, 1.0));
    }

    #[test]
    fn down_is_ninety_degrees() {
        let (hue, saturation) = wheel_pick(0.0, 0.5);
        assert!(close(hue, 90.0) && close(saturation, 0.5));
    }

    #[test]
    fn outside_the_disc_clamps() {
        let (hue, saturation) = wheel_pick(1.0, 1.0);
        assert!(close(hue, 45.0) && close(saturation, 1.0));
    }

    #[test]
    fn wheel_point_inverts_wheel_pick() {
        let (x, y) = wheel_point(200.0, 0.6);
        let (hue, saturation) = wheel_pick(x, y);
        assert!(close(hue, 200.0) && close(saturation, 0.6));
    }
}
