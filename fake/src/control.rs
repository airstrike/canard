//! Requests that change the server's behavior while it runs.

use std::collections::BTreeSet;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use serde_json::{Value, json};

use crate::Error;
use crate::fields::Fields;
use crate::organization::person::{Presence, Role};
use crate::organization::{Place, Typing, channel, direct, topic};
use crate::reply::Reply;
use crate::seed::chatter;
use crate::server::Shared;

/// How long someone types if the request has no `seconds`.
const TYPING_SECONDS: u64 = 10;

/// All routes under `/fake`.
pub fn router(shared: Shared) -> Router {
    Router::new()
        .route("/fake", get(status))
        .route("/fake/set", post(change))
        .route("/fake/reset", post(reset))
        .route("/fake/expire", post(expire))
        .route("/fake/message", post(message))
        .route("/fake/typing", post(typing))
        .route("/fake/presence", post(presence))
        .route("/fake/role", post(role))
        .route("/fake/direct", post(direct))
        .route("/fake/deactivate", post(deactivate))
        .route("/fake/setting", post(setting))
        .with_state(shared)
}

/// Change one setting: a condition, or the interval of `chatter`.
pub fn set(shared: &Shared, name: &str, value: &str) -> Result<(), Error> {
    if name == "chatter" {
        let seconds: Option<f32> = value.parse().ok();
        let seconds = seconds
            .and_then(|seconds| Duration::try_from_secs_f32(seconds).ok())
            .ok_or_else(|| Error::bad("chatter is a number of seconds, or 0 for none"))?;
        let chatter = (!seconds.is_zero()).then(|| tokio::spawn(chat(shared.clone(), seconds)));
        shared.replace_chatter(chatter);
        return Ok(());
    }
    let mut conditions = shared.conditions().borrow().clone();
    conditions.set(name, value)?;
    shared.conditions().send_replace(conditions);
    Ok(())
}

/// Send the lines of [`chatter`] over and over, each after a typing
/// notification.
async fn chat(shared: Shared, every: Duration) {
    for line in chatter::LINES.iter().cycle() {
        let target = shared.read(|organization| {
            let sender = organization.person_like(&json!(line.sender))?;
            let place = if line.channel.is_empty() {
                let everyone: BTreeSet<_> = organization
                    .queues
                    .iter()
                    .map(|queue| queue.person)
                    .collect();
                let reader = everyone.into_iter().find(|person| *person != sender)?;
                Place::direct([sender, reader])
            } else {
                Place::Channel {
                    id: organization.channel_like(&json!(line.channel))?.id,
                    topic: line.topic.to_string(),
                }
            };
            Some((sender, place))
        });
        let Some((sender, place)) = target else {
            // This community doesn't have the sender or the channel of the
            // line.
            tokio::time::sleep(Duration::from_millis(20)).await;
            continue;
        };
        let _ = shared.change(|organization| organization.typing(sender, &place, Typing::Started));
        tokio::time::sleep(every).await;
        let sent = shared.change(|organization| {
            organization.typing(sender, &place, Typing::Stopped)?;
            organization.send(sender, place, line.words, None)
        });
        if let Err(error) = sent {
            tracing::warn!("a timed message was refused: {error}");
        }
    }
}

async fn status(State(shared): State<Shared>) -> Reply {
    let conditions = shared.conditions().borrow().describe();
    shared.read(|organization| {
        json!({
            "organization": organization.name,
            "url": organization.url,
            "conditions": conditions,
            "queues": organization.queues.len(),
            "messages": organization.messages.len(),
            "logins": organization
                .people
                .iter()
                .filter(|person| person.is_active() && person.role != Role::Bot)
                .map(|person| &person.email)
                .collect::<Vec<_>>(),
            "channels": organization
                .channels
                .iter()
                .map(|channel| channel.name)
                .collect::<Vec<_>>(),
        })
        .into()
    })
}

async fn change(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    for (name, value) in fields.iter() {
        set(&shared, name, value)?;
    }
    Ok(Reply::done())
}

async fn reset(State(shared): State<Shared>) -> Reply {
    shared.conditions().send_replace(Default::default());
    shared.replace_chatter(None);
    Reply::done()
}

async fn expire(State(shared): State<Shared>) -> Reply {
    shared.change(|organization| organization.queues.clear());
    Reply::done()
}

/// Send a message from `from` with this `content`, to a `channel` and `topic`
/// or directly `to` someone.
async fn message(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    let content = fields.required("content")?;
    let (sender, place) = scene(&shared, &fields)?;
    let id = shared.change(|organization| organization.send(sender, place, &content, None))?;
    Ok(json!({"id": id}).into())
}

/// Show `from` as typing for some `seconds`.
async fn typing(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    let (sender, place) = scene(&shared, &fields)?;
    let seconds = fields
        .number("seconds")
        .and_then(|seconds| u64::try_from(seconds).ok())
        .unwrap_or(TYPING_SECONDS);
    shared.change(|organization| organization.typing(sender, &place, Typing::Started))?;
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        shared.change(|organization| organization.typing(sender, &place, Typing::Stopped))
    });
    Ok(Reply::done())
}

/// Set the presence of `from` to `active` or `idle`.
async fn presence(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    let status = match fields.required("status")?.as_str() {
        "active" => Presence::Active,
        "idle" => Presence::Idle,
        _ => return Err(Error::bad("status is active or idle")),
    };
    shared.change(|organization| {
        let person = organization
            .person_like(&json!(fields.required("from")?))
            .ok_or_else(|| Error::bad("nobody here has that name"))?;
        organization.arrive(person, status);
        Ok(Reply::done())
    })
}

/// Set the role of `from` to `owner`, `admin`, `moderator`, `member` or
/// `guest`.
async fn role(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    let role = match fields.required("role")?.as_str() {
        "owner" => Role::Owner,
        "admin" => Role::Admin,
        "moderator" => Role::Moderator,
        "member" => Role::Member,
        "guest" => Role::Guest,
        _ => {
            return Err(Error::bad(
                "role is owner, admin, moderator, member or guest",
            ));
        }
    };
    shared.change(|organization| {
        let person = organization
            .person_like(&json!(fields.required("from")?))
            .ok_or_else(|| Error::bad("nobody here has that name"))?;
        organization.promote(person, role)?;
        Ok(Reply::done())
    })
}

/// Set who may `start` direct conversations, and who must be part of each one
/// (`with`): `everyone`, `admins` or `nobody`.
async fn direct(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    let group = |name: &str, now: i64| match fields.text(name).as_deref() {
        None => Ok(now),
        Some("everyone") => Ok(channel::EVERYONE.0),
        Some("admins") => Ok(channel::ADMINISTRATORS.0),
        Some("nobody") => Ok(channel::NOBODY.0),
        Some(_) => Err(Error::bad("a group is everyone, admins or nobody")),
    };
    shared.change(|organization| {
        organization.set_direct(direct::Policy {
            start: group("start", organization.direct.start)?,
            with: group("with", organization.direct.with)?,
        });
        Ok(Reply::done())
    })
}

/// Deactivate the account of `from`.
async fn deactivate(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    let from = fields.required("from")?;
    shared.change(|organization| {
        let person = organization
            .person_like(&json!(from))
            .ok_or_else(|| Error::bad("nobody here has that name"))?;
        organization.deactivate(person)?;
        Ok(Reply::done())
    })
}

/// Turn one of the settings of `from` on or off.
async fn setting(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    let name = fields.required("name")?;
    let value = fields.flag("value").ok_or(Error::Missing("value"))?;
    let from = fields.required("from")?;
    shared.change(|organization| {
        let person = organization
            .person_like(&json!(from))
            .ok_or_else(|| Error::bad("nobody here has that name"))?;
        organization.set(person, &name, value);
        Ok(Reply::done())
    })
}

fn scene(shared: &Shared, fields: &Fields) -> Result<(i64, Place), Error> {
    shared.read(|organization| {
        let person = |name: &str| {
            organization
                .person_like(&Value::from(name))
                .ok_or_else(|| Error::bad(format!("nobody here is called {name}")))
        };
        let sender = person(&fields.required("from")?)?;
        if let Some(to) = fields.text("to") {
            let people = to
                .split(',')
                .map(|name| person(name.trim()))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok((sender, Place::direct(people.into_iter().chain([sender]))));
        }
        let channel = fields.required("channel")?;
        Ok((
            sender,
            Place::Channel {
                id: organization.open_channel(&Value::from(channel), sender)?.id,
                topic: topic::name(&fields.text("topic").unwrap_or_default()),
            },
        ))
    })
}
