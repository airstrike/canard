//! Counts the reactions below a message by emoji.

use canard_model::emoji::Emoji;
use canard_model::reaction::Reaction;

/// An emoji that users reacted to a message with, and how many did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tally {
    pub emoji: Emoji,
    pub count: usize,
    /// Whether the signed-in user is one of them.
    pub own: bool,
}

/// Count reactions by emoji, in the order they first came.
pub fn tally(reactions: &[Reaction], own: Option<i64>) -> Vec<Tally> {
    let mut tallies: Vec<Tally> = Vec::new();
    for reaction in reactions {
        let is_own = own == Some(reaction.user_id);
        let emoji = reaction.emoji();
        match tallies.iter_mut().find(|tally| tally.emoji.is_same(&emoji)) {
            Some(tally) => {
                tally.count += 1;
                tally.own |= is_own;
            }
            None => tallies.push(Tally {
                emoji,
                count: 1,
                own: is_own,
            }),
        }
    }
    tallies
}

#[cfg(test)]
mod tests {
    use super::*;
    use canard_model::emoji::Kind;

    #[test]
    fn one_emoji_by_two_names_is_counted_together() {
        let reaction = |name: &str, code: &str, kind, user_id| Reaction {
            emoji_name: name.into(),
            emoji_code: code.into(),
            kind,
            user_id,
        };
        let reactions = [
            reaction("+1", "1f44d", Kind::Unicode, 1),
            reaction("+1", "4", Kind::Custom, 1),
            reaction("thumbs_up", "1f44d", Kind::Unicode, 2),
        ];
        let tallies = tally(&reactions, Some(2));
        let counts: Vec<_> = tallies.iter().map(|it| (it.count, it.own)).collect();
        assert_eq!(counts, [(2, true), (1, false)]);
    }
}
