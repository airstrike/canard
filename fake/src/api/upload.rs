//! Uploaded files, thumbnails and pictures.

use axum::extract::{FromRequestParts, Multipart, Path, Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::caller::Caller;
use crate::fields::Fields;
use crate::organization::now;
use crate::reply::Reply;
use crate::server::Shared;
use crate::{Error, picture};

/// Store an uploaded file.
pub async fn post(
    State(shared): State<Shared>,
    _: Caller,
    mut form: Multipart,
) -> Result<Reply, Error> {
    let field = form
        .next_field()
        .await
        .map_err(|error| Error::bad(error.to_string()))?
        .ok_or_else(|| Error::bad("You must specify a file to upload"))?;
    let name: String = field
        .file_name()
        .unwrap_or("file")
        .chars()
        .map(|letter| match letter {
            letter if letter.is_alphanumeric() || "._-".contains(letter) => letter,
            _ => '-',
        })
        .collect();
    let bytes = field
        .bytes()
        .await
        .map_err(|error| Error::bad(error.to_string()))?;
    let url = shared.change(|organization| {
        let path = format!("2/{:02x}/{}/{name}", organization.files.len(), now());
        organization.files.insert(path.clone(), bytes.to_vec());
        format!("/user_uploads/{path}")
    });
    Ok(json!({"url": url, "uri": url, "filename": name}).into())
}

/// Create a temporary address for a file, which works without an API key.
pub async fn link(
    State(shared): State<Shared>,
    _: Caller,
    Path((realm, path)): Path<(String, String)>,
) -> Result<Reply, Error> {
    let path = format!("{realm}/{path}");
    shared.change(|organization| {
        if !organization.files.contains_key(&path) {
            return Err(Error::NotFound);
        }
        let name = path.rsplit('/').next().unwrap_or_default();
        let url = format!(
            "/user_uploads/temporary/{}/{name}",
            organization.links.len()
        );
        organization.links.push(path.clone());
        Ok(json!({"url": url}).into())
    })
}

/// A file, by a temporary address from [`link`].
pub async fn temporary(
    State(shared): State<Shared>,
    Path((token, _)): Path<(usize, String)>,
) -> Result<Response, Error> {
    let path = shared
        .read(|organization| organization.links.get(token).cloned())
        .ok_or_else(|| Error::bad("Invalid token"))?;
    serve(&shared, &path)
}

/// A thumbnail of a picture. It needs the caller's credentials.
pub async fn thumbnail(
    State(shared): State<Shared>,
    _: Caller,
    Path((realm, path)): Path<(String, String)>,
) -> Result<Response, Error> {
    const WIDTH: u32 = 840;
    const HEIGHT: u32 = 560;

    let path = path.rsplit_once('/').map_or("", |(path, _format)| path);
    let bytes = shared
        .read(|organization| organization.files.get(&format!("{realm}/{path}")).cloned())
        .ok_or(Error::NotFound)?;
    let small = picture::shrink(&bytes, WIDTH, HEIGHT).ok_or(Error::NotFound)?;
    Ok(([(CONTENT_TYPE, "image/png")], small).into_response())
}

/// A file. It needs the caller's API key, as credentials or in the address.
pub async fn file(
    State(shared): State<Shared>,
    Path((realm, path)): Path<(String, String)>,
    request: Request,
) -> Result<Response, Error> {
    let key = Fields::parse(request.uri().query().unwrap_or_default()).text("api_key");
    let is_known = shared.read(|organization| {
        organization
            .people
            .iter()
            .any(|person| Some(person.api_key()) == key)
    });
    if !is_known {
        let (mut parts, _) = request.into_parts();
        Caller::from_request_parts(&mut parts, &shared).await?;
    }
    serve(&shared, &format!("{realm}/{path}"))
}

/// The server's copy of a picture from another website. It needs no
/// credentials.
pub async fn external(
    State(shared): State<Shared>,
    Path((_, name)): Path<(String, String)>,
) -> Result<Response, Error> {
    serve(&shared, &format!("2/seed/{name}"))
}

fn serve(shared: &Shared, path: &str) -> Result<Response, Error> {
    let bytes = shared
        .read(|organization| organization.files.get(path).cloned())
        .ok_or(Error::NotFound)?;
    let kind = match path.rsplit('.').next() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("txt" | "csv" | "md") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    Ok(([(CONTENT_TYPE, kind)], bytes).into_response())
}

/// The picture of the `:zulip:` emoji, the only custom emoji that comes with
/// Zulip.
pub async fn zulip() -> Response {
    ([(CONTENT_TYPE, "image/png")], picture::badge(5, 64)).into_response()
}

/// An avatar, a custom emoji or the organization's icon. They need no
/// credentials.
pub async fn picture(
    State(shared): State<Shared>,
    Path((_, path)): Path<(String, String)>,
) -> Result<Response, Error> {
    let name = path
        .rsplit('/')
        .next()
        .and_then(|file| file.split('.').next())
        .unwrap_or_default();
    let bytes = if path.starts_with("realm/") {
        let seed = shared.read(|organization| organization.name.len());
        picture::badge(seed as i64, 200)
    } else {
        let id = name
            .trim_end_matches("-medium")
            .parse()
            .map_err(|_| Error::NotFound)?;
        if path.starts_with("emoji/") {
            picture::badge(id, 64)
        } else {
            picture::portrait(id, 100)
        }
    };
    let headers = [(CONTENT_TYPE, "image/png"), (CACHE_CONTROL, "max-age=3600")];
    Ok((headers, bytes).into_response())
}

/// The picture of a community on the page of communities.
pub async fn community(Path(name): Path<String>) -> Result<Response, Error> {
    let seed = name.strip_suffix(".png").and_then(|it| it.parse().ok());
    let seed = seed.ok_or(Error::NotFound)?;
    Ok(([(CONTENT_TYPE, "image/png")], picture::badge(seed, 200)).into_response())
}
