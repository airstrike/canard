//! The caching headers of a site: how long a response may be kept, and how to
//! ask whether it changed.

use std::time::Duration;

use reqwest::Url;
use reqwest::header::{
    AGE, CACHE_CONTROL, DATE, ETAG, EXPIRES, HeaderMap, HeaderName, HeaderValue, IF_MODIFIED_SINCE,
    IF_NONE_MATCH, LAST_MODIFIED, RETRY_AFTER,
};
use serde::{Deserialize, Serialize};

/// How a response may be cached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Policy {
    /// How long the response is fresh, if the site says so.
    pub lifetime: Option<Duration>,
    /// Whether the response must not be saved to disk (`no-store`).
    pub is_temporary: bool,
    pub validator: Validator,
}

impl Policy {
    pub(super) fn read(url: &Url, headers: &HeaderMap) -> Self {
        let orders = headers.get_all(CACHE_CONTROL).iter();
        let orders: Vec<String> = orders
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .map(|order| order.trim().to_ascii_lowercase())
            .collect();
        let has = |name: &str| orders.iter().any(|order| order == name);
        let most = orders.iter().find_map(|order| {
            let seconds = order.strip_prefix("max-age=")?.trim_matches('"');
            // A number that is too large to parse still means a long time.
            let is_number = !seconds.is_empty() && seconds.bytes().all(|it| it.is_ascii_digit());
            is_number.then(|| seconds.parse().unwrap_or(u64::from(u32::MAX)))
        });
        let lifetime = if has("no-cache") {
            Some(Duration::ZERO)
        } else if let Some(most) = most {
            let age = text(headers, AGE).and_then(|age| age.trim().parse().ok());
            Some(Duration::from_secs(most.saturating_sub(age.unwrap_or(0))))
        } else {
            // An `Expires` header without a valid date means that the response
            // has expired.
            let expires = headers.contains_key(EXPIRES);
            expires.then(|| time_to(headers, EXPIRES).unwrap_or_default())
        };
        Self {
            lifetime,
            is_temporary: has("no-store"),
            validator: Validator {
                url: url.to_string(),
                etag: text(headers, ETAG).map(str::to_owned),
                last_modified: text(headers, LAST_MODIFIED).map(str::to_owned),
            },
        }
    }
}

/// The version of a response, as the site named it in `ETag` or
/// `Last-Modified`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Validator {
    /// The final address of the response, after redirects. The version is only
    /// valid for this address.
    url: String,
    etag: Option<String>,
    last_modified: Option<String>,
}

impl Validator {
    /// Whether the site named no version.
    pub(super) fn is_empty(&self) -> bool {
        self.etag.is_none() && self.last_modified.is_none()
    }

    /// Whether this is a version of the content at this address.
    pub(super) fn is_of(&self, url: &Url) -> bool {
        self.url == url.as_str() && !self.is_empty()
    }

    /// The header that makes the site respond with a short "304 Not Modified"
    /// if the content is unchanged.
    pub(super) fn condition(&self, url: &Url) -> HeaderMap {
        let (name, value) = match (&self.etag, &self.last_modified) {
            (Some(etag), _) => (IF_NONE_MATCH, etag),
            (None, Some(since)) => (IF_MODIFIED_SINCE, since),
            (None, None) => return HeaderMap::new(),
        };
        let value = HeaderValue::from_str(value).ok();
        let value = value.filter(|_| self.is_of(url));
        value.map(|value| (name, value)).into_iter().collect()
    }
}

/// How long a site asks to wait before the next request (`Retry-After`).
pub(super) fn delay(headers: &HeaderMap) -> Option<Duration> {
    let seconds = text(headers, RETRY_AFTER)?.trim().parse();
    seconds
        .ok()
        .map(Duration::from_secs)
        .or_else(|| time_to(headers, RETRY_AFTER))
}

/// The time from the site's `Date` header to the date in another header. It
/// only uses the site's clock, so it doesn't matter if this computer's is
/// wrong.
fn time_to(headers: &HeaderMap, name: HeaderName) -> Option<Duration> {
    let date = |text: &str| httpdate::parse_http_date(text).ok();
    let sent = text(headers, DATE).and_then(date)?;
    let then = text(headers, name).and_then(date)?;
    Some(then.duration_since(sent).unwrap_or_default())
}

fn text(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    fn headers(lines: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in lines {
            let name: HeaderName = name.parse().unwrap();
            headers.append(name, HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    fn url(path: &str) -> Url {
        Url::parse("https://a.example").unwrap().join(path).unwrap()
    }

    fn read(lines: &[(&str, &str)]) -> Policy {
        Policy::read(&url("/"), &headers(lines))
    }

    #[test]
    fn the_site_sets_how_long_its_response_is_valid() {
        let date = ("date", "Tue, 22 Dec 2026 08:00:00 GMT");
        let later = ("expires", "Tue, 22 Dec 2026 09:00:00 GMT");
        let order = |value| ("cache-control", value);
        for (lines, lifetime) in [
            (vec![], None),
            (vec![order("public")], None),
            (vec![order("public, Max-Age=3600")], Some(HOUR)),
            (vec![order("public"), order("max-age=3600")], Some(HOUR)),
            (vec![order("max-age=7200"), ("age", "3600")], Some(HOUR)),
            (vec![order("max-age=soon")], None),
            (vec![order("max-age=3600, no-cache")], Some(Duration::ZERO)),
            (vec![date, later], Some(HOUR)),
            // `max-age` takes precedence over `Expires`.
            (vec![date, later, order("max-age=0")], Some(Duration::ZERO)),
            (vec![date, ("expires", "0")], Some(Duration::ZERO)),
            (vec![later], Some(Duration::ZERO)),
        ] {
            assert_eq!(read(&lines).lifetime, lifetime, "{lines:?}");
        }
        let endless = read(&[order("max-age=99999999999999999999")]);
        assert!(endless.lifetime > Some(HOUR * 1000));
        assert!(read(&[order("private, No-Store")]).is_temporary);
        assert!(!read(&[order("private")]).is_temporary);
    }

    #[test]
    fn a_validator_is_only_sent_to_the_address_it_came_from() {
        let tag = ("etag", "W/\"one\"");
        let date = ("last-modified", "Mon, 01 Dec 2025 08:00:00 GMT");
        let ask = |lines: &[(&str, &str)], path| read(lines).validator.condition(&url(path));
        let request = ask(&[tag, date], "/");
        assert_eq!(request, headers(&[("if-none-match", tag.1)]));
        let request = ask(&[date], "/");
        assert_eq!(request, headers(&[("if-modified-since", date.1)]));
        assert!(ask(&[tag, date], "/b").is_empty());
        assert!(ask(&[], "/").is_empty());
    }

    #[test]
    fn the_site_sets_the_time_of_the_next_visit() {
        let date = ("date", "Tue, 22 Dec 2026 08:00:00 GMT");
        let later = ("retry-after", "Tue, 22 Dec 2026 09:00:00 GMT");
        assert_eq!(delay(&headers(&[("retry-after", "3600")])), Some(HOUR));
        assert_eq!(delay(&headers(&[date, later])), Some(HOUR));
        assert_eq!(delay(&headers(&[later])), None);
        assert_eq!(delay(&headers(&[("retry-after", "soon")])), None);
        assert_eq!(delay(&headers(&[])), None);
    }
}
