//! The custom emoji of the organization.

use canard_model::emoji::Custom;
use serde_json::Value;

/// Read the `realm_emoji` of a register response or of an event. Both contain
/// the whole list.
pub(crate) fn from_value(body: &Value) -> Option<Vec<Custom>> {
    let emoji = body.get("realm_emoji")?.as_object()?;
    let read = emoji.iter().filter_map(|(id, value)| {
        let text = |key| value.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Custom {
            id: id.clone(),
            name: text("name")?,
            source_url: text("source_url")?,
            still_url: text("still_url"),
            deactivated: value.get("deactivated").and_then(Value::as_bool) == Some(true),
        })
    });
    Some(read.collect())
}
