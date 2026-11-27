//! Draws the time to the next break into the tray icon: minutes on a teal
//! tile, the last minute's seconds on an amber tile, and two bars while
//! paused.
//!
//! The digits come from a tiny built-in pixel font, scaled by whole pixels,
//! so they stay sharp at tray sizes (16 to 36 pixels) and need no font file.
//! The real app may draw with a real font instead, for example to show
//! Persian digits.

/// What the tray icon shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    /// The app's own icon.
    None,
    /// Minutes to the next break.
    Minutes(u64),
    /// Seconds to the next break, in the last minute.
    Seconds(u64),
    Paused,
}

/// A pixel font for the digits 0 to 9. Each glyph is `ROWS` rows of bits,
/// the leftmost pixel in the highest of `COLS` bits.
struct Font<const ROWS: usize> {
    cols: u32,
    glyphs: [[u8; ROWS]; 10],
}

/// 4 × 7 pixels: used when there is room.
const LARGE: Font<7> = Font {
    cols: 4,
    glyphs: [
        [0b0110, 0b1001, 0b1001, 0b1001, 0b1001, 0b1001, 0b0110], // 0
        [0b0010, 0b0110, 0b0010, 0b0010, 0b0010, 0b0010, 0b0111], // 1
        [0b0110, 0b1001, 0b0001, 0b0010, 0b0100, 0b1000, 0b1111], // 2
        [0b1110, 0b0001, 0b0001, 0b0110, 0b0001, 0b0001, 0b1110], // 3
        [0b1001, 0b1001, 0b1001, 0b1111, 0b0001, 0b0001, 0b0001], // 4
        [0b1111, 0b1000, 0b1000, 0b1110, 0b0001, 0b0001, 0b1110], // 5
        [0b0110, 0b1000, 0b1000, 0b1110, 0b1001, 0b1001, 0b0110], // 6
        [0b1111, 0b0001, 0b0001, 0b0010, 0b0100, 0b0100, 0b0100], // 7
        [0b0110, 0b1001, 0b1001, 0b0110, 0b1001, 0b1001, 0b0110], // 8
        [0b0110, 0b1001, 0b1001, 0b0111, 0b0001, 0b0001, 0b0110], // 9
    ],
};

/// 3 × 5 pixels: for the smallest icons.
const SMALL: Font<5> = Font {
    cols: 3,
    glyphs: [
        [0b111, 0b101, 0b101, 0b101, 0b111], // 0
        [0b010, 0b110, 0b010, 0b010, 0b111], // 1
        [0b111, 0b001, 0b111, 0b100, 0b111], // 2
        [0b111, 0b001, 0b111, 0b001, 0b111], // 3
        [0b101, 0b101, 0b111, 0b001, 0b001], // 4
        [0b111, 0b100, 0b111, 0b001, 0b111], // 5
        [0b111, 0b100, 0b111, 0b101, 0b111], // 6
        [0b111, 0b001, 0b001, 0b001, 0b001], // 7
        [0b111, 0b101, 0b111, 0b101, 0b111], // 8
        [0b111, 0b101, 0b111, 0b001, 0b111], // 9
    ],
};

type Rgba = [u8; 4];
const TEAL: Rgba = [0x6f, 0xd3, 0xb8, 0xff]; // the accent color of the break page
const AMBER: Rgba = [0xff, 0xb6, 0x48, 0xff];
const GRAY: Rgba = [0xa9, 0xb4, 0xb6, 0xff];
const INK: Rgba = [0x0e, 0x1e, 0x25, 0xff]; // the break page background

/// The icon as RGBA pixels, `size` × `size`, or `None` for the app's own icon.
pub fn render(badge: Badge, size: u32) -> Option<Vec<u8>> {
    let mut image = Image::new(size);
    match badge {
        Badge::None => return None,
        Badge::Minutes(n) => {
            image.tile(TEAL);
            image.number(n.min(99), INK);
        }
        Badge::Seconds(n) => {
            image.tile(AMBER);
            image.number(n.min(99), INK);
        }
        Badge::Paused => {
            image.tile(GRAY);
            let s = f64::from(size);
            let width = (s * 0.17).round().max(2.0) as u32;
            let gap = (s * 0.14).round().max(2.0) as u32;
            let height = (s * 0.5).round() as u32;
            let left = (size - 2 * width - gap) / 2;
            let top = (size - height) / 2;
            image.rect(left, top, width, height, INK);
            image.rect(left + width + gap, top, width, height, INK);
        }
    }
    Some(image.pixels)
}

struct Image {
    size: u32,
    pixels: Vec<u8>,
}

impl Image {
    fn new(size: u32) -> Self {
        Self {
            size,
            pixels: vec![0; (size * size * 4) as usize],
        }
    }

    /// A rounded square filling the icon, with smooth corners.
    fn tile(&mut self, color: Rgba) {
        let s = f64::from(self.size);
        let radius = s * 0.22;
        for y in 0..self.size {
            for x in 0..self.size {
                // Distance from the pixel center to the rounded square's edge.
                let px = f64::from(x) + 0.5;
                let py = f64::from(y) + 0.5;
                let dx = (radius - px).max(px - (s - radius)).max(0.0);
                let dy = (radius - py).max(py - (s - radius)).max(0.0);
                let outside = (dx * dx + dy * dy).sqrt() - radius;
                let coverage = (0.5 - outside).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    let alpha = (f64::from(color[3]) * coverage).round() as u8;
                    self.set(x, y, [color[0], color[1], color[2], alpha]);
                }
            }
        }
    }

    fn set(&mut self, x: u32, y: u32, color: Rgba) {
        if x < self.size && y < self.size {
            let i = ((y * self.size + x) * 4) as usize;
            self.pixels[i..i + 4].copy_from_slice(&color);
        }
    }

    fn rect(&mut self, left: u32, top: u32, width: u32, height: u32, color: Rgba) {
        for y in top..top + height {
            for x in left..left + width {
                self.set(x, y, color);
            }
        }
    }

    /// Draws `n` centered, as large as fits with whole-pixel scaling.
    fn number(&mut self, n: u64, color: Rgba) {
        let digits: Vec<usize> = n
            .to_string()
            .bytes()
            .map(|b| usize::from(b - b'0'))
            .collect();
        let large = Layout::new(&LARGE, digits.len(), self.size);
        let small = Layout::new(&SMALL, digits.len(), self.size);
        // The small font only when the large one would be tiny: scaled up,
        // its square shapes look clumsy.
        if large.scale >= 2 || large.height >= small.height {
            self.draw(&LARGE, &digits, &large, color);
        } else {
            self.draw(&SMALL, &digits, &small, color);
        }
    }

    fn draw<const ROWS: usize>(
        &mut self,
        font: &Font<ROWS>,
        digits: &[usize],
        layout: &Layout,
        color: Rgba,
    ) {
        let scale = layout.scale;
        let mut left = (self.size - layout.width) / 2;
        let top = (self.size - layout.height) / 2;
        for &digit in digits {
            for (row, bits) in font.glyphs[digit].iter().enumerate() {
                for col in 0..font.cols {
                    if (bits >> (font.cols - 1 - col)) & 1 == 1 {
                        let x = left + col * scale;
                        let y = top + row as u32 * scale;
                        self.rect(x, y, scale, scale, color);
                    }
                }
            }
            // One font pixel of space between digits.
            left += (font.cols + 1) * scale;
        }
    }
}

/// The size of a number drawn with one font.
struct Layout {
    scale: u32,
    width: u32,
    height: u32,
}

impl Layout {
    fn new<const ROWS: usize>(font: &Font<ROWS>, count: usize, size: u32) -> Self {
        let count = count as u32;
        // Leave one pixel of the tile free on every side.
        let room = size.saturating_sub(2);
        let cols = count * font.cols + count - 1;
        let scale = (room / cols).min(room / ROWS as u32).max(1);
        Self {
            scale,
            width: cols * scale,
            height: ROWS as u32 * scale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_fit_their_width() {
        for glyph in LARGE.glyphs {
            assert!(glyph.iter().all(|row| *row < 1 << LARGE.cols));
        }
        for glyph in SMALL.glyphs {
            assert!(glyph.iter().all(|row| *row < 1 << SMALL.cols));
        }
    }

    #[test]
    fn every_number_fits_every_size() {
        for size in [16, 20, 24, 32, 36] {
            for n in 0..100 {
                for badge in [Badge::Minutes(n), Badge::Seconds(n)] {
                    let pixels = render(badge, size).expect("a badge has pixels");
                    assert_eq!(pixels.len(), (size * size * 4) as usize);
                }
            }
            assert!(render(Badge::Paused, size).is_some());
        }
        assert!(render(Badge::None, 20).is_none());
    }

    #[test]
    fn two_digits_are_large_enough() {
        // At 125% scaling the tray icon is 20 pixels: digits 14 pixels tall.
        let layout = Layout::new(&LARGE, 2, 20);
        assert_eq!((layout.width, layout.height), (18, 14));
        // At 100% it is 16 pixels: the small font is taller there.
        let large = Layout::new(&LARGE, 2, 16);
        let small = Layout::new(&SMALL, 2, 16);
        assert!(small.height > large.height);
        assert_eq!(large.scale, 1);
    }
}
