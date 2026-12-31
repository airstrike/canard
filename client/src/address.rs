//! Server addresses, and links in messages and API responses, which can be
//! relative to the server.

use std::fmt;

pub use reqwest::Url;

/// Resolve a `link` from a message or a response of `server` to an absolute
/// URL.
pub fn resolve(server: &str, link: &str) -> Option<Url> {
    Url::parse(server).ok()?.join(link).ok()
}

/// Whether Canard opens such a link from a message: web pages and email
/// addresses.
pub fn is_openable(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto")
}

/// The address of a server: scheme, host and port, without a path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Server(String);

impl Server {
    /// Parse what the user typed or pasted. `https://` can be missing, and a
    /// path after the host is dropped. `None` if it isn't the address of a
    /// host, such as a search word.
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

    /// The address with its scheme, and without a slash at the end.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the server is reached over HTTPS.
    pub fn is_encrypted(&self) -> bool {
        self.0.starts_with("https://")
    }

    /// Whether a page is on this server.
    pub fn has(&self, page: &Url) -> bool {
        Self::of(page).as_ref() == Some(self)
    }
}

/// Leaves out `https://`. Any other scheme is shown.
impl fmt::Display for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.strip_prefix("https://").unwrap_or(&self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_address_is_read_in_every_usual_form() {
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
    fn words_and_other_addresses_are_not_a_server() {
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
    fn a_host_name_with_lookalike_letters_is_shown_encoded() {
        // The first letter is a Cyrillic one.
        let server = Server::parse("\u{445}i.zulipchat.com").unwrap();
        assert!(server.to_string().starts_with("xn--"), "{server}");
    }

    #[test]
    fn a_link_is_resolved_against_the_server() {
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
