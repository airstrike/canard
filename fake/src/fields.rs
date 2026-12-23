//! Request parameters, from the query string and a form body alike.

use std::collections::BTreeMap;

use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::http::header::CONTENT_TYPE;
use serde_json::Value;

use crate::Error;

/// Named parameters. Zulip reads them from the query and the body without
/// distinction, and accepts most values either bare or as JSON.
#[derive(Debug, Clone, Default)]
pub struct Fields(BTreeMap<String, String>);

impl Fields {
    /// Parse a query string.
    pub fn parse(query: &str) -> Self {
        Self(
            form_urlencoded::parse(query.as_bytes())
                .into_owned()
                .collect(),
        )
    }

    /// Give a parameter a value if it has none.
    pub fn default(&mut self, name: &str, value: &str) {
        self.0
            .entry(name.to_string())
            .or_insert_with(|| value.to_string());
    }

    /// Every name and value.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(name, value)| (&**name, &**value))
    }

    /// The text of a parameter, with JSON quotes removed.
    pub fn text(&self, name: &str) -> Option<String> {
        let raw = self.0.get(name)?;
        Some(serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.clone()))
    }

    /// The text of a parameter that must be there.
    pub fn required(&self, name: &'static str) -> Result<String, Error> {
        self.text(name).ok_or(Error::Missing(name))
    }

    /// A parameter as JSON, or as a JSON string if it isn't any.
    pub fn json(&self, name: &str) -> Option<Value> {
        let raw = self.0.get(name)?;
        Some(serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.clone())))
    }

    /// A parameter as an integer.
    pub fn number(&self, name: &str) -> Option<i64> {
        self.text(name)?.parse().ok()
    }

    /// A parameter as a boolean.
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.text(name)?.to_lowercase().parse().ok()
    }

    /// A parameter as a list of integers. A bare number is a list of one.
    pub fn numbers(&self, name: &str) -> Option<Vec<i64>> {
        match self.json(name)? {
            Value::Array(items) => Some(items.iter().filter_map(Value::as_i64).collect()),
            value => Some(value.as_i64().into_iter().collect()),
        }
    }

    /// A parameter as a list of names.
    pub fn names(&self, name: &str) -> Option<Vec<String>> {
        let value = self.json(name)?;
        let items = value.as_array()?;
        Some(
            items
                .iter()
                .filter_map(|item| item.as_str().map(String::from))
                .collect(),
        )
    }
}

impl<S: Send + Sync> FromRequest<S> for Fields {
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Self, Error> {
        let mut fields = Self::parse(request.uri().query().unwrap_or_default());
        let is_form = request
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|kind| kind.to_str().ok())
            .is_some_and(|kind| kind.starts_with("application/x-www-form-urlencoded"));
        if is_form {
            let body = Bytes::from_request(request, state)
                .await
                .map_err(|error| Error::bad(error.to_string()))?;
            fields.0.extend(form_urlencoded::parse(&body).into_owned());
        }
        Ok(fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_bare_or_as_json() {
        let fields = Fields::parse("a=design&b=%22design%22&c=[1,2]&d=7&e=true");
        assert_eq!(fields.text("a"), fields.text("b"));
        assert_eq!(fields.numbers("c"), Some(vec![1, 2]));
        assert_eq!(fields.numbers("d"), Some(vec![7]));
        assert_eq!(fields.flag("e"), Some(true));
    }
}
