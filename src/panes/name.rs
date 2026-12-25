//! The color of a user's name.

use canard_model::user::{Role, User};
use ui::component::{Rank, Tone};

/// Which names have a color. Owners, administrators and moderators always have
/// the color of their role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// Everyone else has the normal text color.
    #[default]
    Plain,
    /// Everyone else has a color that depends on their id.
    Colorful,
}

impl Style {
    /// The color for the name of the user with this id. `user` is `None` if the
    /// server did not send them.
    pub fn tone(self, id: i64, user: Option<&User>) -> Tone {
        match (user.and_then(rank), self) {
            (Some(rank), _) => Tone::Rank(rank),
            (None, Self::Plain) => Tone::Body,
            (None, Self::Colorful) => Tone::Peer(id),
        }
    }
}

/// The role of a user if it is above that of a member. `None` for bots.
pub fn rank(user: &User) -> Option<Rank> {
    match user.role {
        _ if user.is_bot => None,
        Role::Owner => Some(Rank::Owner),
        Role::Administrator => Some(Rank::Administrator),
        Role::Moderator => Some(Rank::Moderator),
        Role::Member | Role::Guest => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn a_name_has_the_color_of_the_rank_or_else_that_of_the_setting() {
        let mut user = fixture::org().users.remove(0);
        for (role, rank) in [
            (Role::Owner, Rank::Owner),
            (Role::Administrator, Rank::Administrator),
            (Role::Moderator, Rank::Moderator),
        ] {
            user.role = role;
            for style in [Style::Plain, Style::Colorful] {
                assert_eq!(style.tone(user.id, Some(&user)), Tone::Rank(rank));
            }
        }
        for role in [Role::Member, Role::Guest] {
            user.role = role;
            assert_eq!(Style::Plain.tone(user.id, Some(&user)), Tone::Body);
            let own = Tone::Peer(user.id);
            assert_eq!(Style::Colorful.tone(user.id, Some(&user)), own);
        }
    }

    #[test]
    fn someone_who_left_has_no_rank() {
        assert_eq!(Style::Plain.tone(7, None), Tone::Body);
        assert_eq!(Style::Colorful.tone(7, None), Tone::Peer(7));
    }
}
