//! Passwords and API keys, which must not end up in logs.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A password, an API key or an address that contains one. `Debug` doesn't
/// print it, so it stays out of logs, and reading it takes a call to
/// [`reveal`](Self::reveal).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// The secret as text, for a request or for saving the account.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// Whether the text is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(_)")
    }
}

impl From<String> for Secret {
    fn from(secret: String) -> Self {
        Self(secret)
    }
}

impl From<&str> for Secret {
    fn from(secret: &str) -> Self {
        Self(secret.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use crate::{Client, Secret, api, otp};

    #[test]
    fn nothing_that_holds_a_secret_shows_it() {
        let secret = || Secret::from("hush");
        let client = Client::new("https://a.example", "a@b.example", secret());
        let credentials = api::auth::Credentials {
            email: "a@b.example".into(),
            api_key: secret(),
        };
        let callback = otp::Callback {
            server_url: "https://a.example".into(),
            email: "a@b.example".into(),
            api_key: secret(),
        };
        let shown = format!("{client:?} {credentials:?} {callback:?}");
        assert!(!shown.contains("hush"), "{shown}");
        assert_eq!(format!("{:?}", otp::Pad::from([7; 32])), "Pad(_)");
    }

    #[test]
    fn a_key_that_is_not_a_string_does_not_show_in_the_error() {
        // The pad is all zeros, so the bytes decrypt to themselves: the letter
        // "h", and then a byte that isn't valid UTF-8.
        let key = format!("{}ff", "68".repeat(31));
        let url = format!("zulip://login?otp_encrypted_api_key={key}&email=a&realm=b");
        let error = otp::parse_callback(&url, &otp::Pad::from([0; 32])).unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("104"), "{shown}");
    }

    #[test]
    fn a_secret_is_written_as_the_text_it_is() {
        let written = serde_json::to_string(&Secret::from("hush")).unwrap();
        assert_eq!(written, "\"hush\"");
        let read: Secret = serde_json::from_str(&written).unwrap();
        assert_eq!(read.reveal(), "hush");
    }
}
