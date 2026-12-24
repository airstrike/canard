//! The custom profile fields of an organization.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A custom profile field, such as pronouns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub id: i64,
    pub name: String,
    pub kind: Kind,
}

/// The type of a field, which decides how its values are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Kind {
    /// A line of text. Also used for types that are not known here.
    #[default]
    Text,
    /// Text with several lines.
    Paragraph,
    /// One of several options. Maps the values to their labels.
    Choice(BTreeMap<String, String>),
    /// A date, such as `2026-12-22`.
    Date,
    /// A web address.
    Link,
    /// The ids of users, as a JSON list.
    People,
    Pronouns,
}

impl Field {
    /// Read an entry of `custom_profile_fields`. The server sends them in the
    /// order that they are shown in.
    pub fn from_value(value: &Value) -> Option<Self> {
        let kind = match value.get("type")?.as_i64()? {
            3 => {
                let words = value.get("field_data").and_then(Value::as_str);
                let words = words.and_then(|it| serde_json::from_str::<Value>(it).ok());
                let choices = words.as_ref().and_then(Value::as_object).into_iter();
                let choices = choices.flatten().filter_map(|(key, choice)| {
                    Some((key.clone(), choice.get("text")?.as_str()?.to_owned()))
                });
                Kind::Choice(choices.collect())
            }
            2 => Kind::Paragraph,
            4 => Kind::Date,
            5 => Kind::Link,
            6 => Kind::People,
            8 => Kind::Pronouns,
            _ => Kind::Text,
        };
        Some(Self {
            id: value.get("id")?.as_i64()?,
            name: value.get("name")?.as_str()?.to_owned(),
            kind,
        })
    }
}

/// Read the `profile_data` of a user: the value of each field that isn't empty,
/// by the id of the field.
pub(crate) fn values(user: &Value) -> BTreeMap<i64, String> {
    let data = user.get("profile_data").and_then(Value::as_object);
    let values = data.into_iter().flatten().filter_map(|(id, it)| {
        let value = it.get("value")?.as_str()?.trim();
        Some((id.parse().ok()?, value.to_owned()))
    });
    values.filter(|(_, value)| !value.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_field_with_choices_knows_their_words() {
        let field = json!({
            "id": 4,
            "type": 3,
            "name": "Favorite tide",
            "field_data": r#"{"0": {"text": "Low", "order": "1"}, "1": {"text": "High", "order": "2"}}"#,
        });
        let field = Field::from_value(&field).unwrap();
        let words = [("0", "Low"), ("1", "High")];
        let words = words.map(|(key, word)| (key.to_owned(), word.to_owned()));
        assert_eq!(field.kind, Kind::Choice(words.into()));
    }

    #[test]
    fn only_what_was_filled_in_is_kept() {
        let user = json!({"profile_data": {
            "1": {"value": "they/them"}, "2": {"value": ""}, "3": {"value": null},
        }});
        assert_eq!(values(&user), BTreeMap::from([(1, "they/them".to_owned())]));
        assert!(values(&json!({})).is_empty());
    }
}
