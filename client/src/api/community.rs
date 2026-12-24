//! The communities that chose to be listed on a public page of Zulip. There is
//! no other way to search for them.
//!
//! The page is made for browsers and not for programs, so its HTML can change
//! at any time. Links that can't be parsed are left out.

use reqwest::redirect::Policy;

use super::file;
use crate::address::{self, Url};
use crate::wording::tidy;
use crate::{error, timeout, zulip};

/// The page that lists them.
pub const PAGE: &str = "https://zulip.com/communities/";

/// The largest page that is read, in bytes.
const LARGEST: usize = 8 * 1024 * 1024;
/// The most communities that are read from the page.
const MOST: usize = 5_000;
/// The most characters of a name that are shown.
const NAME: usize = 80;
/// The most characters of a description that are kept.
const DESCRIPTION: usize = 500;

/// An organization that is listed on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Community {
    pub address: address::Server,
    pub name: String,
    pub description: String,
    /// The address of its logo.
    pub icon: Option<Url>,
}

/// Download a page and read the communities on it.
pub async fn list(page: &str) -> error::Result<Vec<Community>> {
    let response = zulip::connections(Policy::default())
        .get(page)
        .timeout(timeout::ORDINARY)
        .send()
        .await?;
    let base = response.url().clone();
    let page = file::read_up_to(LARGEST, response).await?;
    let found = parse(&base, &String::from_utf8_lossy(&page));
    // The page always lists some, so its HTML must have changed.
    if found.is_empty() {
        return Err(error::Error::Missing("communities"));
    }
    Ok(found)
}

/// Find the communities that match the search text `typed`. Best matches come
/// first: a name or address that is equal, then one that starts with the text,
/// then one that contains it, then a description that contains it.
pub fn search<'a>(known: &'a [Community], typed: &str) -> Vec<&'a Community> {
    let sought = typed.trim().to_lowercase();
    let sought = sought.strip_prefix("https://").unwrap_or(&sought);
    let sought = sought.trim_end_matches('/');
    if sought.is_empty() {
        return Vec::new();
    }
    let rank = |it: &Community| {
        let name = it.name.to_lowercase();
        let host = it.address.to_string();
        if host == sought || name == sought {
            Some(0)
        } else if name.starts_with(sought) || host.starts_with(sought) {
            Some(1)
        } else if name.contains(sought) || host.contains(sought) {
            Some(2)
        } else {
            it.description.to_lowercase().contains(sought).then_some(3)
        }
    };
    let ranked = known.iter().filter_map(|it| Some((rank(it)?, it)));
    let mut ranked: Vec<_> = ranked.collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, it)| it).collect()
}

/// Read the communities from the HTML of a page. Relative links resolve against
/// `base`, the address of the page.
fn parse(base: &Url, page: &str) -> Vec<Community> {
    let mut found: Vec<Community> = Vec::new();
    let links = page.split("<a ").skip(1);
    for link in links.filter_map(|link| community(base, link)) {
        if found.len() == MOST {
            break;
        }
        if found.iter().all(|it| it.address != link.address) {
            found.push(link);
        }
    }
    found
}

/// Read one link of the page. `link` is the HTML after its `<a `.
fn community(base: &Url, link: &str) -> Option<Community> {
    let link = link.split("</a>").next()?;
    let (tag, content) = link.split_once('>')?;
    let class = attribute(tag, "class")?;
    if !class.split_whitespace().any(|it| it == "eligible_realm") {
        return None;
    }
    let url = Url::parse(&unescape(attribute(tag, "href")?)).ok()?;
    let is_plain = url.username().is_empty() && url.password().is_none();
    let address = address::Server::of(&url).filter(|it| it.is_encrypted() && is_plain)?;
    let name = tidy(&text(content, "eligible_realm_name")?, NAME);
    let description = text(content, "eligible_realm_description").unwrap_or_default();
    (!name.is_empty()).then(|| Community {
        address,
        name,
        description: tidy(&description, DESCRIPTION),
        icon: icon(base, content),
    })
}

/// The address of the logo in a link. It must use HTTPS, or be on the same
/// server as the page.
fn icon(base: &Url, content: &str) -> Option<Url> {
    let mut tags = content.split("<img ").skip(1);
    let tag = tags.find(|tag| {
        let class = attribute(tag, "class").unwrap_or_default();
        class
            .split_whitespace()
            .any(|it| it == "eligible_realm_icon")
    })?;
    let source = unescape(attribute(tag, "src")?);
    // An empty address would resolve to the page itself.
    let source = Some(source.trim()).filter(|it| !it.is_empty())?;
    let icon = base.join(source).ok()?;
    let is_near = address::Server::of(base).is_some_and(|it| it.has(&icon));
    (icon.scheme() == "https" || is_near).then_some(icon)
}

/// The value of an attribute, in double quotes.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = tag.split_once(&format!("{name}=\""))?;
    Some(rest.split_once('"')?.0)
}

/// The text in the element with this class, up to the next tag.
fn text(content: &str, class: &str) -> Option<String> {
    let (_, rest) = content.split_once(&format!("\"{class}\""))?;
    let (_, rest) = rest.split_once('>')?;
    Some(unescape(rest.split_once('<')?.0))
}

/// Replace character references such as `&amp;` and `&#39;` with their
/// characters.
fn unescape(text: &str) -> String {
    /// The most bytes between the `&` and the `;` of a reference.
    const LONGEST: usize = 10;

    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        plain.push_str(before);
        let reference = after.split_once(';').filter(|(it, _)| it.len() <= LONGEST);
        let letter = reference.and_then(|(name, _)| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => {
                let number = name.strip_prefix('#')?;
                let number = match number.strip_prefix(['x', 'X']) {
                    Some(digits) => u32::from_str_radix(digits, 16),
                    None => number.parse(),
                };
                char::from_u32(number.ok()?)
            }
        });
        match (letter, reference) {
            (Some(letter), Some((_, after))) => {
                plain.push(letter);
                rest = after;
            }
            _ => {
                plain.push('&');
                rest = after;
            }
        }
    }
    plain.push_str(rest);
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(page: &str) -> Vec<Community> {
        parse(&Url::parse(PAGE).unwrap(), page)
    }

    fn link(href: &str, name: &str, description: &str) -> String {
        format!(
            r#"<a class="eligible_realm" data-org-type="opensource" href="{href}" rel="nofollow">
                <img class="eligible_realm_icon" src="https://a.example/icon.png" alt="icon"/>
                <div class="eligible_realm_details">
                    <h3 class="eligible_realm_name">{name}</h3>
                    <h4 class="eligible_realm_description">
                        {description}
                    </h4>
                </div>
            </a>"#
        )
    }

    #[test]
    fn communities_are_read_from_the_page() {
        let page = [
            r#"<a class="nav" href="https://zulip.com/">Home</a>"#.to_owned(),
            link(
                "https://xi.example.com",
                "Line &amp; Bender",
                "Rust&#39;s\n &#x55;I",
            ),
            link("https://xi.example.com/", "The same again", ""),
        ];
        let found = read(&page.concat());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Line & Bender");
        assert_eq!(found[0].description, "Rust's UI");
        assert_eq!(found[0].address.as_str(), "https://xi.example.com");
    }

    #[test]
    fn a_picture_is_encrypted_or_on_the_server_of_the_page() {
        let icon = |page: &str, source: &str| {
            let link = link("https://a.example", "Harbor", "");
            let link = link.replace("https://a.example/icon.png", source);
            let found = parse(&Url::parse(page).unwrap(), &link);
            assert_eq!(found.len(), 1, "it is listed without a picture too");
            found[0].icon.as_ref().map(Url::to_string)
        };
        for (source, whole) in [
            (
                "https://b.example/1/icon.png?version=6",
                "https://b.example/1/icon.png?version=6",
            ),
            (
                "https://b.example/?a=1&amp;b=2",
                "https://b.example/?a=1&b=2",
            ),
            ("/static/a.png", "https://zulip.com/static/a.png"),
            ("a.png", "https://zulip.com/communities/a.png"),
            ("//b.example/a.png", "https://b.example/a.png"),
        ] {
            assert_eq!(icon(PAGE, source).as_deref(), Some(whole));
        }
        for source in [
            "",
            " ",
            "http://b.example/a.png",
            "http://zulip.com/a.png",
            "data:image/png;base64,AAAA",
            "file:///etc/hosts",
            "https://",
        ] {
            assert_eq!(icon(PAGE, source), None, "{source}");
        }
        let local = "http://127.0.0.1:9991/communities/";
        assert_eq!(
            icon(local, "/a.png").as_deref(),
            Some("http://127.0.0.1:9991/a.png")
        );
        assert_eq!(icon(local, "http://127.0.0.1:9992/a.png"), None);
    }

    #[test]
    fn a_community_without_a_picture_or_with_another_one_has_none() {
        let whole = link("https://a.example", "Harbor", "");
        assert!(read(&whole)[0].icon.is_some());
        for (part, other) in [
            ("eligible_realm_icon", "flag"),
            ("src=", "alt="),
            ("<img ", "<svg "),
        ] {
            assert_eq!(read(&whole.replace(part, other))[0].icon, None, "{part}");
        }
    }

    #[test]
    fn only_encrypted_addresses_are_taken() {
        let page: String = [
            "http://a.example",
            "javascript:alert(1)",
            "file:///etc/hosts",
            "//b.example",
            "https://zulip.com@c.example",
            "/d",
            "",
        ]
        .map(|href| link(href, "Harbor", ""))
        .concat();
        assert_eq!(read(&page), []);
    }

    #[test]
    fn a_page_that_is_cut_or_broken_anywhere_does_no_harm() {
        let page = link(
            "https://a.example",
            "H\u{e4}fen &amp; \u{1f986}",
            "&#99999999; &;",
        );
        for (end, _) in page.char_indices() {
            let _ = read(&page[..end]);
            let _ = read(&page[end..]);
            let _ = unescape(&page[end..]);
        }
        for odd in [
            "<a ",
            "<a >",
            "<a class=\"",
            "&",
            "&#;",
            "&#x;",
            "&#xd800;",
            "\u{0}",
        ] {
            assert_eq!(read(odd), []);
            assert_eq!(unescape(odd), odd);
        }
    }

    #[test]
    fn the_best_match_comes_first() {
        let known: String = [
            ("https://lang.example", "Languages", "Everything about Rust"),
            ("https://trust.example", "Trust", ""),
            ("https://rust.example", "Crab people", ""),
            ("https://ui.example", "Rust UI", ""),
        ]
        .map(|(href, name, words)| link(href, name, words))
        .concat();
        let known = read(&known);
        let names = |typed| -> Vec<_> {
            let found = search(&known, typed);
            found.iter().map(|it| it.name.as_str()).collect()
        };
        assert_eq!(
            names(" RUST"),
            ["Crab people", "Rust UI", "Trust", "Languages"]
        );
        assert_eq!(names("https://ui.example/"), ["Rust UI"]);
        assert!(names("").is_empty() && names("boats").is_empty());
    }

    /// `PAGE=/some/page.html cargo test real_page -- --ignored`.
    #[test]
    #[ignore = "needs a copy of the page"]
    fn the_real_page_is_understood() {
        let page = std::fs::read_to_string(std::env::var_os("PAGE").unwrap()).unwrap();
        let found = read(&page);
        assert!(found.len() > 200, "{}", found.len());
        let first = search(&found, "linebender")[0];
        assert_eq!(first.address.as_str(), "https://xi.zulipchat.com");
        assert!(found.iter().all(|it| it.icon.is_some()));
    }
}
