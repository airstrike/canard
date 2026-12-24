//! Uploading and downloading the files in messages.

use serde::Deserialize;

use crate::api::file;
use crate::error::{self, Error};
use crate::{preview, response, timeout, upload, zulip};

/// The size and format of thumbnails to request. A server that doesn't have it
/// responds with the closest one.
const THUMBNAIL: &str = "840x560.webp";

/// The address of an uploaded file, from the response.
///
/// Newer Zulip servers populate `url`; older servers populate `uri`.
/// Exactly one of the two will be set on success.
#[derive(Debug, Deserialize)]
struct Location {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    uri: Option<String>,
}

/// Upload arbitrary file bytes to Zulip's `/api/v1/user_uploads`.
///
/// Returns the server-internal URL (e.g. `"/user_uploads/123/ab/cd/paste-1.png"`)
/// suitable for embedding in a markdown link: `[filename](<url>)`.
pub async fn post(client: &zulip::Client, filename: &str, bytes: Vec<u8>) -> error::Result<String> {
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(filename.to_string())
        .mime_str("image/png")?;
    let form = reqwest::multipart::Form::new().part("filename", part);

    let request = client.post("/api/v1/user_uploads").multipart(form);
    let request = request.timeout(timeout::UPLOAD);
    let location: Location = response::read(request).await?;
    location
        .url
        .or(location.uri)
        .ok_or(Error::Missing("address"))
}

/// Download a thumbnail of an uploaded image. Servers before Zulip 9 have none.
///
/// Like other uploaded files, it is requested from its normal address with the
/// credentials of the account. Zulip's own apps rely on that too.
pub async fn thumbnail(client: &zulip::Client, path: &upload::Path) -> error::Result<Vec<u8>> {
    let path = format!("/user_uploads/thumbnail/{}/{THUMBNAIL}", path.as_str());
    file::read(client.get_direct(&path).send().await?).await
}

/// Download an uploaded image in its original size. The server responds with a
/// temporary address that works for a minute and needs no credentials.
pub async fn original(client: &zulip::Client, path: &upload::Path) -> error::Result<Vec<u8>> {
    let request = client.get_direct(&format!("/api/v1/user_uploads/{}", path.as_str()));
    let location: Location = response::read(request).await?;
    let url = location.url.ok_or(Error::Missing("address"))?;
    file::anonymous(client, &url).await
}

/// Download the server's copy of an image from another site. The request has no
/// credentials and follows no redirects, so the other site isn't contacted.
pub async fn external(
    client: &zulip::Client,
    picture: &preview::Picture,
) -> error::Result<Vec<u8>> {
    let request = client.get_anonymous_direct(picture.url().clone());
    file::read(request.send().await?).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn listen() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        (listener, address)
    }

    /// Answer one request with `head` and `body`. Returns the request.
    async fn answer(listener: &TcpListener, head: &str, body: &str) -> String {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = vec![0; 4096];
        let length = stream.read(&mut request).await.unwrap();
        let head = format!(
            "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        String::from_utf8_lossy(&request[..length]).to_lowercase()
    }

    fn cat(server: &str) -> upload::Path {
        upload::Path::parse(server, "/user_uploads/2/cat.png").unwrap()
    }

    #[tokio::test]
    async fn credentials_do_not_follow_a_redirect() {
        let (home, server) = listen().await;
        let (away, elsewhere) = listen().await;
        let client = zulip::Client::new(&server, "me@example.com", "key");
        let head = format!("302 Found\r\nLocation: {elsewhere}/cat.png");
        for asks_for_original in [false, true] {
            let path = cat(&server);
            let download = async {
                if asks_for_original {
                    original(&client, &path).await
                } else {
                    thumbnail(&client, &path).await
                }
            };
            let (result, request) = tokio::join!(download, answer(&home, &head, ""));
            assert!(result.is_err());
            assert!(request.contains("authorization: basic"));
        }
        let visit = tokio::time::timeout(std::time::Duration::from_millis(50), away.accept());
        assert!(visit.await.is_err(), "nobody went there");
    }

    #[tokio::test]
    async fn a_file_name_is_requested_as_it_is_written_in_its_link() {
        let (home, server) = listen().await;
        let client = zulip::Client::new(&server, "me@example.com", "key");
        let name = "2/ab/a%20caf%c3%a9%20%231%25.png";
        let path = upload::Path::parse(&server, &format!("/user_uploads/{name}")).unwrap();
        let head = "404 Not Found";
        let (_, small) = tokio::join!(thumbnail(&client, &path), answer(&home, head, ""));
        let start = format!("get /user_uploads/thumbnail/{name}/{THUMBNAIL} ");
        assert!(small.starts_with(&start), "{small}");
        let (_, whole) = tokio::join!(original(&client, &path), answer(&home, head, ""));
        let start = format!("get /api/v1/user_uploads/{name} ");
        assert!(whole.starts_with(&start), "{whole}");
    }

    #[tokio::test]
    async fn an_original_is_downloaded_without_credentials() {
        let (home, server) = listen().await;
        let (away, elsewhere) = listen().await;
        let client = zulip::Client::new(&server, "me@example.com", "key");
        let url = format!(r#"{{"result":"success","msg":"","url":"{elsewhere}/cat.png?token=1"}}"#);
        let path = cat(&server);
        let (result, request, download) = tokio::join!(
            original(&client, &path),
            answer(&home, "200 OK", &url),
            answer(&away, "200 OK", "meow"),
        );
        assert_eq!(result.unwrap(), b"meow");
        assert!(request.contains("authorization: basic"));
        assert!(download.starts_with("get /cat.png?token=1"));
        assert!(!download.contains("authorization"));
    }
}
