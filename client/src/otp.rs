//! Browser login: the server encrypts the API key with a one-time pad that only
//! this app knows, and redirects the browser to a `zulip://login` address with
//! the encrypted key.

use std::fmt;

use crate::Secret;

/// Why a `zulip://login` address can't be used to sign in.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("the callback has no query")]
    Query,
    #[error("the callback has no {0}")]
    Missing(&'static str),
    #[error("the key is not hexadecimal")]
    Hex,
    #[error("the key has {0} bytes and not 32")]
    Length(usize),
    /// The message leaves out the value, which can be an API key.
    #[error("a value in the callback is not text: {0}")]
    Text(#[from] std::str::Utf8Error),
}

/// A one-time pad: 32 random bytes, as many as an API key has.
#[derive(Clone, PartialEq, Eq)]
pub struct Pad([u8; 32]);

impl Pad {
    /// Generate a pad from the system's source of secure random numbers.
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("the system has a source of random numbers");
        Self(bytes)
    }

    /// The pad as 64 hexadecimal digits, the format that the server expects.
    pub(crate) fn hex(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

impl From<[u8; 32]> for Pad {
    fn from(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

impl fmt::Debug for Pad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pad(_)")
    }
}

/// Decode a hex string into bytes. Returns an error if the string has odd length
/// or contains non-hex characters.
fn hex_decode(hex: &str) -> Result<Vec<u8>, Error> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    // Decode bytes and not characters, since the browser can pass on any text
    // and slicing it could split a character.
    let (pairs, []) = hex.as_bytes().as_chunks::<2>() else {
        return Err(Error::Hex);
    };
    let bytes = pairs.iter().map(|&[high, low]| {
        let (high, low) = digit(high).zip(digit(low))?;
        u8::try_from(high * 16 + low).ok()
    });
    bytes.collect::<Option<_>>().ok_or(Error::Hex)
}

/// XOR-decrypt the API key. The encrypted hex string is XOR'd byte-by-byte
/// with the pad, then interpreted as UTF-8.
fn decrypt_api_key(encrypted_hex: &str, pad: &Pad) -> Result<Secret, Error> {
    let encrypted = hex_decode(encrypted_hex)?;
    if encrypted.len() != 32 {
        return Err(Error::Length(encrypted.len()));
    }
    let decrypted: Vec<u8> = encrypted
        .iter()
        .zip(pad.0.iter())
        .map(|(a, b)| a ^ b)
        .collect();
    Ok(std::str::from_utf8(&decrypted)?.into())
}

/// Parsed result from a `zulip://login` callback URL.
#[derive(Debug, Clone)]
pub struct Callback {
    pub server_url: String,
    pub email: String,
    pub api_key: Secret,
}

impl Callback {
    /// Whether the callback is from the server at the address `asked`. The host
    /// and port must be the same. The scheme may change from `http` to `https`,
    /// but not the other way around.
    pub fn is_from(&self, asked: &str) -> bool {
        let address = |url: &str| {
            let url = reqwest::Url::parse(url.trim()).ok()?;
            let host = url.host_str()?.to_owned();
            Some((url.scheme().to_owned(), host, url.port()))
        };
        let (Some(asked), Some(own)) = (address(asked), address(&self.server_url)) else {
            return false;
        };
        let is_upgraded = asked.0 == "http" && own.0 == "https";
        (asked.1, asked.2) == (own.1, own.2) && (asked.0 == own.0 || is_upgraded)
    }
}

/// Parse a `zulip://login?otp_encrypted_api_key=...&email=...&realm_uri=...` URL
/// and decrypt the API key with the pad.
pub fn parse_callback(url: &str, pad: &Pad) -> Result<Callback, Error> {
    let (_, query) = url.split_once('?').ok_or(Error::Query)?;

    let mut encrypted_key = None;
    let mut email = None;
    let mut realm_uri = None;

    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            match key {
                "otp_encrypted_api_key" => encrypted_key = Some(value),
                "email" => email = Some(value),
                "realm_uri" | "realm" => realm_uri = Some(value),
                _ => {}
            }
        }
    }

    let encrypted_key = encrypted_key.ok_or(Error::Missing("otp_encrypted_api_key"))?;
    let email = email.ok_or(Error::Missing("email"))?;
    let realm_uri = realm_uri.ok_or(Error::Missing("realm_uri"))?;

    let api_key = decrypt_api_key(encrypted_key, pad)?;

    let email = percent_decode(email)?;
    let realm_uri = percent_decode(realm_uri)?;

    Ok(Callback {
        server_url: realm_uri,
        email,
        api_key,
    })
}

/// Decode the percent encoding of a value in a query.
fn percent_decode(input: &str) -> Result<String, Error> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let mut decoded = Vec::with_capacity(input.len());
    let mut rest = input.as_bytes();
    while let [byte, after @ ..] = rest {
        let escaped = match rest {
            [b'%', high, low, ..] => digit(*high).zip(digit(*low)),
            _ => None,
        };
        let escaped = escaped.and_then(|(high, low)| u8::try_from(high * 16 + low).ok());
        decoded.push(escaped.unwrap_or(*byte));
        rest = if escaped.is_some() { &rest[3..] } else { after };
    }
    // The decoded bytes may not be valid UTF-8.
    Ok(std::str::from_utf8(&decoded)?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let pad = Pad::generate();
        let hex = pad.hex();
        assert_eq!(hex.len(), 64);
        assert_eq!(hex_decode(&hex).unwrap(), pad.0);
    }

    #[test]
    fn xor_decrypt_known_values() {
        let api_key = b"abcdefghijklmnopqrstuvwxyz012345";
        let otp: [u8; 32] = [
            0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0,
            0xf0, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x0e, 0x0f, 0x11, 0x12,
        ];

        let encrypted: Vec<u8> = api_key.iter().zip(otp.iter()).map(|(a, b)| a ^ b).collect();
        let encrypted_hex: String = encrypted.iter().map(|b| format!("{b:02x}")).collect();

        let decrypted = decrypt_api_key(&encrypted_hex, &Pad(otp)).unwrap();
        assert_eq!(decrypted.reveal().as_bytes(), api_key);
    }

    #[test]
    fn parse_callback_success() {
        let api_key = b"TestApiKey1234567890abcdefghijkl";
        let otp: [u8; 32] = [0x42; 32];

        let encrypted: Vec<u8> = api_key.iter().zip(otp.iter()).map(|(a, b)| a ^ b).collect();
        let encrypted_hex: String = encrypted.iter().map(|b| format!("{b:02x}")).collect();

        let url = format!(
            "zulip://login?otp_encrypted_api_key={encrypted_hex}&email=user%40example.com&realm_uri=https%3A%2F%2Ficed.zulipchat.com"
        );

        let result = parse_callback(&url, &Pad(otp)).unwrap();
        assert_eq!(result.email, "user@example.com");
        assert_eq!(result.server_url, "https://iced.zulipchat.com");
        assert_eq!(result.api_key.reveal(), "TestApiKey1234567890abcdefghijkl");
    }

    #[test]
    fn a_key_of_any_characters_is_refused_and_not_cut_in_two() {
        let otp = Pad([0; 32]);
        for key in ["a\u{e9}b", "\u{1f986}", "+1", "zz"] {
            assert!(decrypt_api_key(key, &otp).is_err(), "{key}");
            let url = format!("zulip://login?otp_encrypted_api_key={key}&email=a&realm=b");
            assert!(parse_callback(&url, &otp).is_err(), "{key}");
        }
    }

    #[test]
    fn a_callback_counts_only_for_the_server_that_was_asked() {
        let is_from = |own: &str, asked: &str| {
            let callback = Callback {
                server_url: own.into(),
                email: String::new(),
                api_key: Secret::default(),
            };
            callback.is_from(asked)
        };
        let own = "https://iced.zulipchat.com";
        for asked in [
            own,
            "https://iced.zulipchat.com/",
            " https://Iced.ZulipChat.com:443",
            "http://iced.zulipchat.com",
        ] {
            assert!(is_from(own, asked), "{asked}");
        }
        for asked in [
            "https://zulipchat.com",
            "https://iced.zulipchat.com.example",
            "https://iced.zulipchat.com:8443",
            "iced",
        ] {
            assert!(!is_from(own, asked), "{asked}");
        }
        assert!(!is_from("http://iced.zulipchat.com", own));
    }

    #[test]
    fn letters_of_more_than_a_byte_survive_a_query() {
        let decoded = |input| percent_decode(input).unwrap();
        assert_eq!(
            decoded("j%C3%BCrgen%40caf%c3%a9.example"),
            "j\u{fc}rgen@caf\u{e9}.example"
        );
        assert_eq!(decoded("j\u{fc}rgen"), "j\u{fc}rgen");
        assert_eq!(decoded("100% %zz %4"), "100% %zz %4");
        assert!(percent_decode("%ff%fe").is_err());
    }

    #[test]
    fn decrypt_wrong_length_fails() {
        let otp = Pad([0; 32]);
        let result = decrypt_api_key("aabb", &otp);
        assert!(result.is_err());
    }

    #[test]
    fn parse_callback_missing_fields() {
        let otp = Pad([0; 32]);
        let result = parse_callback("zulip://login?email=foo", &otp);
        assert!(result.is_err());
    }
}
