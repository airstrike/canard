//! The routes of the API.

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{delete, get, patch, post};

use super::{account, channel, event, fault, linkifier, message, page, upload, user};
use crate::Error;
use crate::server::Shared;

/// All routes of the server except the controls.
pub fn router(shared: Shared) -> Router {
    let v1 = Router::new()
        .route("/server_settings", get(account::settings))
        .route("/fetch_api_key", post(account::fetch_api_key))
        .route("/register", post(event::register))
        .route("/events", get(event::poll).delete(event::forget))
        .route("/settings", patch(account::change_settings))
        .route("/users", get(user::list))
        .route("/users/me", get(user::me))
        .route("/users/{id}", get(user::one))
        .route("/users/{id}/presence", get(user::presence))
        .route("/users/me/presence", post(user::report_presence))
        .route("/realm/presence", get(user::presences))
        .route("/realm/emoji", get(user::emoji))
        .route("/realm/emoji/{name}", delete(user::retire_emoji))
        .route("/realm/filters", post(linkifier::add))
        .route("/realm/filters/{id}", delete(linkifier::remove))
        .route(
            "/users/me/subscriptions",
            get(channel::subscriptions).delete(channel::leave),
        )
        .route(
            "/users/me/subscriptions/properties",
            post(channel::set_properties),
        )
        .route("/users/me/{id}/topics", get(channel::topics))
        .route("/user_topics", post(channel::set_topic))
        .route(
            "/users/me/subscriptions/muted_topics",
            patch(channel::mute_topic),
        )
        .route("/streams", get(channel::list))
        .route("/streams/{id}", patch(channel::rename))
        .route("/messages", get(message::list).post(message::send))
        .route("/messages/flags", post(message::flag))
        .route("/messages/flags/narrow", post(message::flag_narrow))
        .route("/messages/render", post(message::render))
        .route(
            "/messages/{id}",
            get(message::one)
                .patch(message::edit)
                .delete(message::delete),
        )
        .route(
            "/messages/{id}/reactions",
            post(message::react).delete(message::unreact),
        )
        .route("/mark_all_as_read", post(message::read_all))
        .route("/mark_stream_as_read", post(message::read_channel))
        .route("/mark_topic_as_read", post(message::read_topic))
        .route("/typing", post(message::typing))
        .route("/user_uploads", post(upload::post))
        .route("/user_uploads/{realm}/{*path}", get(upload::link));
    Router::new()
        .nest("/api/v1", v1)
        .route("/accounts/login/social/{name}", get(account::browser_login))
        .route("/communities/", get(account::communities))
        .route("/user_uploads/{realm}/{*path}", get(upload::file))
        .route(
            "/user_uploads/thumbnail/{realm}/{*path}",
            get(upload::thumbnail),
        )
        .route(
            "/user_uploads/temporary/{token}/{name}",
            get(upload::temporary),
        )
        .route("/external_content/{digest}/{name}", get(upload::external))
        .route("/pages/{name}", get(page::one))
        .route("/pages/pictures/{name}", get(page::picture))
        .route("/user_avatars/{realm}/{*path}", get(upload::picture))
        .route("/static/communities/{name}", get(upload::community))
        .route("/static/emoji.json", get(user::emoji_names))
        .route(
            "/static/generated/emoji/images/emoji/unicode/zulip.png",
            get(upload::zulip),
        )
        .fallback(|| async { Error::NotFound })
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(
            shared.clone(),
            fault::inject,
        ))
        .with_state(shared)
}
