//! What nobody but the person and their server may read.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A password, a key or an address with one in it. It does not show in the
/// `Debug` output of whatever holds it, and has to be asked for by name.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// The secret itself, to send it to where it belongs.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// Whether there is none.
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
    fn a_key_that_is_no_text_does_not_show_in_the_error() {
        // Letters that decrypt to themselves, and then a byte of no letter.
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
