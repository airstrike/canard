//! People, their presence and the organization's emoji.

use axum::extract::{Path, State};
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use serde_json::{Value, json};

use super::caller::Caller;
use super::event;
use crate::Error;
use crate::fields::Fields;
use crate::organization::person::Presence;
use crate::organization::{Person, now, unicode_names};
use crate::reply::Reply;
use crate::server::Shared;

/// All accounts, including bots and deactivated ones.
pub async fn list(State(shared): State<Shared>, _: Caller) -> Reply {
    shared.read(|organization| {
        let members: Vec<_> = organization.people.iter().map(Person::to_value).collect();
        json!({"members": members}).into()
    })
}

/// The caller's own account.
pub async fn me(State(shared): State<Shared>, Caller(me): Caller) -> Result<Reply, Error> {
    find(&shared, &json!(me)).map(Reply::from)
}

/// One account, by id or email.
pub async fn one(
    State(shared): State<Shared>,
    _: Caller,
    Path(id): Path<String>,
) -> Result<Reply, Error> {
    let user = find(&shared, &Value::from(id))?;
    Ok(json!({"user": user}).into())
}

/// When one person was last active or idle.
pub async fn presence(
    State(shared): State<Shared>,
    _: Caller,
    Path(id): Path<String>,
) -> Result<Reply, Error> {
    shared.read(|organization| {
        let record = organization
            .person_like(&Value::from(id))
            .and_then(|id| organization.person(id))
            .and_then(|person| person.slim_presence(now()))
            .ok_or_else(|| Error::bad("No presence data for this user."))?;
        let (active, idle) = (&record["active_timestamp"], &record["idle_timestamp"]);
        let status = if active.as_i64() >= idle.as_i64() {
            json!({"status": "active", "timestamp": active})
        } else {
            json!({"status": "idle", "timestamp": idle})
        };
        Ok(json!({"presence": {"website": status, "aggregated": status}}).into())
    })
}

/// When each person was last active or idle.
pub async fn presences(State(shared): State<Shared>, _: Caller) -> Reply {
    shared.read(|organization| {
        json!({
            "presences": event::presences(&organization.people),
            "server_timestamp": now(),
        })
        .into()
    })
}

/// Set the caller's presence to active or idle.
pub async fn report_presence(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let presence = match fields.required("status")?.as_str() {
        "active" => Presence::Active,
        "idle" => Presence::Idle,
        status => return Err(Error::bad(format!("Invalid status: {status}"))),
    };
    Ok(shared.change(|organization| {
        organization.arrive(me, presence);
        json!({
            "presences": event::presences(&organization.people),
            "server_timestamp": now(),
        })
        .into()
    }))
}

/// The organization's custom emoji.
pub async fn emoji(State(shared): State<Shared>, _: Caller) -> Reply {
    shared.read(|organization| json!({"emoji": organization.custom_emoji()}).into())
}

/// Deactivate a custom emoji.
pub async fn retire_emoji(
    State(shared): State<Shared>,
    _: Caller,
    Path(name): Path<String>,
) -> Result<Reply, Error> {
    shared.change(|organization| organization.retire_emoji(&name))?;
    Ok(Reply::done())
}

/// The names of all Unicode emoji. Like the real file, it needs no API key.
pub async fn emoji_names() -> impl IntoResponse {
    ([(CONTENT_TYPE, "application/json")], unicode_names())
}

fn find(shared: &Shared, like: &Value) -> Result<Value, Error> {
    shared.read(|organization| {
        organization
            .person_like(like)
            .and_then(|id| organization.person(id))
            .map(Person::to_value)
            .ok_or_else(|| Error::bad("No such user"))
    })
}
