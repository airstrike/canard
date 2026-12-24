//! Pictures that are drawn by code, so nothing has to be downloaded or copied.

use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage};

type Color = [f32; 3];

/// Color pairs for the pictures: a dark and a light color each.
const TONES: [(Color, Color); 8] = [
    ([38.0, 70.0, 83.0], [233.0, 196.0, 106.0]),
    ([109.0, 40.0, 78.0], [244.0, 162.0, 97.0]),
    ([22.0, 82.0, 66.0], [183.0, 228.0, 199.0]),
    ([54.0, 47.0, 110.0], [190.0, 178.0, 245.0]),
    ([140.0, 47.0, 37.0], [250.0, 210.0, 180.0]),
    ([20.0, 80.0, 120.0], [160.0, 220.0, 240.0]),
    ([92.0, 77.0, 30.0], [240.0, 228.0, 170.0]),
    ([60.0, 60.0, 72.0], [214.0, 206.0, 200.0]),
];

/// A portrait: head and shoulders in two tones that depend on `seed`.
pub fn portrait(seed: i64, size: u32) -> Vec<u8> {
    let (deep, light) = tones(seed);
    let lean = (seed % 5) as f32 * 0.03 - 0.06;
    draw(size, size, |x, y| {
        let head = distance(x, y, 0.5 + lean, 0.4) < 0.19;
        let shoulders = distance(x, y * 0.8, 0.5, 0.92) < 0.36;
        if head || shoulders {
            mix(light, deep, y * 0.35)
        } else {
            mix(deep, light, (x + y) * 0.22)
        }
    })
}

/// A square badge for an organization or an emoji.
pub fn badge(seed: i64, size: u32) -> Vec<u8> {
    let (deep, light) = tones(seed);
    draw(size, size, |x, y| {
        let wave = 0.55 + 0.08 * (x * 12.0 + seed as f32).sin();
        if distance(x, y, 0.5, 0.36) < 0.17 {
            [255.0, 244.0, 214.0]
        } else if y > wave {
            mix(light, deep, (y - wave) * 1.4)
        } else {
            deep
        }
    })
}

/// A landscape: a sky with a sun over ridges or waves.
pub fn landscape(seed: i64, width: u32, height: u32) -> Vec<u8> {
    let (deep, light) = tones(seed);
    let aspect = width as f32 / height as f32;
    draw(width, height, |x, y| {
        let phase = seed as f32;
        let ridge = |base: f32, tall: f32, pace: f32| {
            base + tall * ((x * pace + phase).sin() + 0.5 * (x * pace * 2.3 + phase).sin())
        };
        if y > ridge(0.82, 0.04, 5.0) {
            mix(deep, [0.0; 3], 0.45)
        } else if y > ridge(0.68, 0.06, 7.0) {
            mix(deep, [0.0; 3], 0.15)
        } else if y > ridge(0.55, 0.05, 4.0) {
            mix(deep, light, 0.3)
        } else if distance(x * aspect, y, 0.68 * aspect, 0.28) < 0.1 {
            [255.0, 246.0, 220.0]
        } else {
            mix(mix(deep, light, 0.55), light, y * 1.6)
        }
    })
}

/// Decode an image file and scale it down to fit this size. `None` if it isn't
/// an image.
pub fn shrink(bytes: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut picture = image::load_from_memory(bytes).ok()?;
    if picture.width() > width || picture.height() > height {
        picture = picture.thumbnail(width, height);
    }
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, ImageFormat::Png).ok()?;
    Some(bytes.into_inner())
}

fn tones(seed: i64) -> (Color, Color) {
    TONES[(seed.unsigned_abs() % TONES.len() as u64) as usize]
}

fn distance(x: f32, y: f32, to_x: f32, to_y: f32) -> f32 {
    (x - to_x).hypot(y - to_y)
}

fn mix(from: Color, to: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    std::array::from_fn(|index| from[index] + (to[index] - from[index]) * amount)
}

fn draw(width: u32, height: u32, color: impl Fn(f32, f32) -> Color) -> Vec<u8> {
    let picture = RgbImage::from_fn(width, height, |x, y| {
        let color = color(x as f32 / width as f32, y as f32 / height as f32);
        Rgb(color.map(|channel| channel.clamp(0.0, 255.0) as u8))
    });
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("a picture always fits in memory");
    bytes.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_pngs_of_the_size_asked_for() {
        let picture = image::load_from_memory(&landscape(3, 64, 40)).unwrap();
        assert_eq!((picture.width(), picture.height()), (64, 40));
        assert_ne!(portrait(1, 32), portrait(2, 32));
    }
}
