//! The people of a direct conversation.

use serde::{Deserialize, Serialize};

/// Everyone in a direct conversation, the signed-in person included. They are
/// what tells one conversation from another, whoever names them in whatever
/// order. Just one person is in the notes they write to themselves.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(from = "Vec<i64>", into = "Vec<i64>")]
pub struct People(Vec<i64>);

impl People {
    /// The conversation between the people with these ids.
    pub fn new(ids: impl IntoIterator<Item = i64>) -> Self {
        let mut ids: Vec<i64> = ids.into_iter().collect();
        ids.sort_unstable();
        ids.dedup();
        Self(ids)
    }

    /// The ids of everyone, in order.
    pub fn ids(&self) -> &[i64] {
        &self.0
    }

    /// Everyone but the person with the id `me`.
    pub fn others(&self, me: i64) -> impl Iterator<Item = i64> {
        self.0.iter().copied().filter(move |id| *id != me)
    }

    /// Whether there are more than two.
    pub fn is_group(&self) -> bool {
        self.0.len() > 2
    }
}

impl From<Vec<i64>> for People {
    fn from(ids: Vec<i64>) -> Self {
        Self::new(ids)
    }
}

impl From<People> for Vec<i64> {
    fn from(people: People) -> Self {
        people.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_the_same_whoever_names_it() {
        assert_eq!(People::new([7, 2, 7]), People::new([2, 7]));
        assert_ne!(People::new([2, 7]), People::new([2, 7, 8]));
        assert_eq!(People::new([7, 2]).others(2).collect::<Vec<_>>(), [7]);
        assert_eq!(People::new([2]).others(2).count(), 0);
        let read: People = serde_json::from_str("[7, 2]").unwrap();
        assert_eq!(read, People::new([2, 7]));
    }
}
