//! Event queues.

use std::time::Duration;

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tokio::time::{Instant, timeout_at};

use super::caller::Caller;
use super::{account, fault};
use crate::Error;
use crate::fields::Fields;
use crate::organization::person::{Person, Presence, Role};
use crate::organization::queue::Capabilities;
use crate::organization::{Queue, View, channel, now};
use crate::reply::Reply;
use crate::server::Shared;

/// Register an event queue, and return the current state of the organization.
pub async fn register(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let kinds = fields.names("event_types");
    let fetched = fields.names("fetch_event_types").or_else(|| kinds.clone());
    let wants = |kind: &str| {
        fetched
            .as_ref()
            .is_none_or(|kinds| kinds.iter().any(|wanted| wanted == kind))
    };
    let declared: Option<Value> = fields.json("client_capabilities");
    if declared
        .as_ref()
        .is_some_and(|declared| declared.get("notification_settings_null").is_none())
    {
        return Err(Error::bad(
            "client_capabilities[\"notification_settings_null\"] field is missing: Field required",
        ));
    }
    let capabilities = Capabilities::from_value(declared.as_ref());
    let markdown = fields.flag("apply_markdown").unwrap_or(false);

    let is_old = shared.conditions().borrow().old;
    let feature_level = if is_old { 333 } else { 421 };

    shared.change(|organization| {
        organization.arrive(me, Presence::Active);
        organization.opened += 1;
        let id = format!("fake:{}", organization.opened);
        organization.queues.push(
            Queue::new(id.clone(), me, capabilities)
                .kinds(kinds)
                .markdown(markdown),
        );

        let view = View {
            person: me,
            markdown,
            empty_topics: capabilities.empty_topics,
        };
        let mut state = json!({
            "queue_id": id,
            "last_event_id": -1,
            "zulip_version": "11.0-fake",
            "zulip_feature_level": feature_level,
            "zulip_merge_base": "11.0-fake",
            "event_queue_longpoll_timeout_seconds": 90,
        });
        if wants("realm") {
            state["realm_name"] = json!(organization.name);
            state["realm_description"] = json!(organization.description);
            state["realm_url"] = json!(organization.url);
            state["realm_uri"] = json!(organization.url);
            state["realm_icon_url"] = json!("/user_avatars/2/realm/icon.png?version=1");
            state["realm_icon_source"] = json!("U");
            if !is_old {
                state["realm_topics_policy"] = json!(match organization.topics {
                    channel::Topics::Named => "disable_empty_topic",
                    _ => "allow_empty_topic",
                });
            }
            state["realm_new_stream_announcements_stream_id"] = json!(-1);
            state["realm_empty_topic_display_name"] = json!("general chat");
            state["realm_allow_message_editing"] = json!(true);
            for (action, group) in [
                ("delete_own_message", channel::EVERYONE),
                ("delete_any_message", channel::ADMINISTRATORS),
                ("move_messages_between_topics", channel::EVERYONE),
                ("resolve_topics", channel::EVERYONE),
            ] {
                state[format!("realm_can_{action}_group")] = json!(group.0);
            }
            state["realm_direct_message_initiator_group"] = json!(organization.direct.start);
            state["realm_direct_message_permission_group"] = json!(organization.direct.with);
            state["realm_message_content_edit_limit_seconds"] = Value::Null;
            state["realm_message_content_delete_limit_seconds"] = Value::Null;
            state["max_message_length"] = json!(10_000);
            state["max_topic_length"] = json!(60);
            state["max_file_upload_size_mib"] = json!(25);
            state["server_emoji_data_url"] =
                json!(format!("{}/static/emoji.json", organization.url));
            state["server_typing_started_expiry_period_milliseconds"] = json!(15_000);
            state["server_typing_stopped_wait_period_milliseconds"] = json!(5_000);
            state["server_typing_started_wait_period_milliseconds"] = json!(10_000);
            state["server_presence_offline_threshold_seconds"] = json!(200);
            state["server_presence_ping_interval_seconds"] = json!(60);
        }
        if wants("realm_user") {
            let person = organization.person(me);
            state["user_id"] = json!(me);
            state["email"] = json!(person.map(|person| &person.email));
            state["full_name"] = json!(person.map(|person| person.name));
            state["avatar_url"] = json!(person.and_then(Person::avatar_url));
            let (gone, here): (Vec<_>, Vec<_>) = organization
                .people
                .iter()
                .partition(|person| person.role == Role::Deactivated);
            state["realm_users"] = here.into_iter().map(Person::to_value).collect();
            state["realm_non_active_users"] = gone.into_iter().map(Person::to_value).collect();
            state["cross_realm_bots"] = json!([]);
        }
        if wants("custom_profile_fields") {
            state["custom_profile_fields"] = json!([
                {"id": 1, "type": 8, "order": 1, "name": "Pronouns", "hint": "", "field_data": ""},
                {
                    "id": 2,
                    "type": 3,
                    "order": 2,
                    "name": "Favorite tide",
                    "hint": "",
                    "field_data": json!({
                        "0": {"text": "Low", "order": "1"},
                        "1": {"text": "High", "order": "2"},
                    })
                    .to_string(),
                },
                {"id": 3, "type": 4, "order": 3, "name": "Birthday", "hint": "", "field_data": ""},
                {"id": 4, "type": 2, "order": 4, "name": "About", "hint": "", "field_data": ""},
            ]);
        }
        if wants("realm_emoji") {
            state["realm_emoji"] = organization.custom_emoji();
        }
        if wants("realm_linkifiers") {
            state["realm_linkifiers"] = if capabilities.url_templates {
                organization.linkifiers()
            } else {
                json!([])
            };
        }
        if wants("subscription") {
            state["subscriptions"] = organization
                .channels
                .iter()
                .filter(|channel| channel.is_open_to(me))
                .filter(|channel| capabilities.archived_channels || !channel.archived)
                .map(|channel| channel.to_value())
                .collect();
            state["unsubscribed"] = json!([]);
            state["never_subscribed"] = json!([]);
        }
        if wants("channel_folders") {
            state["channel_folders"] = organization
                .folders
                .iter()
                .map(channel::Folder::to_value)
                .collect();
        }
        if wants("realm_user_groups") {
            let system = [channel::EVERYONE, channel::ADMINISTRATORS, channel::NOBODY];
            let groups = channel::GROUPS.map(|(id, name, members)| {
                json!({
                    "id": id,
                    "name": name,
                    "is_system_group": false,
                    "members": members,
                    "direct_subgroup_ids": [],
                })
            });
            state["realm_user_groups"] = system
                .into_iter()
                .map(|(id, name)| {
                    let is_in = |person: &&Person| organization.is_in(person.id, id);
                    let members: Vec<i64> = organization
                        .people
                        .iter()
                        .filter(is_in)
                        .map(|person| person.id)
                        .collect();
                    json!({
                        "id": id,
                        "name": name,
                        "is_system_group": true,
                        "members": members,
                        "direct_subgroup_ids": [],
                    })
                })
                .chain(groups)
                .collect();
        }
        if wants("user_status") {
            state["user_status"] = json!({
                "9": {
                    "status_text": "Out with the gauges",
                    "emoji_name": "sailboat",
                    "emoji_code": "26f5",
                    "reaction_type": "unicode_emoji",
                },
                "10": {"status_text": "Soldering, please knock"},
            });
        }
        if wants("presence") {
            state["presences"] = presences(&organization.people);
            state["server_timestamp"] = json!(now());
        }
        if wants("message") {
            state["max_message_id"] =
                json!(organization.messages.keys().next_back().unwrap_or(&-1));
        }
        // The real server also leaves it out if one of these is missing.
        if wants("message") && wants("update_message_flags") {
            state["unread_msgs"] = organization.unread(view);
        }
        if wants("recent_private_conversations") {
            state["recent_private_conversations"] = organization.recent_conversations(me);
        }
        if wants("user_settings") {
            for name in account::SETTINGS {
                state["user_settings"][name] = json!(organization.setting(me, name));
            }
        }
        if wants("user_topic") {
            state["user_topics"] = organization
                .topic_policies
                .iter()
                .map(|(channel, topic, policy)| {
                    json!({
                        "stream_id": channel,
                        "topic_name": topic,
                        "last_updated": organization.opened,
                        "visibility_policy": policy,
                    })
                })
                .collect();
        }
        Ok(state.into())
    })
}

/// The slim presence records of all people who have one, by id.
pub fn presences(people: &[Person]) -> Value {
    people
        .iter()
        .filter(|person| person.is_active() && person.role != Role::Bot)
        .filter_map(|person| Some((person.id.to_string(), person.slim_presence(now())?)))
        .collect()
}

/// Wait for events after the last one that the client has received.
pub async fn poll(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Response, Error> {
    let id = fields.required("queue_id")?;
    let last = fields.number("last_event_id").unwrap_or(-1);
    let blocks = !fields.flag("dont_block").unwrap_or(false);
    let mut events = shared.events();
    let mut conditions = shared.conditions().subscribe();
    let deadline = Instant::now() + shared.pulse().max(Duration::from_millis(1));
    let mut is_late = false;
    loop {
        if conditions.borrow_and_update().offline {
            return Ok(fault::broken());
        }
        // Reading a queue changes nothing for other clients. So this uses
        // `poll`, which doesn't wake them as `change` does.
        let waiting = shared.poll(|organization| {
            let queue = organization
                .queues
                .iter_mut()
                .find(|queue| queue.id == id && queue.person == me)
                .ok_or_else(|| Error::NoQueue(id.clone()))?;
            let waiting = queue.after(last);
            if waiting.is_empty() && is_late {
                queue.pulse();
                return Ok(queue.after(last));
            }
            Ok(waiting)
        })?;
        if !waiting.is_empty() || !blocks {
            return Ok(Reply::from(json!({"events": waiting, "queue_id": id})).into_response());
        }
        let woken = timeout_at(deadline, async {
            tokio::select! {
                _ = events.changed() => {}
                _ = conditions.changed() => {}
            }
        });
        is_late = woken.await.is_err();
    }
}

/// Delete a queue.
pub async fn forget(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let id = fields.required("queue_id")?;
    shared.change(|organization| {
        let before = organization.queues.len();
        organization
            .queues
            .retain(|queue| queue.id != id || queue.person != me);
        if organization.queues.len() == before {
            return Err(Error::NoQueue(id));
        }
        Ok(Reply::done())
    })
}
