//! Adding and removing reactions to messages.

use canard_model::emoji::Emoji;

use crate::error;
use crate::response;
use crate::zulip;

/// The parameters that identify an emoji in a request. A custom emoji can have
/// the same name as a Unicode one, so the code and type are sent too.
fn fields(emoji: &Emoji) -> Vec<(&str, &str)> {
    let mut fields = vec![("emoji_name", emoji.name.as_str())];
    if !emoji.code.is_empty() {
        fields.push(("emoji_code", emoji.code.as_str()));
        fields.push(("reaction_type", emoji.kind.as_str()));
    }
    fields
}

/// Add an emoji reaction to a message.
pub async fn add(client: &zulip::Client, message_id: i64, emoji: &Emoji) -> error::Result<()> {
    let request = client
        .post(&format!("/api/v1/messages/{message_id}/reactions"))
        .form(&fields(emoji));
    response::done(request).await
}

/// Remove an emoji reaction from a message.
pub async fn remove(client: &zulip::Client, message_id: i64, emoji: &Emoji) -> error::Result<()> {
    let request = client
        .delete(&format!("/api/v1/messages/{message_id}/reactions"))
        .form(&fields(emoji));
    response::done(request).await
}
