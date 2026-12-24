//! Link previews in rendered messages. The server fetches the pages and their
//! images, so the app doesn't contact other sites for these.

use reqwest::Url;

use crate::{address, upload};

/// The host where Zulip Cloud serves its copies of images from other sites.
const CLOUD: &str = "uploads.zulipusercontent.net";

/// The preview of a link to a page, an image or a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// The address of the linked page.
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub picture: Option<Picture>,
    pub is_video: bool,
}

/// The address of the server's copy of an image from another site.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Picture(Url);

impl Picture {
    /// Parse the address of an image in a message. `None` if it isn't a copy on
    /// `server` or on Zulip Cloud, because loading it from any other host would
    /// reveal to that host who reads the message.
    fn parse(server: &str, link: &str) -> Option<Self> {
        let home = address::resolve(server, "/")?;
        let url = address::resolve(server, link)?;
        let is_copy = if url.origin() == home.origin() {
            url.path().starts_with("/external_content/")
        } else {
            url.scheme() == "https" && url.host_str() == Some(CLOUD) && url.port().is_none()
        };
        let is_plain = url.username().is_empty() && url.password().is_none();
        (is_copy && is_plain).then_some(Self(url))
    }

    /// The host that serves the copy.
    pub fn host(&self) -> &str {
        self.0.host_str().unwrap_or_default()
    }

    pub(crate) fn url(&self) -> &Url {
        &self.0
    }
}

/// The link previews in a message that `server` rendered as HTML. Uploaded
/// files are left out, since they are read from the content of the message.
pub fn parse(server: &str, html: &str) -> Vec<Preview> {
    const PAGE: &str = "message_embed";
    const FILE: &str = "message_inline_image";

    let mut previews = Vec::new();
    // The HTML is split at each `<div `. A preview ends where the next one
    // starts.
    let blocks: Vec<&str> = html.split("<div ").skip(1).collect();
    let mut rest = blocks.as_slice();
    while let Some((block, after)) = rest.split_first() {
        rest = after;
        let kinds = attribute(block, "class").unwrap_or_default();
        let is = |kind: &str| kinds.split_whitespace().any(|it| it == kind);
        if is(PAGE) {
            // The title and the description are in the `<div>`s that follow.
            let mut preview = Preview {
                url: String::new(),
                title: None,
                description: None,
                picture: None,
                is_video: false,
            };
            preview.read(server, block);
            while let Some((part, after)) = rest.split_first() {
                let kind = attribute(part, "class").unwrap_or_default();
                match kind.as_str() {
                    "data-container" => {}
                    "message_embed_title" => {
                        preview.title = words(part);
                        if let Some(url) = anchor(part).and_then(|it| attribute(it, "href")) {
                            preview.url = url;
                        }
                    }
                    "message_embed_description" => preview.description = words(part),
                    _ => break,
                }
                rest = after;
            }
            previews.push(preview);
        } else if is(FILE) {
            let Some(link) = anchor(block) else { continue };
            let url = attribute(link, "href").unwrap_or_default();
            if upload::Path::parse(server, &url).is_some() {
                continue;
            }
            let picture = block.split("<img ").nth(1);
            let picture = picture
                .and_then(|tag| attribute(tag, "src"))
                .and_then(|link| Picture::parse(server, &link));
            previews.push(Preview {
                url,
                title: attribute(link, "title").filter(|title| !title.is_empty()),
                description: None,
                picture,
                is_video: ["youtube-video", "vimeo-video", "embed-video"]
                    .iter()
                    .chain(&["message_inline_video"])
                    .any(|kind| is(kind)),
            });
        }
    }
    previews.retain(|preview| {
        let is_web = Url::parse(&preview.url).is_ok_and(|url| url.scheme().starts_with("http"));
        is_web && (preview.title.is_some() || preview.picture.is_some())
    });
    previews
}

impl Preview {
    /// Read the address of the page and of its image.
    fn read(&mut self, server: &str, block: &str) {
        let Some(tag) = anchor(block) else { return };
        self.url = attribute(tag, "href").unwrap_or_default();
        let style = attribute(tag, "style").unwrap_or_default();
        let link = style
            .split_once("url(")
            .and_then(|(_, rest)| rest.rsplit_once(')'))
            .map(|(link, _)| link.trim_matches(['"', '\'']).replace('\\', ""));
        self.picture = link.and_then(|link| Picture::parse(server, &link));
    }
}

/// The first `<a>` tag of a block, starting at its attributes.
fn anchor(block: &str) -> Option<&str> {
    block.split("<a ").nth(1)
}

/// The value of an attribute. `rest` starts at the attributes of a tag.
pub(crate) fn attribute(rest: &str, name: &str) -> Option<String> {
    let mut rest = rest.trim_start();
    while !rest.is_empty() && !rest.starts_with(['>', '/']) {
        let end = rest.find(['=', '>', ' '])?;
        let key = &rest[..end];
        if !rest[end..].starts_with('=') {
            rest = rest[end..].trim_start();
            continue;
        }
        let value = &rest[end + 1..];
        let quote = value.chars().next().filter(|it| "\"'".contains(*it))?;
        let (value, after) = value[1..].split_once(quote)?;
        if key == name {
            return Some(unescape(value));
        }
        rest = after.trim_start();
    }
    None
}

/// The text of a title or a description, up to the closing `</div>`. Many pages
/// already escape their text, and Zulip escapes it again, as in
/// `Metal&amp;#39;s`, so it is unescaped twice.
fn words(block: &str) -> Option<String> {
    let (_, inside) = block.split_once('>')?;
    let inside = inside.split("</div>").next()?;
    let mut text = String::new();
    for (index, part) in inside.split('<').enumerate() {
        let after = part.split_once('>').map_or("", |(_, after)| after);
        text.push_str(if index == 0 { part } else { after });
    }
    let text = unescape(&unescape(&text));
    let words: Vec<&str> = text.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// Replace character references such as `&amp;` with their characters.
pub(crate) fn unescape(text: &str) -> String {
    /// The most bytes between the `&` and the `;` of a reference.
    const LONGEST: usize = 10;

    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let name = after.split_once(';').filter(|(it, _)| it.len() <= LONGEST);
        let character = name.and_then(|(name, _)| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('\u{2013}'),
            "mdash" => Some('\u{2014}'),
            "lsquo" => Some('\u{2018}'),
            "rsquo" => Some('\u{2019}'),
            "ldquo" => Some('\u{201c}'),
            "rdquo" => Some('\u{201d}'),
            "bull" => Some('\u{2022}'),
            "hellip" => Some('\u{2026}'),
            "middot" => Some('\u{b7}'),
            "laquo" => Some('\u{ab}'),
            "raquo" => Some('\u{bb}'),
            "copy" => Some('\u{a9}'),
            "reg" => Some('\u{ae}'),
            "trade" => Some('\u{2122}'),
            _ => {
                let digits = name.strip_prefix('#')?;
                let code = match digits.strip_prefix(['x', 'X']) {
                    Some(digits) => u32::from_str_radix(digits, 16),
                    None => digits.parse(),
                };
                code.ok().and_then(char::from_u32)
            }
        });
        match (character, name) {
            (Some(character), Some((_, after))) => {
                out.push(character);
                rest = after;
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "https://chat.example.com";

    #[test]
    fn a_page_has_a_title_a_description_and_a_picture_from_the_server() {
        let html = r#"<p><a href="https://a.example/?b=1&amp;c=2">it</a></p>
<div class="message_embed"><a class="message_embed_image" href="https://a.example/?b=1&amp;c=2" style='background-image: url("/external_content/ab/cd")'></a><div class="data-container"><div class="message_embed_title"><a href="https://a.example/?b=1&amp;c=2" title="Tom &amp; Ann">Tom &amp; Ann&#39;s <b>page</b></a></div><div class="message_embed_description">1 &lt; 2
and more</div></div></div><p>after</p>"#;
        let [page] = &parse(SERVER, html)[..] else {
            panic!("one page");
        };
        assert_eq!(page.url, "https://a.example/?b=1&c=2");
        assert_eq!(page.title.as_deref(), Some("Tom & Ann's page"));
        assert_eq!(page.description.as_deref(), Some("1 < 2 and more"));
        let picture = page.picture.as_ref().unwrap();
        assert_eq!(
            picture.url().as_str(),
            "https://chat.example.com/external_content/ab/cd"
        );
    }

    #[test]
    fn words_that_the_page_itself_escaped_are_read_too() {
        let html = r#"<div class="message_embed"><div class="data-container"><div class="message_embed_title"><a href="https://a.example/?b=1&amp;amp=2">Metal&amp;#39;s &amp;amp; more</a></div><div class="message_embed_description">It isn&amp;#x27;t 1 &amp;lt; 2</div></div></div>"#;
        let page = &parse(SERVER, html)[0];
        assert_eq!(page.title.as_deref(), Some("Metal's & more"));
        assert_eq!(page.description.as_deref(), Some("It isn't 1 < 2"));
        // Only titles and descriptions are unescaped twice.
        assert_eq!(page.url, "https://a.example/?b=1&amp=2");
        assert_eq!(unescape("&amp;lt;"), "&lt;");
    }

    #[test]
    fn a_quote_in_a_style_can_be_escaped() {
        let html = r#"<div class="message_embed"><a class="message_embed_image" href="https://a.example/" style="background-image: url(&quot;https://uploads.zulipusercontent.net/ab/cd&quot;)"></a><div class="data-container"><div class="message_embed_title"><a href="https://a.example/">A</a></div></div></div>"#;
        assert!(parse(SERVER, html)[0].picture.is_some());
    }

    #[test]
    fn nobody_goes_to_the_linked_site_for_a_picture() {
        let picture = |link| Picture::parse(SERVER, link).is_some();
        assert!(picture("/external_content/ab/cd"));
        assert!(picture("https://uploads.zulipusercontent.net/ab/cd"));
        for link in [
            "https://a.example/cat.png",
            "https://a.example/external_content/ab/cd",
            "http://uploads.zulipusercontent.net/ab/cd",
            "https://uploads.zulipusercontent.net.a.example/ab/cd",
            "https://me@uploads.zulipusercontent.net/ab/cd",
            "/external_content/../api/v1/users",
            "//a.example/external_content/ab",
            "data:image/png;base64,AAAA",
        ] {
            assert!(!picture(link), "{link}");
        }
    }

    #[test]
    fn linked_pictures_and_videos_are_known_and_uploads_left_out() {
        let html = r#"<div class="message_inline_image"><a href="/user_uploads/2/a.png"><img src="/user_uploads/2/a.png"></a></div>
<div class="message_inline_image"><a href="https://a.example/cat.png"><img data-original="x" src="/external_content/1/2"></a></div>
<div class="youtube-video message_inline_image"><a data-id="q" href="https://www.youtube.com/watch?v=q" title="A song"><img src="/external_content/3/4"></a></div>"#;
        let found = parse(SERVER, html);
        assert_eq!(found.len(), 2);
        assert!(!found[0].is_video && found[0].picture.is_some());
        assert!(found[1].is_video);
        assert_eq!(found[1].title.as_deref(), Some("A song"));
    }

    #[test]
    fn broken_or_hostile_html_shows_nothing() {
        for html in [
            "",
            "<div ",
            r#"<div class="message_embed">"#,
            r#"<div class="message_embed"><a class="message_embed_image" href="#,
            r#"<div class="message_embed"><div class="data-container"><div class="message_embed_title"><a href="javascript:alert(1)">x</a></div></div></div>"#,
            "<div class=\"message_embed\u{e9}\"><a é",
        ] {
            assert!(parse(SERVER, html).is_empty(), "{html}");
        }
        assert_eq!(
            unescape("a & b &unknown; &#x1F600; &#9999999;"),
            "a & b &unknown; 😀 &#9999999;"
        );
    }
}
