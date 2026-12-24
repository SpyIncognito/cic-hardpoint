//! A picture in memory as 32-bit BGRA rows, as Windows hands it over and as its OCR takes it.
//! Never written anywhere: a `Bgra` lives for one read and is dropped.

use crate::panel::Rect;

pub struct Bgra {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, top row first.
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Bgra {
    // The pixels are the player's screen: never in a log line.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Bgra({}x{})", self.width, self.height)
    }
}

impl Bgra {
    /// None when the byte count does not match the size.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        (pixels.len() as u64 == u64::from(width) * u64::from(height) * 4).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    /// The part inside `rect`, clamped to the picture; None when nothing is left.
    pub fn crop(&self, rect: Rect) -> Option<Bgra> {
        let x0 = rect.x.max(0.0).floor() as u32;
        let y0 = rect.y.max(0.0).floor() as u32;
        let x1 = (rect.right().ceil().max(0.0) as u32).min(self.width);
        let y1 = (rect.bottom().ceil().max(0.0) as u32).min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in y0..y1 {
            let start = ((y * self.width + x0) * 4) as usize;
            pixels.extend_from_slice(&self.pixels[start..start + (w * 4) as usize]);
        }
        Some(Bgra {
            width: w,
            height: h,
            pixels,
        })
    }

    /// Scaled by `factor` with bilinear filtering (up for small text, down to fit the OCR's
    /// largest size).
    pub fn scale(&self, factor: f32) -> Bgra {
        let w = ((self.width as f32 * factor).round() as u32).max(1);
        let h = ((self.height as f32 * factor).round() as u32).max(1);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let sx = self.width as f32 / w as f32;
        let sy = self.height as f32 / h as f32;
        let at = |x: u32, y: u32, c: usize| {
            f32::from(self.pixels[((y * self.width + x) * 4) as usize + c])
        };
        for y in 0..h {
            let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (self.height - 1) as f32);
            let (y0, ty) = (fy.floor() as u32, fy.fract());
            let y1 = (y0 + 1).min(self.height - 1);
            for x in 0..w {
                let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (self.width - 1) as f32);
                let (x0, tx) = (fx.floor() as u32, fx.fract());
                let x1 = (x0 + 1).min(self.width - 1);
                for c in 0..4 {
                    let top = at(x0, y0, c) * (1.0 - tx) + at(x1, y0, c) * tx;
                    let bottom = at(x0, y1, c) * (1.0 - tx) + at(x1, y1, c) * tx;
                    pixels[((y * w + x) * 4) as usize + c] =
                        (top * (1.0 - ty) + bottom * ty).round() as u8;
                }
            }
        }
        Bgra {
            width: w,
            height: h,
            pixels,
        }
    }

    /// True when nearly every pixel is black: what a capture method gives when it cannot see
    /// the window (some fullscreen modes).
    pub fn is_blank(&self) -> bool {
        let dark = self
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] < 8 && p[1] < 8 && p[2] < 8)
            .count();
        dark * 1000 >= self.pixels.len() / 4 * 995
    }
}

/// The factor that fits `width` x `height` inside `max` on its longer side, at most `wanted`.
pub fn fit(width: u32, height: u32, max: u32, wanted: f32) -> f32 {
    let longer = width.max(height).max(1) as f32;
    wanted.min(max as f32 / longer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> Bgra {
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(&[x as u8, y as u8, 0, 255]);
            }
        }
        Bgra::new(w, h, px).unwrap()
    }

    #[test]
    fn crop_clamps_to_the_picture() {
        let img = gradient(10, 8);
        let c = img
            .crop(Rect {
                x: 6.0,
                y: -3.0,
                w: 10.0,
                h: 5.0,
            })
            .unwrap();
        assert_eq!((c.width, c.height), (4, 2));
        assert_eq!(&c.pixels[..4], &[6, 0, 0, 255]);
        assert!(
            img.crop(Rect {
                x: 20.0,
                y: 0.0,
                w: 5.0,
                h: 5.0
            })
            .is_none()
        );
        assert!(Bgra::new(2, 2, vec![0; 15]).is_none());
    }

    #[test]
    fn scaling_doubles_and_keeps_the_ends() {
        let img = gradient(4, 2);
        let big = img.scale(2.0);
        assert_eq!((big.width, big.height), (8, 4));
        assert_eq!(big.pixels[0], 0);
        assert_eq!(big.pixels[(7 * 4) as usize], 3);
    }

    #[test]
    fn blank_and_fit() {
        assert!(
            Bgra::new(2, 1, vec![0, 0, 0, 255, 1, 2, 3, 255])
                .unwrap()
                .is_blank()
        );
        assert!(!gradient(16, 16).is_blank());
        assert_eq!(fit(5120, 1440, 10_000, 2.0), 10_000.0 / 5120.0);
        assert_eq!(fit(400, 300, 10_000, 2.0), 2.0);
        assert_eq!(fit(20_000, 100, 10_000, 1.0), 0.5);
        assert!(format!("{:?}", gradient(3, 3)) == "Bgra(3x3)");
    }
}
