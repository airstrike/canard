//! Direct messages: the conversations there are, and who may write to whom.

use std::collections::HashSet;
use std::sync::Arc;

use canard_model::people::People;
use serde_json::Value;

/// A conversation the signed-in person had lately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    /// Who is in it.
    pub people: People,
    /// Its newest message.
    pub newest: i64,
}

/// Read the `recent_private_conversations` of the `/api/v1/register` response
/// body. They leave out the signed-in person, who is `me`.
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

/// To whom the signed-in person may write, as far as the server's settings
/// say. It has the last word. Bots and notes to oneself are always allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rights {
    /// Whether they may start a conversation, and not only answer.
    pub starts: bool,
    /// The people of whom one has to be in a conversation. `None` if anyone
    /// goes, and empty if nobody may write any.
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
