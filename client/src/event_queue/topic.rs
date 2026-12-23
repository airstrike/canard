//! What the signed-in person chose for single topics.

use canard_model::topic::Visibility;
use serde_json::Value;

/// How much the signed-in person wants to hear of a topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preference {
    pub stream_id: i64,
    pub topic: String,
    pub visibility: Visibility,
}

impl Preference {
    /// Read one of the `user_topics` of a register response, or an event of
    /// the type `user_topic`.
    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        Some(Self {
            stream_id: value.get("stream_id")?.as_i64()?,
            topic: value.get("topic_name")?.as_str()?.to_owned(),
            visibility: Visibility::from_policy(value.get("visibility_policy")?.as_i64()?),
        })
    }

    /// Read what the `/api/v1/register` response body has of topics.
    pub(crate) fn from_register(body: &Value) -> Vec<Self> {
        let topics = body.get("user_topics").and_then(Value::as_array);
        topics
            .into_iter()
            .flatten()
            .filter_map(Self::from_value)
            .collect()
    }
}
