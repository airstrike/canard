//! Reads the title, description and image for a link preview from the `<head>`
//! of a page.

mod refresh;

use reqwest::Url;

use super::{Page, Picture};
use crate::preview::unescape;

/// The most characters to keep of each text.
const LONGEST_SITE: usize = 80;
const LONGEST_TITLE: usize = 200;
const LONGEST_DESCRIPTION: usize = 350;

/// The longest delay of a redirect by a `<meta>` tag that is followed, in
/// seconds. A page that waits longer is meant to be read.
const LONGEST_DELAY: u64 = 5;

/// What a visit needs from the `<head>` of a page.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// The preview of the page. `None` if it has no title.
    pub page: Option<Page>,
    /// The page that a `<meta http-equiv="refresh">` tag redirects to. `None`
    /// if the page has a title or description for link previews.
    pub next: Option<Url>,
}

/// Decode the bytes of a page to text. The encoding is named in `kind`, the
/// `Content-Type` of the response, or near the start of the page. The default
/// is UTF-8.
pub fn decode(bytes: &[u8], kind: &str) -> String {
    const START: usize = 1024;

    let label = |text: &str| {
        let (_, label) = text.split_once("charset=")?;
        let label = label.trim_start_matches(['"', '\'']);
        let end = label.find(|it: char| !it.is_ascii_alphanumeric() && !"-_:".contains(it));
        encoding_rs::Encoding::for_label(&label.as_bytes()[..end.unwrap_or(label.len())])
    };
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(START)]);
    let encoding = label(kind).or_else(|| label(&start.to_ascii_lowercase()));
    let encoding = encoding.unwrap_or(encoding_rs::UTF_8);
    encoding.decode(bytes).0.into_owned()
}

/// Read the head of the page at `url`.
pub fn read(html: &str, url: &Url) -> Head {
    let mut title = None;
    let mut base = None;
    let mut next = None;
    let mut said: Vec<(String, String)> = Vec::new();
    let mut rest = html;
    while let Some((_, tag)) = rest.split_once('<') {
        if let Some(comment) = tag.strip_prefix("!--") {
            let Some((_, after)) = comment.split_once("-->") else {
                break;
            };
            rest = after;
            continue;
        }
        let end = tag.find(|it: char| !it.is_ascii_alphanumeric() && it != '/');
        let (name, inside) = tag.split_at(end.unwrap_or(tag.len()));
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "/head" | "body" => break,
            "meta" => {
                let (attributes, after) = attributes(inside);
                let get = |name: &str| {
                    let mut known = attributes.iter();
                    known.find(|(key, _)| key == name).map(|(_, value)| value)
                };
                let is_refresh =
                    get("http-equiv").is_some_and(|it| it.eq_ignore_ascii_case("refresh"));
                if let Some(content) = get("content").filter(|_| is_refresh && next.is_none()) {
                    next = refresh::parse(content, base.as_ref().unwrap_or(url));
                }
                let key = get("property").or(get("name"));
                if let (Some(key), Some(value)) = (key, get("content")) {
                    said.push((key.to_ascii_lowercase(), value.clone()));
                }
                rest = after;
            }
            // Relative addresses resolve against the first `<base>`.
            "base" => {
                let (attributes, after) = attributes(inside);
                let link = attributes.iter().find(|(key, _)| key == "href");
                if let Some((_, link)) = link.filter(|_| base.is_none()) {
                    base = url.join(link).ok();
                }
                rest = after;
            }
            // The content of these tags is not parsed as HTML.
            "title" | "script" | "style" | "noscript" | "template" => {
                let (_, after) = attributes(inside);
                let Some(end) = find(after, &format!("</{name}")) else {
                    break;
                };
                if name == "title" && title.is_none() {
                    title = Some(unescape(&after[..end]));
                }
                rest = &after[end + 1..];
            }
            _ => rest = inside,
        }
    }

    // A page can refresh itself, which is not a redirect.
    let is_elsewhere = |next: &Url| {
        let [mut here, mut there] = [url.clone(), next.clone()];
        here.set_fragment(None);
        there.set_fragment(None);
        here != there
    };
    // Some pages exist only to provide a preview, and then redirect to a page
    // without one.
    let has_words = said.iter().any(|(name, value)| {
        let is_word = ["title", "description"].iter().any(|word| {
            let kind = name.strip_suffix(word);
            matches!(kind, Some("og:" | "twitter:"))
        });
        is_word && !value.trim().is_empty()
    });
    Head {
        page: page(&said, title, url),
        next: next
            .filter(|_| !has_words)
            .filter(|(delay, _)| *delay <= LONGEST_DELAY)
            .map(|(_, next)| next)
            .filter(is_elsewhere),
    }
}

/// Build the preview of the page at `url`. `said` has the names and contents of
/// its `<meta>` tags, and `title` is the content of `<title>`.
fn page(said: &[(String, String)], title: Option<String>, url: &Url) -> Option<Page> {
    let first = |names: &[&str], longest| {
        names.iter().find_map(|name| {
            let mut values = said.iter().filter(|(key, _)| key == name);
            values.find_map(|(_, value)| plain(value, longest))
        })
    };
    let site = first(&["og:site_name"], LONGEST_SITE);
    let title = first(&["og:title", "twitter:title"], LONGEST_TITLE)
        .or_else(|| plain(&title?, LONGEST_TITLE))
        .or_else(|| site.clone())?;
    let picture = [
        "og:image:secure_url",
        "og:image",
        "og:image:url",
        "twitter:image",
        "twitter:image:src",
    ]
    .iter()
    .find_map(|name| {
        let (_, link) = said.iter().find(|(key, _)| key == name)?;
        let link = Some(link.trim()).filter(|link| !link.is_empty())?;
        let picture = url.join(link).ok()?;
        matches!(picture.scheme(), "http" | "https").then_some(Picture(picture))
    });
    Some(Page {
        site,
        title,
        description: first(
            &["og:description", "twitter:description", "description"],
            LONGEST_DESCRIPTION,
        ),
        picture,
    })
}

/// Parse the attributes of a tag, with names in lower case. Also returns the
/// text after the tag.
fn attributes(tag: &str) -> (Vec<(String, String)>, &str) {
    let mut found = Vec::new();
    let mut rest = tag;
    loop {
        rest = rest.trim_start_matches(|it: char| it.is_whitespace() || it == '/');
        if let Some(after) = rest.strip_prefix('>') {
            return (found, after);
        }
        if rest.is_empty() {
            return (found, rest);
        }
        // An equals sign at the start is part of the name.
        let mut ends = rest.char_indices().skip(1);
        let end = ends.find(|(_, it)| it.is_whitespace() || "=>/".contains(*it));
        let (name, after) = rest.split_at(end.map_or(rest.len(), |(at, _)| at));
        let Some(value) = after.trim_start().strip_prefix('=') else {
            rest = after;
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next().filter(|it| "\"'".contains(*it));
        let (value, after) = match quote {
            Some(quote) => value[1..].split_once(quote).unwrap_or((&value[1..], "")),
            None => {
                let end = value.find(|it: char| it.is_whitespace() || it == '>');
                value.split_at(end.unwrap_or(value.len()))
            }
        };
        found.push((name.to_ascii_lowercase(), unescape(value)));
        rest = after;
    }
}

/// The byte position of `words` in `text`. Case is ignored.
fn find(text: &str, words: &str) -> Option<usize> {
    let mut parts = text.as_bytes().windows(words.len());
    parts.position(|part| part.eq_ignore_ascii_case(words.as_bytes()))
}

/// The text on one line, cut to at most `longest` characters. `None` if it is
/// empty.
fn plain(text: &str, longest: usize) -> Option<String> {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // These characters can reverse the direction of the text next to them.
    let words: String = words
        .chars()
        .filter(|it| {
            !it.is_control() && !matches!(it, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let cut = words.char_indices().nth(longest).map(|(at, _)| at);
    let words = match cut {
        Some(at) => format!("{}\u{2026}", words[..at].trim_end()),
        None => words,
    };
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(html: &str) -> Head {
        read(html, &Url::parse("https://a.example/b/c?d=1").unwrap())
    }

    fn page(html: &str) -> Option<Page> {
        head(html).page
    }

    fn next(html: &str) -> Option<String> {
        head(html).next.map(String::from)
    }

    fn picture(page: &Page) -> &str {
        page.picture.as_ref().map_or("", |it| it.0.as_str())
    }

    #[test]
    fn what_a_page_says_for_links_comes_first() {
        let html = r#"<!DOCTYPE html><html lang=en><head>
            <!-- <meta property="og:title" content="Commented"> -->
            <script>if (a < b) { "<title>Script</title>" }</script>
            <title>The page &mdash; a site</title>
            <meta name="description" content="For searches">
            <META content='Tom &amp; Ann&#39;s "page"' property='og:title' />
            <meta property=og:site_name content=Tides>
            <meta property="og:description"
                  content="Two
                  lines">
            <meta property="og:image" content="/pictures/a.png?b=1&amp;c=2">
            </head><body><meta property="og:site_name" content="Body">"#;
        let page = page(html).unwrap();
        assert_eq!(page.title, "Tom & Ann's \"page\"");
        assert_eq!(page.site.as_deref(), Some("Tides"));
        assert_eq!(page.description.as_deref(), Some("Two lines"));
        assert_eq!(picture(&page), "https://a.example/pictures/a.png?b=1&c=2");
    }

    #[test]
    fn other_words_stand_in_for_what_is_missing() {
        let html = r#"<TITLE lang="en">
            The page </TITLE><meta name="Description" content="For searches">
            <meta property="og:title" content=" "><meta name="twitter:image" content="c.png">"#;
        let found = page(html).unwrap();
        assert_eq!(found.title, "The page");
        assert_eq!(found.site, None);
        assert_eq!(found.description.as_deref(), Some("For searches"));
        assert_eq!(picture(&found), "https://a.example/b/c.png");
        let html = r#"<title>The page</title><meta name="twitter:title" content="Card">"#;
        assert_eq!(page(html).unwrap().title, "Card");
    }

    #[test]
    fn a_page_without_a_title_and_broken_ones_show_nothing() {
        for html in [
            "",
            "<",
            "<title>",
            "<title></title>",
            "<!-- <title>A</title>",
            "<meta property=\"og:title",
            "<meta property=\"og:title\" content=\"",
            "<meta =",
            "<meta é=\"ü",
            "<script><title>A</title>",
            "<meta property=\"og:image\" content=\"a.png\">",
        ] {
            assert_eq!(page(html), None, "{html}");
        }
        for link in [
            "javascript:alert(1)",
            "data:image/png;base64,AA",
            "file:///a",
            "",
        ] {
            let html = format!(r#"<title>A</title><meta property="og:image" content="{link}">"#);
            assert_eq!(page(&html).unwrap().picture, None, "{link}");
        }
    }

    #[test]
    fn long_words_are_cut_and_none_turn_others_around() {
        let html = format!("<title>{}</title>", "é".repeat(1000));
        let title = page(&html).unwrap().title;
        assert_eq!(title.chars().count(), LONGEST_TITLE + 1);
        assert_eq!(page("<title>a\u{202e}b</title>").unwrap().title, "ab");
    }

    #[test]
    fn a_page_is_read_in_its_own_encoding() {
        let caf = b"<meta charset=\"iso-8859-1\"><title>caf\xe9</title>";
        assert!(decode(caf, "text/html").contains("café"));
        assert!(decode(b"caf\xe9", "text/html; charset=latin1").contains("café"));
        assert!(decode("café".as_bytes(), "text/html; charset=nonsense").contains("café"));
        assert!(decode("caf\u{e9}".as_bytes(), "text/html").contains("café"));
    }

    #[test]
    fn a_page_can_send_its_visitors_elsewhere() {
        let html = r#"<title>Redirecting...</title>
            <meta http-equiv="refresh" content="0; URL='/iced/'" />"#;
        assert_eq!(next(html).as_deref(), Some("https://a.example/iced/"));
        let html = "<META CONTENT=5;url=e HTTP-EQUIV=Refresh>";
        assert_eq!(next(html).as_deref(), Some("https://a.example/b/e"));
        // Relative addresses resolve against the first `<base>` with an
        // address.
        let html = r#"<base target="_top"><base href="/x/"><base href="/y/">
            <meta http-equiv="refresh" content="soon">
            <meta http-equiv="refresh" content="0;e&amp;f">
            <meta http-equiv="refresh" content="0;g">"#;
        assert_eq!(next(html).as_deref(), Some("https://a.example/x/e&f"));
    }

    #[test]
    fn a_page_with_words_for_links_keeps_them_wherever_it_leads() {
        let html = |name: &str, words: &str| {
            format!(
                r#"<title>A post</title><meta property="{name}" content="{words}">
                <meta http-equiv="refresh" content="0;url=https://b.example/">"#
            )
        };
        for name in [
            "og:title",
            "og:description",
            "twitter:title",
            "twitter:description",
        ] {
            let found = head(&html(name, "Tides"));
            assert_eq!(found.next, None, "{name}");
            let page = found.page.unwrap();
            assert!(page.title == "Tides" || page.description.unwrap() == "Tides");
            assert!(next(&html(name, " ")).is_some(), "{name}");
        }
        for name in ["og:image", "og:site_name", "description"] {
            assert!(next(&html(name, "Tides")).is_some(), "{name}");
        }
    }

    #[test]
    fn a_page_that_stays_is_read_itself() {
        for html in [
            // A page that only reloads itself.
            r#"<meta http-equiv="refresh" content="0">"#,
            r#"<meta http-equiv="refresh" content="0;url=/b/c?d=1#top">"#,
            // A delay that is longer than [`LONGEST_DELAY`].
            r#"<meta http-equiv="refresh" content="6;url=/e">"#,
            r#"<meta http-equiv="refresh" content="99999999999999999999;url=/e">"#,
            // A redirect only for browsers without scripts.
            r#"<noscript><meta http-equiv="refresh" content="0;url=/e"></noscript>"#,
            r#"<!-- <meta http-equiv="refresh" content="0;url=/e"> -->"#,
            r#"<script>location = "/e"</script>"#,
            r#"<meta name="refresh" content="0;url=/e">"#,
            r#"<meta http-equiv="refresh">"#,
        ] {
            assert_eq!(next(html), None, "{html}");
            let html = format!("{html}<meta property=\"og:title\" content=\"News\">");
            assert_eq!(page(&html).unwrap().title, "News", "{html}");
        }
    }
}
