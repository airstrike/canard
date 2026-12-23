//! Emoji by the names Zulip gives them.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Value, json};

use super::Organization;
use crate::Error;

/// An emoji a message can be answered with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emoji {
    pub name: String,
    pub code: String,
    pub custom: bool,
}

/// The organization's own emoji, by id.
pub const CUSTOM: &[(&str, &str)] = &[("1", "lantern"), ("2", "tide"), ("3", "ducky")];

/// The names that Zulip has for Unicode's emoji, as in the file that its
/// servers offer. They come from `emoji_names.py` in Zulip's repository, which
/// is under the Apache License 2.0.
const NAMES: &str = include_str!("emoji.json");

/// The code of each name.
static CODES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut file: Value = serde_json::from_str(NAMES).expect("the file is JSON");
    let names: HashMap<String, Vec<String>> =
        serde_json::from_value(file["code_to_names"].take()).expect("it holds names by code");
    names
        .into_iter()
        .flat_map(|(code, names)| names.into_iter().map(move |name| (name, code.clone())))
        .collect()
});

impl Emoji {
    /// Look an emoji up by name.
    pub fn named(name: &str) -> Option<Self> {
        if let Some((code, name)) = CUSTOM.iter().find(|(_, found)| *found == name) {
            return Some(Self {
                name: name.to_string(),
                code: code.to_string(),
                custom: true,
            });
        }
        CODES.get(name).map(|code| Self {
            name: name.to_owned(),
            code: code.clone(),
            custom: false,
        })
    }

    /// The kind of emoji, as the API names it.
    pub fn kind(&self) -> &'static str {
        if self.custom {
            "realm_emoji"
        } else {
            "unicode_emoji"
        }
    }
}

impl Organization {
    /// The `realm_emoji` object of the API.
    pub fn custom_emoji(&self) -> Value {
        let describe = |(id, name): &(&str, &str)| {
            let emoji = json!({
                "id": id,
                "name": name,
                "source_url": format!("/user_avatars/2/emoji/images/{id}.png"),
                "still_url": null,
                "deactivated": self.retired_emoji.contains(id),
                "author_id": 8,
            });
            (id.to_string(), emoji)
        };
        CUSTOM.iter().map(describe).collect()
    }

    /// Let an emoji of the organization no longer be chosen.
    pub fn retire_emoji(&mut self, name: &str) -> Result<(), Error> {
        let (id, _) = CUSTOM
            .iter()
            .find(|(id, known)| *known == name && !self.retired_emoji.contains(id))
            .ok_or_else(|| Error::bad(format!("Emoji '{name}' does not exist")))?;
        self.retired_emoji.push(id);
        self.publish("realm_emoji", |organization, _| {
            vec![json!({"op": "update", "realm_emoji": organization.custom_emoji()})]
        });
        Ok(())
    }
}

/// The file at `server_emoji_data_url`: every name of every code.
pub fn unicode_names() -> &'static str {
    NAMES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_are_found_by_name_only() {
        assert_eq!(Emoji::named("tada").unwrap().code, "1f389");
        assert_eq!(Emoji::named("ducky").unwrap().kind(), "realm_emoji");
        assert_eq!(Emoji::named("1f389"), None);
        assert_eq!(Emoji::named("31"), None);
    }
}
