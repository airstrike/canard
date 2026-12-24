//! Parameters that several requests have in common.

use serde_json::Value;

use crate::Error;
use crate::fields::Fields;
use crate::organization::{Organization, Place, View, topic};

/// Read the destination of a message or a typing notification.
pub fn place(fields: &Fields, organization: &Organization, sender: i64) -> Result<Place, Error> {
    let kind = fields.required("type")?;
    let to = match (kind.as_str(), fields.json("stream_id")) {
        ("stream" | "channel", Some(id)) => id,
        _ => fields.json("to").ok_or(Error::Missing("to"))?,
    };
    match kind.as_str() {
        "stream" | "channel" => {
            // The channel can also be a list with one id.
            let to = to.get(0).unwrap_or(&to);
            let topic = fields
                .text("topic")
                .or_else(|| fields.text("subject"))
                .unwrap_or_default();
            Ok(Place::Channel {
                id: organization.open_channel(to, sender)?.id,
                topic: topic::name(&topic),
            })
        }
        "direct" | "private" => {
            let to = match to {
                Value::Array(people) => people,
                Value::String(people) => people
                    .split(',')
                    .map(|person| Value::from(person.trim()))
                    .collect(),
                person => vec![person],
            };
            if to.is_empty() {
                return Err(Error::bad("Message must have recipients"));
            }
            let people = to
                .iter()
                .map(|person| {
                    organization
                        .person_like(person)
                        .ok_or_else(|| Error::bad(format!("Invalid user {person}")))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Place::direct(people.into_iter().chain([sender])))
        }
        _ => Err(Error::bad("Invalid type")),
    }
}

/// The format in which a request wants its messages.
pub fn view(fields: &Fields, person: i64) -> View {
    View {
        person,
        markdown: fields.flag("apply_markdown").unwrap_or(true),
        empty_topics: fields.flag("allow_empty_topic_name").unwrap_or(false),
    }
}
