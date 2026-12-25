//! The visibility that the signed-in user chose for single topics.

use canard_model::topic::{Name, Visibility};
use serde_json::Value;

/// A topic that the signed-in user muted, unmuted or followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preference {
    pub stream_id: i64,
    pub topic: Name,
    pub visibility: Visibility,
}

impl Preference {
    /// Read an entry of `user_topics` in a register response, or a `user_topic`
    /// event.
    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        Some(Self {
            stream_id: value.get("stream_id")?.as_i64()?,
            topic: value.get("topic_name")?.as_str()?.into(),
            visibility: Visibility::from_policy(value.get("visibility_policy")?.as_i64()?),
        })
    }

    /// Read the `user_topics` of the `/api/v1/register` response body.
    pub(crate) fn from_register(body: &Value) -> Vec<Self> {
        let topics = body.get("user_topics").and_then(Value::as_array);
        topics
            .into_iter()
            .flatten()
            .filter_map(Self::from_value)
            .collect()
    }
}
