//! Pictures waiting to be sent with the next message.

use std::sync::Arc;

use ::image::RgbaImage;
use canard_client::{Client, api};
use ui::content::image;

use crate::app::gallery::Bitmap;

/// A pending attachment staged for inclusion in the next outgoing message.
///
/// Attachments live from the moment an image is pasted until the message
/// containing them is sent (or the user removes the attachment).
pub struct Attachment {
    pub id: u64,
    pub filename: String,
    /// Stable preview handle, constructed once at paste time. Holding the
    /// same `Handle` across frames (instead of rebuilding one inside
    /// `view`) keeps the renderer's texture cache hit and avoids visible flicker
    /// while the user types alongside a queued attachment.
    pub handle: image::Handle,
    pub state: Upload,
}

/// Lifecycle of a single pending attachment upload.
pub enum Upload {
    Uploading,
    Ready { url: String },
    Failed { error: Error },
}

impl Attachment {
    /// Whether the picture is still on its way to the server.
    pub fn is_uploading(&self) -> bool {
        matches!(self.state, Upload::Uploading)
    }

    /// Whether the picture can be sent.
    pub fn is_ready(&self) -> bool {
        matches!(self.state, Upload::Ready { .. })
    }
}

/// Why a picture can't be sent.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    #[error("No connection")]
    Disconnected,
    #[error("Couldn't read the image")]
    Size,
    #[error("Couldn't read the image")]
    Encoding(#[source] Arc<::image::ImageError>),
    #[error("Couldn't read the image")]
    Interrupted,
    /// It failed before the app started again, for this reason.
    #[error("{0}")]
    Earlier(String),
    #[error("{}", reason(.0))]
    Upload(#[from] canard_client::error::Error),
}

/// What the server said, or that it said nothing.
fn reason(error: &canard_client::Error) -> &str {
    match error {
        canard_client::Error::Api { msg, .. } => msg,
        _ => "Check your connection",
    }
}

/// A picture as rows of red, green, blue and opacity.
pub struct Pixels {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Pixels {
    /// Encode the picture as a PNG file.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        use ::image::codecs::png::PngEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};

        let length = u64::from(self.width) * u64::from(self.height) * 4;
        if self.rgba.len() as u64 != length {
            return Err(Error::Size);
        }
        let mut png = Vec::with_capacity(self.rgba.len() / 4);
        PngEncoder::new(&mut png)
            .write_image(
                &self.rgba,
                self.width,
                self.height,
                ExtendedColorType::Rgba8,
            )
            .map_err(|err| Error::Encoding(Arc::new(err)))?;
        Ok(png)
    }

    /// The picture as messages show it.
    fn thumbnail(self) -> Result<Bitmap, Error> {
        let picture = RgbaImage::from_raw(self.width, self.height, self.rgba).ok_or(Error::Size)?;
        Ok(Bitmap::small(picture.into()))
    }
}

/// A picture that is on the server now.
#[derive(Debug, Clone)]
pub struct Uploaded {
    pub url: String,
    /// The picture as messages show it.
    pub thumbnail: Bitmap,
}

/// Upload a picture.
pub async fn upload(client: Client, filename: String, pixels: Pixels) -> Result<Uploaded, Error> {
    // Encoding takes long enough to hold up everything else.
    let prepared = tokio::task::spawn_blocking(move || Ok((pixels.encode()?, pixels.thumbnail()?)));
    let (png, thumbnail) = prepared.await.unwrap_or(Err(Error::Interrupted))?;
    let url = api::upload::post(&client, &filename, png).await?;
    Ok(Uploaded { url, thumbnail })
}
