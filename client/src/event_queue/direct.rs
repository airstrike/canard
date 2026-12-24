//! Recent direct conversations, and who the signed-in user may write to.

use std::collections::HashSet;
use std::sync::Arc;

use canard_model::people::People;
use serde_json::Value;

/// A recent direct conversation of the signed-in user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    /// Everyone in it, including the signed-in user.
    pub people: People,
    /// The id of its newest message.
    pub newest: i64,
}

/// Read the `recent_private_conversations` of the `/api/v1/register` response
/// body. They leave out the signed-in user, whose id is `me`, so it is added.
pub(super) fn recent(body: &Value, me: i64) -> Vec<Recent> {
    let list = body.get("recent_private_conversations");
    let list = list.and_then(Value::as_array).into_iter().flatten();
    list.filter_map(|it| {
        let others = it.get("user_ids")?.as_array()?;
        let others = others.iter().filter_map(Value::as_i64);
        Some(Recent {
            people: People::new(others.chain([me])),
            newest: it.get("max_message_id")?.as_i64()?,
        })
    })
    .collect()
}

/// Who the signed-in user may send direct messages to, according to the
/// settings of the server. The server can still reject a message. Messages to
/// bots and to oneself are always allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rights {
    /// Whether they may start a conversation. If not, they can only reply.
    pub starts: bool,
    /// At least one of these people has to be in the conversation. `None` if
    /// there is no such rule, and empty if direct messages are disabled.
    pub with: Option<Arc<HashSet<i64>>>,
}

impl Default for Rights {
    fn default() -> Self {
        Self {
            starts: true,
            with: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_recent_conversations_include_oneself() {
        let body = json!({"recent_private_conversations": [
            {"max_message_id": 9, "user_ids": [7, 3]},
            {"max_message_id": 8, "user_ids": []},
        ]});
        let expected = [(vec![1, 3, 7], 9), (vec![1], 8)];
        let found = recent(&body, 1);
        let found: Vec<_> = found
            .iter()
            .map(|it| (it.people.ids().to_vec(), it.newest))
            .collect();
        assert_eq!(found, expected);
        assert!(recent(&json!({}), 1).is_empty());
    }
}
