//! The pictures of organizations, kept on disk so that they are there at once
//! at the next start.

use std::path::PathBuf;
use std::time::Duration;

use ::image::{DynamicImage, Pixel, Rgba, RgbaImage};
use reqwest::header::{self, HeaderMap};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use ui::content::image;

use crate::{cache, directory, storage};

/// The largest side a picture is kept in memory with. It is drawn far smaller.
pub const LARGEST: u32 = 256;

/// Why there is no newer picture.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("it could not be downloaded: {0}")]
    Download(#[from] reqwest::Error),
    #[error("it is not a whole picture: {0}")]
    Decode(#[from] ::image::ImageError),
}

/// What the server said about a picture, to ask later whether it changed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Validator {
    url: String,
    etag: Option<String>,
    last_modified: Option<String>,
}

/// The picture that was kept for a server, unless it is damaged.
pub fn load(server_url: &str) -> Option<image::Handle> {
    let bytes = std::fs::read(path(server_url)).ok()?;
    decode(&bytes, LARGEST)
        .inspect_err(|error| tracing::warn!("A kept picture is damaged: {error}"))
        .ok()
}

/// Ask for the picture of a server, and keep it if it is another one. `None`
/// means that the kept one is still right.
pub async fn refresh(server_url: String, url: String) -> Result<Option<image::Handle>, Error> {
    let kept = std::fs::read(path(&server_url))
        .ok()
        .filter(|bytes| decode(bytes, LARGEST).is_ok());
    let validator = kept
        .as_ref()
        .and_then(|_| Validator::load(&server_url))
        .filter(|validator| validator.url == url);
    let client = Client::builder().timeout(Duration::from_secs(30)).build()?;
    let mut request = client.get(&url);
    if let Some(validator) = &validator {
        if let Some(etag) = &validator.etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        } else if let Some(since) = &validator.last_modified {
            request = request.header(header::IF_MODIFIED_SINCE, since);
        }
    }
    let response = request.send().await?.error_for_status()?;
    if response.status() == StatusCode::NOT_MODIFIED {
        return Ok(None);
    }
    let validator = Validator::new(url, response.headers());
    let bytes = response.bytes().await?;
    let picture = decode(&bytes, LARGEST)?;
    let is_same = kept.is_some_and(|kept| kept == bytes);
    if let Err(error) = keep(&server_url, &bytes, &validator) {
        tracing::warn!("The picture of an organization was not kept: {error}");
    }
    Ok((!is_same).then_some(picture))
}

/// Delete the picture of a server that nobody is signed in to any longer.
pub fn forget(server_url: &str) {
    for path in [path(server_url), validator_path(server_url)] {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                tracing::warn!("The picture of an organization was not deleted: {error}");
            }
            _ => {}
        }
    }
}

/// Get the picture of a server that nobody is signed in to, no larger than
/// this. It is not kept.
pub async fn glimpse(client: Client, url: String, largest: u32) -> Option<image::Handle> {
    /// The largest file that is read, in bytes.
    const MOST: usize = 8 * 1024 * 1024;

    let request = client.get(&url).timeout(Duration::from_secs(30));
    let response = request.send().await.ok()?;
    let mut response = response.error_for_status().ok()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > MOST {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    // Away from the thread that draws, and from those that download.
    tokio::task::spawn_blocking(move || {
        let mut picture = shrink(&bytes, largest).ok()?;
        ground(&mut picture);
        Some(handle(picture))
    })
    .await
    .ok()?
}

/// Fill what is transparent in a logo, so that it can be told from whatever is
/// behind it: with white, as on the page of communities, or with black if the
/// logo itself is almost white.
fn ground(logo: &mut RgbaImage) {
    /// How bright a logo is, up to 255, that would be lost on white.
    const BRIGHT: u64 = 190;

    let (mut light, mut cover) = (0, 0);
    for pixel in logo.pixels() {
        let opacity = u64::from(pixel[3]);
        light += u64::from(pixel.to_luma()[0]) * opacity;
        cover += opacity;
    }
    let shade = if light > BRIGHT * cover { 0 } else { 255 };
    for pixel in logo.pixels_mut() {
        let mut filled = Rgba([shade, shade, shade, 255]);
        filled.blend(pixel);
        *pixel = filled;
    }
}

/// Decoded here, a picture shows in the frame it is first drawn in.
pub(crate) fn decode(bytes: &[u8], largest: u32) -> Result<image::Handle, Error> {
    shrink(bytes, largest).map(handle)
}

/// The same for a picture that a server made square, without the empty bands
/// that it put beside a wide or a tall one.
pub(crate) fn decode_unpadded(bytes: &[u8], largest: u32) -> Result<image::Handle, Error> {
    let picture = ::image::load_from_memory(bytes)?;
    let picture = unpad(picture.into_rgba8());
    Ok(handle(fit(picture.into(), largest)))
}

/// Cut off the empty bands on two sides of a picture that reaches the other
/// two. One that is empty all around was drawn so, and stays as it is.
fn unpad(picture: RgbaImage) -> RgbaImage {
    /// What is fainter was left there by resizing.
    const FAINT: u8 = 8;

    let (width, height) = picture.dimensions();
    let mut drawn = picture
        .enumerate_pixels()
        .filter(|(_, _, pixel)| pixel[3] > FAINT)
        .map(|(x, y, _)| (x, y));
    let Some((x, y)) = drawn.next() else {
        return picture;
    };
    let (left, top, right, bottom) = drawn
        .fold((x, y, x, y), |(left, top, right, bottom), (x, y)| {
            (left.min(x), top.min(y), right.max(x), bottom.max(y))
        });
    let (across, down) = (right - left + 1, bottom - top + 1);
    if across < width && down < height {
        return picture;
    }
    ::image::imageops::crop_imm(&picture, left, top, across, down).to_image()
}

fn shrink(bytes: &[u8], largest: u32) -> Result<RgbaImage, Error> {
    Ok(fit(::image::load_from_memory(bytes)?, largest))
}

fn fit(mut picture: DynamicImage, largest: u32) -> RgbaImage {
    if picture.width() > largest || picture.height() > largest {
        let filter = ::image::imageops::FilterType::Lanczos3;
        picture = picture.resize(largest, largest, filter);
    }
    picture.into_rgba8()
}

fn handle(picture: RgbaImage) -> image::Handle {
    let (width, height) = picture.dimensions();
    image::Handle::from_rgba(width, height, picture.into_raw())
}

fn keep(server_url: &str, bytes: &[u8], validator: &Validator) -> std::io::Result<()> {
    // What was said of the old picture must not vouch for the new one.
    match std::fs::remove_file(validator_path(server_url)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    storage::write(&path(server_url), bytes)?;
    storage::write(&validator_path(server_url), &serde_json::to_vec(validator)?)
}

impl Validator {
    fn new(url: String, headers: &HeaderMap) -> Self {
        let text = |name| Some(headers.get(name)?.to_str().ok()?.to_owned());
        Self {
            url,
            etag: text(header::ETAG),
            last_modified: text(header::LAST_MODIFIED),
        }
    }

    fn load(server_url: &str) -> Option<Self> {
        let bytes = std::fs::read(validator_path(server_url)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

fn path(server_url: &str) -> PathBuf {
    let folder = directory::cache().join("icons");
    // Each test runs in its own thread, and must not find what another saved.
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join(cache::filename_for(server_url))
}

fn validator_path(server_url: &str) -> PathBuf {
    path(server_url).with_added_extension("json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const SERVER: &str = "https://harbor.example";

    fn png(shade: u8) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        ::image::RgbaImage::from_pixel(4, 4, ::image::Rgba([shade, 0, 0, 255]))
            .write_to(&mut bytes, ::image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    /// The size of what is left of a square picture that is drawn in this part.
    fn unpadded(left: u32, top: u32, width: u32, height: u32) -> (u32, u32) {
        let mut square = RgbaImage::new(64, 64);
        for (x, y) in (left..left + width).flat_map(|x| (top..top + height).map(move |y| (x, y))) {
            square.put_pixel(x, y, Rgba([200, 0, 0, 255]));
        }
        unpad(square).dimensions()
    }

    #[test]
    fn a_picture_loses_the_bands_beside_it_and_no_other_room() {
        assert_eq!(unpadded(0, 8, 64, 49), (64, 49), "it is wide");
        assert_eq!(unpadded(20, 0, 24, 64), (24, 64), "it is tall");
        assert_eq!(unpadded(0, 0, 64, 64), (64, 64), "it fills the square");
        assert_eq!(unpadded(16, 16, 32, 20), (64, 64), "it is small");
        assert_eq!(unpadded(0, 0, 0, 0), (64, 64), "it is empty");
    }

    /// Ask for a picture that is answered with `head` and `body`. Gives the
    /// outcome and the request.
    async fn ask(head: &str, body: &[u8]) -> (Result<Option<image::Handle>, Error>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let answer = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = vec![0; 4096];
            let length = stream.read(&mut request).await.unwrap();
            let head = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.write_all(body).await.unwrap();
            stream.shutdown().await.unwrap();
            String::from_utf8_lossy(&request[..length]).to_lowercase()
        };
        // The port changes, and a validator counts only for its own address.
        let url = format!("http://{address}/icon.png");
        if let Some(mut validator) = Validator::load(SERVER) {
            validator.url.clone_from(&url);
            let bytes = serde_json::to_vec(&validator).unwrap();
            storage::write(&validator_path(SERVER), &bytes).unwrap();
        }
        tokio::join!(refresh(SERVER.into(), url), answer)
    }

    fn ok(body: &[u8], more: &str) -> String {
        format!("200 OK\r\nContent-Length: {}{more}", body.len())
    }

    #[tokio::test]
    async fn a_picture_is_there_after_a_restart_and_only_downloaded_when_it_changed() {
        assert!(load(SERVER).is_none());
        let (first, second) = (png(10), png(200));
        let (result, request) = ask(&ok(&first, "\r\nETag: \"one\""), &first).await;
        assert!(result.unwrap().is_some());
        assert!(!request.contains("if-none-match"));
        assert!(load(SERVER).is_some());

        let (result, request) = ask("304 Not Modified", &[]).await;
        assert!(result.unwrap().is_none());
        assert!(request.contains("if-none-match: \"one\""));
        assert_eq!(std::fs::read(path(SERVER)).unwrap(), first);

        let modified = "\r\nLast-Modified: Mon, 01 Dec 2025 08:00:00 GMT";
        let (result, _) = ask(&ok(&second, modified), &second).await;
        assert!(result.unwrap().is_some());
        assert_eq!(std::fs::read(path(SERVER)).unwrap(), second);
        // The same picture again is no reason to draw another.
        let (result, request) = ask(&ok(&second, ""), &second).await;
        assert!(result.unwrap().is_none());
        assert!(request.contains("if-modified-since: mon, 01 dec 2025"));
    }

    #[tokio::test]
    async fn a_picture_stays_when_a_fetch_fails() {
        let first = png(10);
        ask(&ok(&first, ""), &first).await.0.unwrap();
        let second = png(200);
        let half = &second[..second.len() / 2];
        for (head, body) in [
            ("500 Internal Server Error".to_owned(), &second[..]),
            ("404 Not Found".to_owned(), &[]),
            (ok(b"<html>", ""), &b"<html>"[..]),
            // It breaks off, and it is only a part.
            (ok(&second, ""), half),
            (ok(half, ""), half),
        ] {
            assert!(ask(&head, body).await.0.is_err(), "{head}");
            assert_eq!(std::fs::read(path(SERVER)).unwrap(), first);
        }
        let files = std::fs::read_dir(path(SERVER).parent().unwrap()).unwrap();
        assert_eq!(files.count(), 2, "no draft is left behind");
    }

    #[test]
    fn a_transparent_logo_stands_out_from_what_is_filled_in() {
        let filled = |shade, opacity| {
            let mut logo = RgbaImage::from_pixel(2, 1, Rgba([shade, shade, shade, opacity]));
            logo.put_pixel(1, 0, Rgba([0, 0, 0, 0]));
            ground(&mut logo);
            [logo.get_pixel(0, 0).0, logo.get_pixel(1, 0).0]
        };
        assert_eq!(filled(20, 255), [[20, 20, 20, 255], [255; 4]]);
        assert_eq!(filled(250, 255), [[250, 250, 250, 255], [0, 0, 0, 255]]);
        // Nothing at all is a white tile.
        assert_eq!(filled(0, 0), [[255; 4]; 2]);
    }

    #[tokio::test]
    async fn a_damaged_file_counts_as_none_and_is_replaced() {
        let picture = png(10);
        ask(&ok(&picture, "\r\nETag: \"one\""), &picture)
            .await
            .0
            .unwrap();
        std::fs::write(path(SERVER), &picture[..20]).unwrap();
        assert!(load(SERVER).is_none());
        let (result, request) = ask(&ok(&picture, ""), &picture).await;
        assert!(result.unwrap().is_some());
        assert!(!request.contains("if-none-match"));
        assert!(load(SERVER).is_some());
    }
}
