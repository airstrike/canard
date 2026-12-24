//! The notification settings that the signed-in user has for a whole
//! organization.

use std::collections::BTreeMap;

use serde_json::Value;

/// A notification setting of the signed-in user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Name {
    /// Notify of every message in channels that have no setting of their own.
    AllMessages,
    /// Notify of direct messages and mentions.
    Personal,
    /// Notify of every message in followed topics.
    FollowedTopics,
    /// Treat mentions of everyone, such as `@all`, like a mention of the user.
    MentionsOfAll,
    /// Send push notifications for direct messages and mentions to the user's
    /// phone while they are offline.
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

    /// The name of the setting in the Zulip API.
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

/// The value of each setting that the server supports. Older servers have
/// fewer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings(BTreeMap<Name, bool>);

impl Settings {
    /// The value of a setting. `None` if the server doesn't support it.
    pub fn get(&self, name: Name) -> Option<bool> {
        self.0.get(&name).copied()
    }

    /// Store the new value of a setting.
    pub fn set(&mut self, name: Name, value: bool) {
        self.0.insert(name, value);
    }

    /// Read the settings from the `/api/v1/register` response body. Before
    /// feature level 89 it has no `user_settings`, and the server sends no
    /// events for changes either.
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

/// Read a `user_settings` event. `None` if it is about a setting that is not in
/// [`Name`].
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
