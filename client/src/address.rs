//! Addresses: of servers, and in messages and answers, where they can be
//! relative to the server.

use std::fmt;

pub use reqwest::Url;

/// The whole address of a `link` that was written on `server`.
pub fn resolve(server: &str, link: &str) -> Option<Url> {
    Url::parse(server).ok()?.join(link).ok()
}

/// The address of a server: how to reach a host, and nothing after that.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Server(String);

impl Server {
    /// Read what a person typed or pasted, which can lack `https://` or go on
    /// to a page of the server. `None` if it is no address of a host, such as
    /// a word to search for.
    pub fn parse(typed: &str) -> Option<Self> {
        let typed = typed.trim();
        let url = if typed.contains("://") {
            Url::parse(typed)
        } else {
            Url::parse(&format!("https://{typed}"))
        };
        let url = url.ok()?;
        let host = url.host_str()?;
        let is_whole = host == "localhost"
            || host.starts_with('[')
            || host
                .split_once('.')
                .is_some_and(|(start, end)| !start.is_empty() && !end.is_empty());
        let is_plain = url.username().is_empty() && url.password().is_none();
        (is_whole && is_plain && !typed.contains(char::is_whitespace))
            .then(|| Self::of(&url))
            .flatten()
    }

    /// The server that a page is on.
    pub fn of(page: &Url) -> Option<Self> {
        let is_web = matches!(page.scheme(), "http" | "https") && page.has_host();
        is_web.then(|| Self(page.origin().ascii_serialization()))
    }

    /// The whole address, without a slash at the end.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether what is sent there is encrypted.
    pub fn is_encrypted(&self) -> bool {
        self.0.starts_with("https://")
    }

    /// Whether a page is on this server.
    pub fn has(&self, page: &Url) -> bool {
        Self::of(page).as_ref() == Some(self)
    }
}

/// `https://` goes without saying, and anything else is said.
impl fmt::Display for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.strip_prefix("https://").unwrap_or(&self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_found_in_whatever_a_person_types() {
        for typed in [
            "xi.zulipchat.com",
            " https://xi.zulipchat.com/ ",
            "XI.zulipchat.com:443",
            "https://xi.zulipchat.com/#narrow/channel/7-a/topic/b",
            "xi.zulipchat.com/login/?next=/",
        ] {
            let server = Server::parse(typed).unwrap();
            assert_eq!(server.as_str(), "https://xi.zulipchat.com", "{typed}");
            assert_eq!(server.to_string(), "xi.zulipchat.com");
        }
        let local = Server::parse("http://127.0.0.1:9991/").unwrap();
        assert_eq!(local.to_string(), "http://127.0.0.1:9991");
        assert!(!local.is_encrypted());
        let port = Server::parse("localhost:9991").unwrap();
        assert_eq!(port.as_str(), "https://localhost:9991");
    }

    #[test]
    fn words_and_other_addresses_are_no_server() {
        for typed in [
            "",
            "xi",
            "rust ui",
            "St. Ives",
            "a.",
            "file:///etc/hosts",
            "zulip://login",
            "javascript:alert(1)",
            "https://zulip.com@evil.example",
            "me:secret@chat.example.com",
            "https://",
        ] {
            assert_eq!(Server::parse(typed), None, "{typed}");
        }
    }

    #[test]
    fn a_name_that_only_looks_like_another_shows_what_it_is() {
        // The first letter is a Cyrillic one.
        let server = Server::parse("\u{445}i.zulipchat.com").unwrap();
        assert!(server.to_string().starts_with("xn--"), "{server}");
    }

    #[test]
    fn a_link_leads_away_from_the_server_or_to_a_place_on_it() {
        let whole = |link| {
            resolve("https://zulip.example.com", link)
                .unwrap()
                .to_string()
        };
        assert_eq!(
            whole("/user_uploads/2/a.csv"),
            "https://zulip.example.com/user_uploads/2/a.csv"
        );
        assert_eq!(
            whole("#narrow/channel/3"),
            "https://zulip.example.com/#narrow/channel/3"
        );
        assert_eq!(whole("https://other.example/a"), "https://other.example/a");
        assert!(resolve("not a server", "/a").is_none());
    }
}
