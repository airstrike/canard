//! Letting others know that the signed-in person is typing.

use canard_model::place::Place;

use crate::api::message;
use crate::event_queue::typing::Op;
use crate::zulip;
use crate::{error, response};

/// The first feature level where people type in channels.
const CHANNELS: u64 = 58;
/// The first one that takes a channel by a field of its own.
const FIELDS: u64 = 215;

/// Say that typing started or stopped. Servers that have no notices for
/// channels hear of nothing.
pub async fn send(client: &zulip::Client, place: &Place, op: Op) -> error::Result<()> {
    let mut form = vec![("op", op.to_wire().to_owned())];
    match place {
        Place::Direct(people) => {
            form.push(("type", message::direct_type(client).to_owned()));
            form.push(("to", serde_json::json!(people).to_string()));
        }
        Place::Topic { stream_id, topic } => {
            if !client.has(CHANNELS) {
                return Ok(());
            }
            form.push(("type", "stream".to_owned()));
            form.push(("topic", client.topic(topic).to_owned()));
            form.push(if client.has(FIELDS) {
                ("stream_id", stream_id.to_string())
            } else {
                ("to", format!("[{stream_id}]"))
            });
        }
    }
    response::done(client.post("/api/v1/typing").form(&form)).await
}
