//! Pictures as the renderer draws them.

use std::io::Cursor;

use ::image::codecs::jpeg::JpegEncoder;
use ::image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, imageops};
use serde::{Deserialize, Serialize};
use ui::component::thumbnail::Pixels;
use ui::content::image;
use ui::runtime::clipboard;

/// The largest size to keep a thumbnail at: twice what it is drawn at.
pub const SMALL: Pixels = (800, 600);

/// The largest size to look at a single picture.
pub const LARGE: Pixels = (3840, 2400);

/// The longest side of a picture that is decoded.
const LONGEST: u32 = 16_384;

/// The most memory that decoding a picture can take.
const MEMORY: u64 = 256 * 1024 * 1024;

/// Why a file is no picture. It is kept as words, to go into messages.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{0}")]
pub struct Error(String);

impl From<::image::ImageError> for Error {
    fn from(error: ::image::ImageError) -> Self {
        Self(error.to_string())
    }
}

/// A picture that was shrunk to keep it on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Packed {
    /// How large the site has it.
    pub pixels: Pixels,
    /// The file that it is now.
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

/// A decoded picture, no larger than it is needed.
#[derive(Debug, Clone)]
pub struct Bitmap {
    pub handle: image::Handle,
    /// How large the file has it, which decides how large it is drawn.
    pub pixels: Pixels,
    weight: usize,
}

impl Bitmap {
    /// Decode a file, away from the thread that draws, and shrink it to this
    /// size.
    pub async fn decode(bytes: Vec<u8>, largest: Pixels) -> Result<Self, Error> {
        tokio::task::spawn_blocking(move || read(bytes, largest))
            .await
            .unwrap_or_else(|error| Err(Error(error.to_string())))
    }

    /// Decode a picture that was kept, away from the thread that draws.
    pub async fn unpack(packed: Packed) -> Result<Self, Error> {
        let Packed { pixels, bytes } = packed;
        let bitmap = Self::decode(bytes, SMALL).await?;
        Ok(Self { pixels, ..bitmap })
    }

    /// A picture as messages show it.
    pub fn small(picture: DynamicImage) -> Self {
        Self::new(picture, SMALL)
    }

    fn new(picture: DynamicImage, largest: Pixels) -> Self {
        let pixels = (picture.width(), picture.height());
        let picture = shrink(picture, largest).into_rgba8();
        let (width, height) = picture.dimensions();
        let rgba = picture.into_raw();
        Self {
            weight: rgba.len(),
            handle: image::Handle::from_rgba(width, height, rgba),
            pixels,
        }
    }

    /// The bytes it takes in memory.
    pub fn weight(&self) -> usize {
        self.weight
    }
}

/// Decode a file as large as it is, to put it on the clipboard.
pub async fn copy(bytes: Vec<u8>) -> Result<clipboard::Image, Error> {
    let copied = tokio::task::spawn_blocking(move || {
        let picture = decode(bytes)?.into_rgba8();
        Ok(clipboard::Image {
            size: picture.dimensions().into(),
            rgba: picture.into_raw().into(),
        })
    });
    copied
        .await
        .unwrap_or_else(|error| Err(Error(error.to_string())))
}

/// Shrink a file to this size, to keep it. It takes a while.
pub fn pack(bytes: Vec<u8>, largest: Pixels) -> Result<Packed, Error> {
    /// It is seldom told from the best, which takes several times the room.
    const QUALITY: u8 = 88;

    let picture = decode(bytes)?;
    let pixels = (picture.width(), picture.height());
    let picture = shrink(picture, largest);
    let mut bytes = Cursor::new(Vec::new());
    let picture = picture.into_rgba8();
    if picture.pixels().any(|pixel| pixel[3] < u8::MAX) {
        picture.write_to(&mut bytes, ImageFormat::Png)?;
    } else {
        let picture = DynamicImage::from(picture).into_rgb8();
        picture.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, QUALITY))?;
    }
    Ok(Packed {
        pixels,
        bytes: bytes.into_inner(),
    })
}

fn shrink(picture: DynamicImage, largest: Pixels) -> DynamicImage {
    if picture.width() > largest.0 || picture.height() > largest.1 {
        picture.resize(largest.0, largest.1, imageops::FilterType::Triangle)
    } else {
        picture
    }
}

fn read(bytes: Vec<u8>, largest: Pixels) -> Result<Bitmap, Error> {
    Ok(Bitmap::new(decode(bytes)?, largest))
}

/// Animations show their first frame. Photos are turned the way they were
/// taken.
pub(crate) fn decode(bytes: Vec<u8>) -> Result<DynamicImage, Error> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| Error(error.to_string()))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST);
    limits.max_image_height = Some(LONGEST);
    limits.max_alloc = Some(MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::image::{Rgba, RgbaImage};

    fn file(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(width, height)
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn every_kind_of_picture_is_decoded_and_shrunk() {
        use ImageFormat::{Gif, Jpeg, Png, WebP};
        for format in [Png, Jpeg, Gif, WebP] {
            let bitmap = read(file(200, 100, format), (50, 50)).unwrap();
            assert_eq!(bitmap.pixels, (200, 100), "{format:?}");
            assert_eq!(bitmap.weight(), 50 * 25 * 4, "{format:?}");
        }
    }

    #[tokio::test]
    async fn a_picture_is_kept_small_and_stays_transparent() {
        for (opacity, format) in [(255, ImageFormat::Jpeg), (90, ImageFormat::Png)] {
            let picture = RgbaImage::from_pixel(1600, 900, Rgba([200, 40, 40, opacity]));
            let mut file = Cursor::new(Vec::new());
            picture.write_to(&mut file, ImageFormat::Png).unwrap();
            let packed = pack(file.into_inner(), SMALL).unwrap();
            assert_eq!(::image::guess_format(&packed.bytes).unwrap(), format);
            let bitmap = Bitmap::unpack(packed).await.unwrap();
            // It is drawn as large as the site has it.
            assert_eq!(bitmap.pixels, (1600, 900));
            assert_eq!(bitmap.weight(), 800 * 450 * 4);
        }
        assert!(pack(b"<html>".to_vec(), SMALL).is_err());
    }

    #[test]
    fn a_picture_that_is_broken_or_enormous_is_refused() {
        let whole = file(200, 100, ImageFormat::Png);
        assert!(read(whole[..60].to_vec(), (50, 50)).is_err());
        assert!(read(b"<html>".to_vec(), (50, 50)).is_err());
        let wide = file(LONGEST + 1, 1, ImageFormat::Png);
        assert!(read(wide, (50, 50)).is_err());
    }
}
