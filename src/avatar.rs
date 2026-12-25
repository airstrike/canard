//! The avatars of users: downloads them in a fitting size and makes them round.

use canard_client::{Client, api};
use ui::content::image;
use ui::theme;

use crate::panes::gallery::bitmap;

/// Pixel size of a decoded avatar: twice the largest size one is drawn at,
/// so it is sharp on a 2× display. Also the `?s=N` query parameter for the
/// servers that honor it (Gravatar, GitHub), which then send this size and
/// skip the resize. Zulip's own uploads arrive at 100×100.
const TARGET_PX: u32 = theme::AVATAR as u32 * 2;

/// Download an avatar and make it round. The download and the decoding have the
/// same limits as for other images.
pub async fn load(client: Client, url: String) -> Option<image::Handle> {
    let tuned = source_url(&url, TARGET_PX);
    let bytes = api::user::avatar(&client, &tuned)
        .await
        .inspect_err(|err| tracing::debug!("Failed to fetch avatar: {err}"))
        .ok()?;
    // Decoding takes long, so it runs on a thread for blocking work.
    tokio::task::spawn_blocking(move || draw(bytes))
        .await
        .ok()?
}

/// Decode a picture, bake a circular alpha mask, and return it as pixels.
/// That avoids a second decode in the renderer and lets us control the mask
/// precisely instead of relying on widget clipping.
fn draw(bytes: Vec<u8>) -> Option<image::Handle> {
    let decoded = bitmap::decode(bytes)
        .inspect_err(|err| tracing::debug!("Failed to decode avatar: {err}"))
        .ok()?;
    // Downscale to our render size with Lanczos3 when the source didn't
    // already come in at the right dimensions. Servers like Zulip serve
    // a fixed 100 px regardless of our size hint, and the renderer's bilinear
    // filter muddies a downsample at render time — doing it here
    // with a high-quality filter gives it a 1:1 source.
    let resized = if decoded.width() != TARGET_PX || decoded.height() != TARGET_PX {
        decoded.resize_exact(
            TARGET_PX,
            TARGET_PX,
            ::image::imageops::FilterType::Lanczos3,
        )
    } else {
        decoded
    };
    let rgba = resized.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut pixels = rgba.into_raw();
    apply_round_mask(&mut pixels, width, height);
    Some(image::Handle::from_rgba(width, height, pixels))
}

/// Bake a circular alpha mask into `rgba` in place using 4× coverage
/// supersampling: each pixel's alpha is multiplied by the fraction of 4
/// sub-pixel samples that land inside the inscribed circle. That gives
/// 5 distinct edge alpha values (0, 64, 128, 191, 255) instead of the
/// 2 a hard-threshold mask would produce, which reads as a smooth
/// antialiased edge even at low display resolutions.
///
/// Assumes square input (our avatar sources always are). On non-square
/// buffers the inscribed-circle radius collapses to the smaller
/// dimension, which still produces a valid (but off-center) mask.
fn apply_round_mask(rgba: &mut [u8], width: u32, height: u32) {
    let radius = (width.min(height) as f32) / 2.0;
    let cx = width as f32 / 2.0;
    let cy = height as f32 / 2.0;
    let r2 = radius * radius;
    // 4 sub-pixel sample offsets (rotated grid, staying inside the pixel).
    let offsets = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    for y in 0..height {
        for x in 0..width {
            let mut coverage = 0.0_f32;
            for (sx, sy) in offsets {
                let dx = (x as f32 + sx) - cx;
                let dy = (y as f32 + sy) - cy;
                if dx * dx + dy * dy <= r2 {
                    coverage += 0.25;
                }
            }
            let i = ((y * width + x) * 4) as usize;
            rgba[i + 3] = (rgba[i + 3] as f32 * coverage) as u8;
        }
    }
}

/// Rewrite an avatar URL to request a source sized closer to what we
/// actually render. Handles the shapes Zulip emits in `avatar_url`:
///
/// - Gravatar (`*.gravatar.com/avatar/…`): honors `?s=N` (1–2048).
/// - GitHub user avatars (`avatars.githubusercontent.com/u/…`): also
///   honors `?s=N`. Zulip's GitHub auth backend sometimes passes these
///   through directly with a tiny built-in `s=40`, which upscales
///   badly at 2×+ DPI; force it to our target.
/// - Zulip uploads (`…/user_avatars/…`): come in a 100 px default and a
///   500 px `-medium` variant. If the URL points at `-medium`, step down
///   to the default — 100 px is closer to our target than 500.
///
/// Unknown shapes fall through unchanged.
fn source_url(url: &str, target_px: u32) -> String {
    if url.contains("gravatar.com/avatar/") || url.contains("avatars.githubusercontent.com/") {
        return set_query_param(url, "s", &target_px.to_string());
    }
    if url.contains("/user_avatars/") && url.contains("-medium") {
        return url.replacen("-medium", "", 1);
    }
    url.to_string()
}

/// Set or replace a single query parameter in `url`. Minimal string
/// surgery — no full URL parse, which keeps us off the `url` crate for
/// this one-liner use case.
fn set_query_param(url: &str, key: &str, value: &str) -> String {
    let (base, query) = match url.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (url, None),
    };
    let needle = format!("{key}=");
    let mut pairs: Vec<String> = Vec::new();
    let mut replaced = false;
    if let Some(q) = query {
        for pair in q.split('&') {
            if pair.is_empty() {
                continue;
            }
            if pair.starts_with(&needle) {
                pairs.push(format!("{key}={value}"));
                replaced = true;
            } else {
                pairs.push(pair.to_string());
            }
        }
    }
    if !replaced {
        pairs.push(format!("{key}={value}"));
    }
    format!("{base}?{}", pairs.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_only_decoded_up_to_a_size() {
        let file = |width, height| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            ::image::DynamicImage::new_luma8(width, height)
                .write_to(&mut bytes, ::image::ImageFormat::Png)
                .unwrap();
            bytes.into_inner()
        };
        assert!(draw(file(100, 100)).is_some());
        assert!(draw(file(20_000, 2)).is_none());
        assert!(draw(b"no picture".to_vec()).is_none());
    }

    #[test]
    fn gravatar_sets_s_param_when_absent() {
        let out = source_url(
            "https://secure.gravatar.com/avatar/abc?d=identicon&version=1",
            64,
        );
        assert_eq!(
            out,
            "https://secure.gravatar.com/avatar/abc?d=identicon&version=1&s=64"
        );
    }

    #[test]
    fn gravatar_replaces_existing_s_param() {
        let out = source_url(
            "https://secure.gravatar.com/avatar/abc?s=500&d=identicon",
            64,
        );
        assert_eq!(
            out,
            "https://secure.gravatar.com/avatar/abc?s=64&d=identicon"
        );
    }

    #[test]
    fn gravatar_no_query_string() {
        let out = source_url("https://secure.gravatar.com/avatar/abc", 64);
        assert_eq!(out, "https://secure.gravatar.com/avatar/abc?s=64");
    }

    #[test]
    fn zulip_medium_stripped_to_default() {
        let out = source_url(
            "https://zulip.example.com/user_avatars/2/hash-medium.png?version=3",
            64,
        );
        assert_eq!(
            out,
            "https://zulip.example.com/user_avatars/2/hash.png?version=3"
        );
    }

    #[test]
    fn zulip_default_left_alone() {
        let url = "https://zulip.example.com/user_avatars/2/hash.png?version=3";
        assert_eq!(source_url(url, 64), url);
    }

    #[test]
    fn github_replaces_s_param() {
        let out = source_url("https://avatars.githubusercontent.com/u/1?s=40&v=4", 128);
        assert_eq!(out, "https://avatars.githubusercontent.com/u/1?s=128&v=4");
    }

    #[test]
    fn github_adds_s_param_when_absent() {
        let out = source_url("https://avatars.githubusercontent.com/u/1", 128);
        assert_eq!(out, "https://avatars.githubusercontent.com/u/1?s=128");
    }

    #[test]
    fn unknown_shape_passes_through() {
        let url = "https://example.com/some/avatar.png";
        assert_eq!(source_url(url, 64), url);
    }

    #[test]
    fn round_mask_zeros_corners() {
        let mut rgba = vec![255u8; 16 * 16 * 4];
        apply_round_mask(&mut rgba, 16, 16);
        // Top-left corner pixel's alpha.
        assert_eq!(rgba[3], 0);
        // Bottom-right corner pixel's alpha.
        let last = rgba.len() - 1;
        assert_eq!(rgba[last], 0);
    }

    #[test]
    fn round_mask_keeps_center_opaque() {
        let mut rgba = vec![255u8; 16 * 16 * 4];
        apply_round_mask(&mut rgba, 16, 16);
        let i = (8 * 16 + 8) * 4;
        assert_eq!(rgba[i + 3], 255);
    }

    #[test]
    fn round_mask_preserves_rgb() {
        let mut rgba: Vec<u8> = (0..16 * 16)
            .flat_map(|_| [0x12, 0x34, 0x56, 0xff])
            .collect();
        apply_round_mask(&mut rgba, 16, 16);
        for chunk in rgba.chunks(4) {
            assert_eq!(&chunk[0..3], &[0x12, 0x34, 0x56]);
        }
    }
}
