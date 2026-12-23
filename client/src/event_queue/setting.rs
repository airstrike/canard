//! What the signed-in person chose for all of an organization.

use std::collections::BTreeMap;

use serde_json::Value;

/// A setting that says what a person is notified of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Name {
    /// Every message in a channel that has no setting of its own.
    AllMessages,
    /// Direct messages, and messages that mention the person.
    Personal,
    /// Every message in a topic that the person follows.
    FollowedTopics,
    /// Messages that mention everyone at once, as if they named the person.
    MentionsOfAll,
    /// Phones hear of direct messages and mentions while the person is away.
    MobilePush,
}

impl Name {
    const ALL: [Self; 5] = [
        Self::AllMessages,
        Self::Personal,
        Self::FollowedTopics,
        Self::MentionsOfAll,
        Self::MobilePush,
    ];

    /// What Zulip calls it.
    pub(crate) fn to_wire(self) -> &'static str {
        match self {
            Self::AllMessages => "enable_stream_desktop_notifications",
            Self::Personal => "enable_desktop_notifications",
            Self::FollowedTopics => "enable_followed_topic_desktop_notifications",
            Self::MentionsOfAll => "wildcard_mentions_notify",
            Self::MobilePush => "enable_offline_push_notifications",
        }
    }

    fn from_wire(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.to_wire() == name)
    }
}

/// The settings that a server has, with what was chosen. An older server has
/// fewer of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings(BTreeMap<Name, bool>);

impl Settings {
    /// What was chosen, if the server has this setting.
    pub fn get(&self, name: Name) -> Option<bool> {
        self.0.get(&name).copied()
    }

    /// Take in what is chosen now.
    pub fn set(&mut self, name: Name, value: bool) {
        self.0.insert(name, value);
    }

    /// Read the `/api/v1/register` response body. Before feature level 89 it
    /// has no `user_settings`, and there is no way to hear of changes either.
    pub(super) fn from_register(body: &Value) -> Self {
        let settings = body.get("user_settings");
        let known = Name::ALL.into_iter().filter_map(|name| {
            let value = settings?.get(name.to_wire())?.as_bool()?;
            Some((name, value))
        });
        Self(known.collect())
    }
}

impl FromIterator<(Name, bool)> for Settings {
    fn from_iter<T: IntoIterator<Item = (Name, bool)>>(settings: T) -> Self {
        Self(settings.into_iter().collect())
    }
}

/// Read a `user_settings` event, if it is about one of these settings.
pub(super) fn from_event(event: &Value) -> Option<(Name, bool)> {
    let name = Name::from_wire(event.get("property")?.as_str()?)?;
    Some((name, event.get("value")?.as_bool()?))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_settings_that_the_server_has_are_known() {
        assert_eq!(Settings::from_register(&json!({})), Settings::default());
        let body = json!({"user_settings": {
            "enable_stream_desktop_notifications": false,
            "wildcard_mentions_notify": true,
            "enable_offline_push_notifications": null,
            "enable_sounds": true,
        }});
        let settings = Settings::from_register(&body);
        assert_eq!(settings.get(Name::AllMessages), Some(false));
        assert_eq!(settings.get(Name::MentionsOfAll), Some(true));
        assert_eq!(settings.get(Name::MobilePush), None);
        assert_eq!(settings.get(Name::FollowedTopics), None);
    }

    #[test]
    fn an_event_is_read_if_it_is_about_a_known_setting() {
        let read = |property: &str, value: Value| {
            from_event(&json!({"type": "user_settings", "op": "update",
                "property": property, "value": value}))
        };
        for name in Name::ALL {
            assert_eq!(read(name.to_wire(), json!(true)), Some((name, true)));
        }
        assert_eq!(read("enable_sounds", json!(true)), None);
        assert_eq!(read("wildcard_mentions_notify", json!("odd")), None);
    }
}
