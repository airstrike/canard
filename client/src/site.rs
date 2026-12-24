//! Fetches the pages that messages link to, for link previews. Anyone can send
//! a link, so requests only go to public addresses, contain nothing about the
//! user, and download no more than a preview needs.

mod address;
pub mod caching;
mod failure;
mod head;

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE, LOCATION};
use reqwest::redirect::Policy;
use reqwest::{Response, StatusCode, Url};
use serde::{Deserialize, Serialize};
use tokio::time;

use self::address::Resolver;
use crate::api::file;
use crate::error::Error;

pub use caching::Validator;
pub use failure::Failure;

/// The `User-Agent` that sites see. It names the app and nothing about the
/// user.
const AGENT: &str = "Mozilla/5.0 (compatible; Canard)";

/// The most redirects that are followed for one page or image.
const MAX_REDIRECTS: usize = 5;

/// How many bytes of a page to read, at most, to find its `<head>`. Some sites
/// have most of a megabyte of scripts before the tags with the title and
/// description.
const LARGEST_PAGE: usize = 3 * 512 * 1024;

/// The largest image that is downloaded, in bytes.
const LARGEST_PICTURE: usize = 8 * 1024 * 1024;

const CONNECT: Duration = Duration::from_secs(5);
/// The time limit for a page, including all redirects.
const PAGE: Duration = Duration::from_secs(10);
/// The time limit for an image, including all redirects.
const PICTURE: Duration = Duration::from_secs(20);

/// The response of a site, with how long it may be cached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer<T> {
    /// The new content. `None` if it is unchanged since the version that the
    /// request named.
    pub content: Option<T>,
    pub caching: caching::Policy,
}

/// The title, description and image of a page, for its preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    /// The name of the website.
    pub site: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub picture: Option<Picture>,
}

/// The address of the preview image of a page, which can be on any host.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Picture(Url);

impl TryFrom<String> for Picture {
    type Error = &'static str;

    fn try_from(url: String) -> Result<Self, Self::Error> {
        let url = Url::parse(&url).ok();
        let url = url.filter(|url| matches!(url.scheme(), "http" | "https"));
        url.map(Self).ok_or("the picture has no address")
    }
}

impl From<Picture> for String {
    fn from(picture: Picture) -> Self {
        picture.0.into()
    }
}

impl Picture {
    /// The host that serves the image.
    pub fn host(&self) -> &str {
        self.0.host_str().unwrap_or_default()
    }

    /// The full address. Don't log it, since it reveals what the user reads.
    pub fn address(&self) -> &str {
        self.0.as_str()
    }
}

/// An HTTP client for untrusted sites. It has no credentials and no cookies,
/// and shares no connections with the [`Client`](crate::Client) of a server.
#[derive(Debug, Clone)]
pub struct Visitor(reqwest::Client);

impl Default for Visitor {
    fn default() -> Self {
        Self::new(Resolver::default())
    }
}

impl Visitor {
    /// A visitor for tests that only knows these host names. They can point to
    /// this computer, which is not allowed otherwise.
    #[cfg(any(test, feature = "testing"))]
    pub fn within(hosts: &[(&str, std::net::IpAddr)]) -> Self {
        Self::new(Resolver::within(hosts))
    }

    fn new(resolver: Resolver) -> Self {
        let client = reqwest::Client::builder()
            // Redirects are followed by `go`, which checks each address first.
            .redirect(Policy::none())
            // A proxy would look up host names itself, which skips the check in
            // the resolver.
            .no_proxy()
            .referer(false)
            .user_agent(AGENT)
            .dns_resolver(Arc::new(resolver))
            .connect_timeout(CONNECT)
            .build();
        Self(client.expect("the system has certificates, as every client needs"))
    }

    /// Fetch a page and read its preview. The page is `None` if it isn't HTML
    /// or has no title. The answer has no `content` if the page is unchanged since
    /// the version `known`.
    pub async fn page(
        &self,
        url: &Url,
        known: &Validator,
    ) -> Result<Answer<Option<Page>>, Failure> {
        let visit = async {
            let mut left = MAX_REDIRECTS;
            let mut url = url.clone();
            loop {
                let accept = "text/html,application/xhtml+xml";
                let (here, response) = self.go(url, accept, known, &mut left).await?;
                let caching = caching::Policy::read(&here, response.headers());
                if response.status() == StatusCode::NOT_MODIFIED {
                    return Ok(Answer::unchanged(caching, known));
                }
                let answer = |page| {
                    Ok(Answer {
                        content: Some(page),
                        caching,
                    })
                };
                let kind = response.headers().get(CONTENT_TYPE);
                let kind = kind.and_then(|kind| kind.to_str().ok());
                let kind = kind.unwrap_or_default().to_ascii_lowercase();
                if !["text/html", "application/xhtml+xml"]
                    .iter()
                    .any(|page| kind.starts_with(page))
                {
                    return answer(None);
                }
                let bytes = start(response).await?;
                let head = head::read(&head::decode(&bytes, &kind), &here);
                let Some(next) = head.next else {
                    return answer(head.page);
                };
                // The text of a page that only redirects is not worth showing.
                if left == 0 {
                    return answer(None);
                }
                left -= 1;
                url = next;
            }
        };
        let answer = time::timeout(PAGE, visit).await;
        answer.unwrap_or_else(|_| Err(Error::Slow.into()))
    }

    /// Download the preview image of a page. The answer has no `content` if the
    /// image is unchanged since the version `known`.
    pub async fn picture(
        &self,
        picture: &Picture,
        known: &Validator,
    ) -> Result<Answer<Vec<u8>>, Failure> {
        let visit = async {
            let mut left = MAX_REDIRECTS;
            let url = picture.0.clone();
            let (here, response) = self.go(url, "image/*", known, &mut left).await?;
            let caching = caching::Policy::read(&here, response.headers());
            if response.status() == StatusCode::NOT_MODIFIED {
                return Ok(Answer::unchanged(caching, known));
            }
            let bytes = file::read_up_to(LARGEST_PICTURE, response).await?;
            Ok(Answer {
                content: Some(bytes),
                caching,
            })
        };
        let answer = time::timeout(PICTURE, visit).await;
        answer.unwrap_or_else(|_| Err(Error::Slow.into()))
    }

    /// Request an address and follow its redirects, at most `left` of them.
    /// Returns the final address with its response.
    async fn go(
        &self,
        mut url: Url,
        accept: &str,
        known: &Validator,
        left: &mut usize,
    ) -> Result<(Url, Response), Failure> {
        loop {
            if !address::is_allowed(&url) {
                return Err(Error::Private.into());
            }
            let request = self.0.get(url.clone()).header(ACCEPT, accept);
            let response = request.headers(known.condition(&url)).send().await?;
            let status = response.status();
            let is_same = status == StatusCode::NOT_MODIFIED && known.is_of(&url);
            if status.is_success() || is_same {
                return Ok((url, response));
            }
            let next = response.headers().get(LOCATION);
            let next = next.and_then(|next| url.join(next.to_str().ok()?).ok());
            match next {
                Some(next) if status.is_redirection() && *left > 0 => url = next,
                _ => {
                    return Err(Failure {
                        error: Error::Status(status),
                        delay: caching::delay(response.headers()),
                    });
                }
            }
            *left -= 1;
        }
    }
}

impl<T> Answer<T> {
    /// An answer for content that is unchanged. If the site didn't repeat the
    /// version in its response, the `known` one is kept.
    fn unchanged(mut caching: caching::Policy, known: &Validator) -> Self {
        if caching.validator.is_empty() {
            caching.validator = known.clone();
        }
        Self {
            content: None,
            caching,
        }
    }
}

/// Read a page up to the end of its `<head>`, or up to [`LARGEST_PAGE`] bytes.
async fn start(mut response: Response) -> reqwest::Result<Vec<u8>> {
    const END: &[u8] = b"</head";

    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        // The closing tag can be split across two chunks.
        let from = bytes.len().saturating_sub(END.len());
        let room = LARGEST_PAGE - bytes.len();
        bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
        let is_over = bytes[from..]
            .windows(END.len())
            .any(|part| part.eq_ignore_ascii_case(END));
        if is_over || bytes.len() >= LARGEST_PAGE {
            break;
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    const HOME: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

    /// Start a site that gives these answers, one per request. Returns its
    /// port, and a task that ends with the requests it received.
    async fn site(answers: Vec<Vec<u8>>) -> (u16, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind((HOME, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = tokio::spawn(async move {
            let mut requests = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = vec![0; 4096];
                let length = stream.read(&mut request).await.unwrap();
                requests.push(String::from_utf8_lossy(&request[..length]).to_lowercase());
                // Writing fails if the visitor closes the connection early.
                let _ = stream.write_all(&answer).await;
            }
            requests
        });
        (port, served)
    }

    fn answer(head: &str, body: &[u8]) -> Vec<u8> {
        let head = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
        [head.as_bytes(), body].concat()
    }

    fn page(body: &str) -> Vec<u8> {
        answer("200 OK\r\nContent-Type: text/html", body.as_bytes())
    }

    fn visitor() -> Visitor {
        Visitor::within(&[("pages.example", HOME), ("other.example", HOME)])
    }

    /// Fetch a page without a known version.
    async fn visit(visitor: &Visitor, url: &Url) -> Result<Option<Page>, Error> {
        let answer = visitor.page(url, &Validator::default()).await;
        let answer = answer.map_err(|failure| failure.error)?;
        Ok(answer.content.unwrap())
    }

    /// Download an image without a known version.
    async fn download(visitor: &Visitor, picture: &Picture) -> Result<Vec<u8>, Error> {
        let answer = visitor.picture(picture, &Validator::default()).await;
        let answer = answer.map_err(|failure| failure.error)?;
        Ok(answer.content.unwrap())
    }

    fn url(port: u16, path: &str) -> Url {
        Url::parse(&format!("http://pages.example:{port}{path}")).unwrap()
    }

    #[tokio::test]
    async fn a_visit_follows_a_redirect_and_sends_no_personal_data() {
        let (there, second) = site(vec![page("<title>Tides</title></head>")]).await;
        let moved =
            format!("302 Found\r\nSet-Cookie: a=b\r\nLocation: http://other.example:{there}/b");
        let (port, first) = site(vec![answer(&moved, b"")]).await;
        let found = visit(&visitor(), &url(port, "/a?b=1")).await.unwrap();
        assert_eq!(found.unwrap().title, "Tides");
        let requests = [first.await.unwrap(), second.await.unwrap()].concat();
        assert!(requests[0].starts_with("get /a?b=1 "));
        for request in requests {
            for header in ["authorization", "cookie", "referer"] {
                assert!(!request.contains(header), "{request}");
            }
            assert!(request.contains("user-agent: mozilla/5.0 (compatible; canard)\r\n"));
        }
    }

    #[tokio::test]
    async fn a_visit_never_goes_to_this_computer_or_its_network() {
        // This site runs, so only the check can stop the visit.
        let (port, _served) = site(vec![page("<title>Secret</title>")]).await;
        for host in ["127.0.0.1", "[::1]", "[::ffff:127.0.0.1]", "2130706433"] {
            let url = Url::parse(&format!("http://{host}:{port}/")).unwrap();
            let refused = visit(&Visitor::default(), &url).await;
            assert!(matches!(refused, Err(Error::Private)), "{host}");
        }
        // `localhost` passes the check of the address, and is stopped by the
        // resolver.
        let url = Url::parse(&format!("http://localhost:{port}/")).unwrap();
        let refused = visit(&Visitor::default(), &url).await;
        assert!(refused.unwrap_err().is_unreachable());
        let picture = Picture(url);
        let refused = download(&Visitor::default(), &picture).await;
        assert!(refused.unwrap_err().is_unreachable());
    }

    #[tokio::test]
    async fn a_redirect_to_a_private_address_is_refused() {
        let (secret, _served) = site(vec![page("<title>Secret</title>")]).await;
        for next in [
            format!("http://127.0.0.1:{secret}/"),
            format!("//[::1]:{secret}/"),
            "file:///etc/hosts".to_owned(),
            format!("http://me:key@other.example:{secret}/"),
        ] {
            let moved = answer(&format!("301 Moved\r\nLocation: {next}"), b"");
            let (port, _served) = site(vec![moved.clone(), moved]).await;
            let refused = visit(&visitor(), &url(port, "/")).await;
            assert!(matches!(refused, Err(Error::Private)), "{next}");
            let refused = download(&visitor(), &Picture(url(port, "/"))).await;
            assert!(matches!(refused, Err(Error::Private)), "{next}");
        }
    }

    #[tokio::test]
    async fn a_visit_ends_after_a_few_redirects() {
        let again = answer("302 Found\r\nLocation: /again", b"");
        let (port, served) = site(vec![again; MAX_REDIRECTS + 1]).await;
        let refused = visit(&visitor(), &url(port, "/")).await;
        assert!(matches!(refused, Err(Error::Status(_))));
        assert_eq!(served.await.unwrap().len(), MAX_REDIRECTS + 1);
    }

    /// A page that redirects with a `<meta http-equiv="refresh">` tag.
    fn onward(next: &str) -> Vec<u8> {
        page(&format!(
            "<title>Redirecting...</title><meta http-equiv=refresh content=\"0; URL='{next}'\">"
        ))
    }

    #[tokio::test]
    async fn a_page_with_a_refresh_shows_the_page_it_points_to() {
        let (there, _served) = site(vec![page("<title>Tides</title>")]).await;
        let answers = vec![
            onward("/b"),
            onward(&format!("http://other.example:{there}/")),
        ];
        let (port, served) = site(answers).await;
        let found = visit(&visitor(), &url(port, "/a")).await.unwrap();
        assert_eq!(found.unwrap().title, "Tides");
        assert!(served.await.unwrap()[1].starts_with("get /b "));

        // The last page has no title.
        let (port, _served) = site(vec![onward("/b"), page("<p>Hello</p>")]).await;
        assert_eq!(visit(&visitor(), &url(port, "/a")).await.unwrap(), None);
    }

    #[tokio::test]
    async fn both_kinds_of_redirects_count_together_and_a_loop_shows_nothing() {
        let moved = answer("302 Found\r\nLocation: /a", b"");
        let answers = [onward("/b"), moved].into_iter().cycle();
        let answers = answers.take(MAX_REDIRECTS + 1).collect();
        let (port, served) = site(answers).await;
        assert!(visit(&visitor(), &url(port, "/a")).await.is_err());
        assert_eq!(served.await.unwrap().len(), MAX_REDIRECTS + 1);

        let answers = [onward("/b"), onward("/a")].into_iter().cycle();
        let answers = answers.take(MAX_REDIRECTS + 1).collect();
        let (port, served) = site(answers).await;
        assert_eq!(visit(&visitor(), &url(port, "/a")).await.unwrap(), None);
        assert_eq!(served.await.unwrap().len(), MAX_REDIRECTS + 1);
    }

    #[tokio::test]
    async fn a_refresh_to_a_private_address_is_refused() {
        let (secret, _served) = site(vec![page("<title>Secret</title>")]).await;
        for next in [
            format!("http://127.0.0.1:{secret}/"),
            format!("//[::1]:{secret}/"),
            "file:///etc/hosts".to_owned(),
            "javascript:alert(1)".to_owned(),
            format!("http://me:key@other.example:{secret}/"),
        ] {
            let (port, _served) = site(vec![onward(&next)]).await;
            let refused = visit(&visitor(), &url(port, "/")).await;
            assert!(matches!(refused, Err(Error::Private)), "{next}");
        }
        let (port, _served) = site(vec![onward(&format!("http://localhost:{secret}/"))]).await;
        let refused = visit(&visitor(), &url(port, "/")).await;
        assert!(refused.unwrap_err().is_unreachable());
    }

    #[tokio::test]
    async fn only_the_start_of_a_page_is_read() {
        let long = "x".repeat(2 * LARGEST_PAGE);
        let late = format!("<style>{long}</style><title>Late</title>");
        let early = format!("<title>Early</title></HEAD><body>{long}");
        let (port, _served) = site(vec![page(&late), page(&early)]).await;
        assert_eq!(visit(&visitor(), &url(port, "/")).await.unwrap(), None);
        let found = visit(&visitor(), &url(port, "/")).await.unwrap();
        assert_eq!(found.unwrap().title, "Early");
    }

    #[tokio::test]
    async fn a_title_after_long_scripts_is_found() {
        let script = "x".repeat(900 * 1024);
        let html = format!(
            r#"<head><script>{script}</script><meta property="og:title" content="Tides"></head>"#
        );
        let (port, _served) = site(vec![page(&html)]).await;
        let found = visit(&visitor(), &url(port, "/")).await.unwrap();
        assert_eq!(found.unwrap().title, "Tides");
    }

    #[tokio::test]
    async fn other_files_than_pages_have_no_preview() {
        let body = b"<title>A</title>";
        let answers = vec![
            answer("200 OK\r\nContent-Type: application/json", body),
            answer("200 OK", body),
            answer("404 Not Found\r\nContent-Type: text/html", body),
        ];
        let (port, _served) = site(answers).await;
        assert_eq!(visit(&visitor(), &url(port, "/")).await.unwrap(), None);
        assert_eq!(visit(&visitor(), &url(port, "/")).await.unwrap(), None);
        let missing = visit(&visitor(), &url(port, "/")).await;
        assert!(matches!(missing, Err(Error::Status(_))));
    }

    #[tokio::test]
    async fn a_picture_has_a_largest_size() {
        let large = vec![0; LARGEST_PICTURE + 1];
        let answers = vec![answer("200 OK", b"meow"), answer("200 OK", &large)];
        let (port, _served) = site(answers).await;
        let picture = Picture(url(port, "/cat.png"));
        assert_eq!(download(&visitor(), &picture).await.unwrap(), b"meow");
        let refused = download(&visitor(), &picture).await;
        assert!(matches!(refused, Err(Error::TooLarge)));
    }

    #[tokio::test]
    async fn a_site_that_does_not_respond_times_out() {
        let listener = TcpListener::bind((HOME, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let url = url(port, "/");
        let visitor = visitor();
        let silence = async {
            let (_stream, _) = listener.accept().await.unwrap();
            // With a paused clock, tokio skips ahead to the next timer, so the
            // test doesn't wait.
            time::pause();
            std::future::pending::<()>().await;
        };
        let gave_up = tokio::select! {
            result = visit(&visitor, &url) => matches!(result, Err(Error::Slow)),
            () = silence => false,
        };
        assert!(gave_up);
    }

    #[tokio::test]
    async fn a_page_that_did_not_change_is_not_sent_again() {
        let tagged = "200 OK\r\nContent-Type: text/html\r\nETag: \"one\"";
        let answers = vec![
            answer("302 Found\r\nLocation: /b", b""),
            answer(tagged, b"<title>Tides</title>"),
            answer("302 Found\r\nLocation: /b", b""),
            answer("304 Not Modified\r\nCache-Control: max-age=60", b""),
            answer("302 Found\r\nLocation: /c", b""),
            page("<title>Moon</title>"),
        ];
        let (port, served) = site(answers).await;
        let page = url(port, "/a");
        let first = visitor().page(&page, &Validator::default()).await.unwrap();
        let known = first.caching.validator;
        let second = visitor().page(&page, &known).await.unwrap();
        assert_eq!(second.content, None);
        assert_eq!(second.caching.lifetime, Some(Duration::from_secs(60)));
        // The response had no `ETag`, so the known version is kept.
        assert_eq!(second.caching.validator, known);
        let third = visitor().page(&page, &known).await.unwrap();
        assert_eq!(third.content.unwrap().unwrap().title, "Moon");
        // The known version is only sent to `/b`, where it came from.
        let requests = served.await.unwrap();
        let requests: Vec<bool> = requests
            .iter()
            .map(|request| request.contains("if-none-match: \"one\""))
            .collect();
        assert_eq!(requests, [false, false, false, true, false, false]);
    }

    #[tokio::test]
    async fn a_picture_that_did_not_change_is_not_sent_again() {
        let date = "Mon, 01 Dec 2025 08:00:00 GMT";
        let dated = format!("200 OK\r\nLast-Modified: {date}");
        let unchanged = answer("304 Not Modified", b"");
        let answers = vec![answer(&dated, b"meow"), unchanged.clone(), unchanged];
        let (port, _served) = site(answers).await;
        let picture = Picture(url(port, "/cat.png"));
        let visitor = visitor();
        let new = Validator::default();
        let first = visitor.picture(&picture, &new).await.unwrap();
        assert_eq!(first.content.as_deref(), Some(&b"meow"[..]));
        let known = first.caching.validator;
        assert_eq!(
            visitor.picture(&picture, &known).await.unwrap().content,
            None
        );
        // A "304 Not Modified" is an error if the request named no version.
        assert!(visitor.picture(&picture, &new).await.is_err());
    }

    #[tokio::test]
    async fn a_failing_site_can_set_the_time_of_the_next_visit() {
        let answers = vec![
            answer("503 Service Unavailable\r\nRetry-After: 90", b""),
            answer("404 Not Found", b""),
        ];
        let (port, _served) = site(answers).await;
        let (visitor, page, new) = (visitor(), url(port, "/"), Validator::default());
        let busy = visitor.page(&page, &new).await.unwrap_err();
        assert_eq!(busy.delay, Some(Duration::from_secs(90)));
        assert!(busy.is_passing());
        let failure = visitor.page(&page, &new).await.unwrap_err();
        assert!(failure.delay.is_none() && !failure.is_passing());
    }

    #[test]
    fn a_saved_picture_has_a_public_address() {
        let kept = |url: &str| serde_json::from_value::<Picture>(url.into());
        let link = "https://a.example/b.png?c=1";
        let picture = kept(link).unwrap();
        assert_eq!(picture.address(), link);
        assert_eq!(serde_json::to_value(picture).unwrap(), link);
        assert!(kept("file:///etc/hosts").is_err() && kept("b.png").is_err());
    }
}
