//! Linkifiers: patterns that an organization defines to turn text such as
//! `#391` into links.

use serde::{Deserialize, Serialize};

/// A pattern, and the address that the text it matches links to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Linkifier {
    /// A regular expression in the syntax of RE2, with named groups.
    pub pattern: String,
    /// The address as an RFC 6570 template. Its variables are the names of the
    /// groups in the pattern.
    #[serde(rename = "url_template")]
    pub template: String,
}

impl Linkifier {
    /// Parse a linkifier from the API, or `None` without a pattern and a
    /// template.
    pub fn from_value(value: &serde_json::Value) -> Option<Self> {
        Self::deserialize(value).ok()
    }
}
