//! Organizations.

use serde::{Deserialize, Serialize};

/// A Zulip organization (analogous to a Discord guild/server).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Org {
    /// The base URL of the Zulip server (e.g., "https://iced.zulipchat.com").
    pub url: String,
    /// Display name of the organization.
    pub name: String,
    /// URL to the organization's icon, if any.
    #[serde(default)]
    pub icon_url: Option<String>,
}

impl Org {
    /// A short display glyph for this org when no icon image is available.
    ///
    /// Picks the first character of `name`, or if empty, the first character
    /// of the URL's hostname (after stripping `https://` / `http://`). The
    /// chosen character is uppercased. Falls back to `"?"` if both are empty.
    pub fn display_letter(&self) -> String {
        self.name
            .chars()
            .next()
            .or_else(|| {
                let host = self
                    .url
                    .strip_prefix("https://")
                    .or_else(|| self.url.strip_prefix("http://"))
                    .unwrap_or(&self.url);
                host.chars().next()
            })
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_serialization() {
        let org = Org {
            url: "https://iced.zulipchat.com".into(),
            name: "Iced".into(),
            icon_url: Some("https://iced.zulipchat.com/icon.png".into()),
        };
        let json = serde_json::to_string(&org).unwrap();
        let deserialized: Org = serde_json::from_str(&json).unwrap();
        assert_eq!(org.url, deserialized.url);
        assert_eq!(org.name, deserialized.name);
        assert_eq!(org.icon_url, deserialized.icon_url);
    }

    #[test]
    fn deserialize_with_missing_optional_fields() {
        let json = r#"{"url": "https://example.com", "name": "Test Org"}"#;
        let org: Org = serde_json::from_str(json).unwrap();
        assert_eq!(org.url, "https://example.com");
        assert_eq!(org.name, "Test Org");
        assert_eq!(org.icon_url, None);
    }

    #[test]
    fn display_letter_prefers_name() {
        let org = Org {
            url: "https://iced.zulipchat.com".into(),
            name: "iced".into(),
            icon_url: None,
        };
        assert_eq!(org.display_letter(), "I");
    }

    #[test]
    fn display_letter_falls_back_to_url_hostname_when_name_empty() {
        let org = Org {
            url: "https://iced.zulipchat.com".into(),
            name: String::new(),
            icon_url: None,
        };
        assert_eq!(org.display_letter(), "I");
    }

    #[test]
    fn display_letter_strips_http_prefix_in_fallback() {
        let org = Org {
            url: "http://example.com".into(),
            name: String::new(),
            icon_url: None,
        };
        assert_eq!(org.display_letter(), "E");
    }

    #[test]
    fn display_letter_uses_raw_url_when_no_scheme() {
        let org = Org {
            url: "zulip.example.com".into(),
            name: String::new(),
            icon_url: None,
        };
        assert_eq!(org.display_letter(), "Z");
    }

    #[test]
    fn display_letter_returns_question_mark_when_both_empty() {
        let org = Org {
            url: String::new(),
            name: String::new(),
            icon_url: None,
        };
        assert_eq!(org.display_letter(), "?");
    }
}
