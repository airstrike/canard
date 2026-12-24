//! Pages of another website, to test link previews. They need no API key.

use axum::extract::{Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH, RETRY_AFTER};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};

use crate::server::Shared;
use crate::{Error, picture};

const ALMANAC: &str = r#"<!DOCTYPE html>
<html lang="en"><head>
<title>Tide tables, retyped | The Harbour Almanac</title>
<meta property="og:site_name" content="The Harbour Almanac">
<meta property="og:title" content="Tide tables, retyped">
<meta property="og:description" content="Volunteers typed up a century of tide tables, and found out what the harbour did when nobody looked.">
<meta property="og:image" content="pictures/harbour.png">
</head><body><h1>Tide tables</h1></body></html>"#;

/// One page: with full preview data, without any, with a redirect, or with
/// another special response, such as a 503.
pub async fn one(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let onward = |next: &str| {
        let page = format!(
            r#"<title>Redirecting...</title><meta http-equiv="refresh" content="0; URL='{next}'" />"#
        );
        Html(page).into_response()
    };
    Ok(match name.as_str() {
        "almanac" => Html(ALMANAC).into_response(),
        "bare" => Html("<h1>Nothing to see here</h1>").into_response(),
        "moved" => onward("almanac"),
        // These two redirect to each other.
        "circle" => onward("round"),
        "round" => onward("circle"),
        "busy" => (StatusCode::SERVICE_UNAVAILABLE, [(RETRY_AFTER, "7200")]).into_response(),
        "secret" => {
            let page = Html("<title>For your eyes</title>");
            ([(CACHE_CONTROL, "no-store")], page).into_response()
        }
        "edition" => {
            let (tag, title) = match shared.conditions().borrow().edition {
                0 | 1 => ("\"1\"", "First edition"),
                _ => ("\"2\"", "Second edition"),
            };
            if headers.get(IF_NONE_MATCH).is_some_and(|known| known == tag) {
                shared.note(format!("unchanged /pages/{name}"));
                (StatusCode::NOT_MODIFIED, [(ETAG, tag)]).into_response()
            } else {
                let page = Html(format!("<title>{title}</title>"));
                ([(ETAG, tag)], page).into_response()
            }
        }
        _ => return Err(Error::NotFound),
    })
}

/// The preview image of a page.
pub async fn picture(Path(_): Path<String>) -> impl IntoResponse {
    let picture = picture::landscape(4, 800, 420);
    ([(CONTENT_TYPE, "image/png")], picture)
}
