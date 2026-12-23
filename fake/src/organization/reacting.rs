//! Adding reactions and taking them back.

use super::*;

impl Organization {
    /// Add a reaction, or take it back.
    pub fn react(
        &mut self,
        person: i64,
        id: i64,
        emoji: Emoji,
        change: Change,
    ) -> Result<(), Error> {
        let reaction = Reaction { person, emoji };
        let is_retired = reaction.emoji.custom
            && self
                .retired_emoji
                .iter()
                .any(|id| *id == reaction.emoji.code);
        let message = self.message_mut(id, person)?;
        // One emoji can go by several names.
        let position = message
            .reactions
            .iter()
            .position(|other| other.person == person && other.emoji.code == reaction.emoji.code);
        match (position, change) {
            (Some(_), Change::Add) => return Err(Error::bad("Reaction already exists.")),
            (None, Change::Remove) => return Err(Error::bad("Reaction doesn't exist.")),
            (None, Change::Add) if is_retired => {
                return Err(Error::bad("Invalid custom emoji."));
            }
            (None, Change::Add) => message.reactions.push(reaction.clone()),
            (Some(position), Change::Remove) => {
                message.reactions.remove(position);
            }
        }
        let message = message.clone();
        self.publish("reaction", |organization, queue| {
            if !organization.is_visible(&message, queue.person) {
                return Vec::new();
            }
            let mut event = organization.describe_reaction(&reaction);
            event["op"] = json!(change.op());
            event["message_id"] = json!(id);
            vec![event]
        });
        Ok(())
    }
}
