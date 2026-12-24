//! Signing in, and the settings of an account.

use axum::extract::State;
use axum::response::{Html, IntoResponse, Response};
use serde_json::{Value, json};

use super::caller::Caller;
use crate::Error;
use crate::conditions::Entrance;
use crate::fields::Fields;
use crate::reply::Reply;
use crate::server::Shared;

/// The password that every account rejects, to test a failed sign-in.
const WRONG: &str = "wrong";

/// The server settings that a client can read before signing in.
pub async fn settings(State(shared): State<Shared>) -> Reply {
    let entrance = shared.conditions().borrow().entrance;
    let has_password = entrance != Entrance::Browser;
    let methods: &[(&str, &str)] = match entrance {
        Entrance::Any => &[("github", "GitHub")],
        Entrance::Password => &[],
        Entrance::Browser => &[("github", "GitHub"), ("gitlab", "GitLab")],
    };
    let has = |name| methods.iter().any(|(known, _)| *known == name);
    let known = json!({
        "password": has_password,
        "email": has_password,
        "github": has("github"),
        "gitlab": has("gitlab"),
    });
    let external = methods.iter().map(|(name, shown)| {
        json!({
            "name": name,
            "display_name": shown,
            "display_icon": null,
            "login_url": format!("/accounts/login/social/{name}"),
            "signup_url": format!("/accounts/register/social/{name}"),
        })
    });
    let external: Vec<Value> = external.collect();
    shared.read(|organization| {
        json!({
            "realm_name": organization.name,
            "realm_description": format!("<p>{}</p>", organization.description),
            "realm_icon": "/user_avatars/2/realm/icon.png?version=1",
            "realm_url": organization.url,
            "realm_uri": organization.url,
            "zulip_version": "11.0-fake",
            "zulip_feature_level": 421,
            "push_notifications_enabled": false,
            "is_incompatible": false,
            "email_auth_enabled": has_password,
            "require_email_format_usernames": true,
            "authentication_methods": known,
            "external_authentication_methods": external,
        })
        .into()
    })
}

/// The settings of an account that this server supports. All of them are
/// booleans.
pub const SETTINGS: [&str; 7] = [
    "send_private_typing_notifications",
    "send_stream_typing_notifications",
    "enable_stream_desktop_notifications",
    "enable_desktop_notifications",
    "enable_followed_topic_desktop_notifications",
    "wildcard_mentions_notify",
    "enable_offline_push_notifications",
];

/// Change settings of the caller. The response lists the names of unsupported
/// settings, and is a success in any case.
pub async fn change_settings(
    State(shared): State<Shared>,
    Caller(me): Caller,
    fields: Fields,
) -> Result<Reply, Error> {
    let mut ignored = Vec::new();
    for (name, _) in fields.iter() {
        if !SETTINGS.contains(&name) {
            ignored.push(name.to_owned());
            continue;
        }
        let value = fields
            .flag(name)
            .ok_or_else(|| Error::bad(format!("{name} is not valid JSON")))?;
        shared.change(|organization| organization.set(me, name, value));
    }
    if ignored.is_empty() {
        return Ok(Reply::done());
    }
    Ok(json!({"ignored_parameters_unsupported": ignored}).into())
}

/// Return the API key for an email and a password.
pub async fn fetch_api_key(State(shared): State<Shared>, fields: Fields) -> Result<Reply, Error> {
    if shared.conditions().borrow().entrance == Entrance::Browser {
        return Err(Error::NoPasswords);
    }
    let email = fields.required("username")?;
    if fields.required("password")? == WRONG {
        return Err(Error::WrongPassword);
    }
    shared.read(|organization| {
        let person = organization
            .person_like(&Value::from(email))
            .and_then(|id| organization.person(id))
            .filter(|person| person.is_active())
            .ok_or(Error::WrongPassword)?;
        Ok(json!({
            "api_key": person.api_key(),
            "email": person.email,
            "user_id": person.id,
        })
        .into())
    })
}

/// The communities on the page that stands in for the one on zulip.com, each
/// with an address, a name, a description and the address of a picture. Some
/// have no picture. None of the communities exist, and the last few entries are
/// invalid on purpose.
const COMMUNITIES: [(&str, &str, &str, &str); 9] = [
    (
        "https://driftwood.example",
        "Driftwood UI",
        "A friendly group that builds user interfaces from whatever washes ashore.",
        "/static/communities/1.png",
    ),
    (
        "https://lantern.example",
        "Lantern &amp; Wick",
        "Everything about lights that are not electric.",
        "/static/communities/2.png",
    ),
    (
        "https://kelp.example",
        "Kelp Institute",
        "Research on what grows under water, and drawing it.",
        "/static/communities/3.png",
    ),
    (
        "https://chat.saltmarsh.example",
        "Saltmarsh Observatory",
        "We count birds. | Beginners are welcome.",
        "http://elsewhere.example/icon.png",
    ),
    (
        "https://uist.example",
        "Uist Knitters",
        "Patterns and yarn.",
        "/static/communities/gone.png",
    ),
    (
        "https://tugboat.example",
        "Tugboat",
        "A build system that pulls &#x27;everything&#x27; along.",
        "",
    ),
    (
        "http://plain.example",
        "Plain Pier",
        "It has no encryption.",
        "/static/communities/4.png",
    ),
    ("javascript:alert(1)", "Trap", "It is no address.", ""),
    ("https://nameless.example", "", "", ""),
];

/// The page of communities, in the same HTML as the one on zulip.com.
pub async fn communities() -> Html<String> {
    let links = COMMUNITIES.map(|(address, name, words, icon)| {
        format!(
            r#"<a class="eligible_realm" data-org-type="community" href="{address}" rel="nofollow">
                <img class="eligible_realm_icon" src="{icon}" alt="{name} icon"/>
                <div class="eligible_realm_details">
                    <h3 class="eligible_realm_name">{name}</h3>
                    <h4 class="eligible_realm_description">
                        {words}
                    </h4>
                </div>
            </a>"#
        )
    });
    let links = links.concat();
    Html(format!(
        r#"<!DOCTYPE html><html><body><a href="/">Home</a>
        <div class="eligible_realms">{links}</div></body></html>"#
    ))
}

/// Pretend that GitHub has confirmed the first owner, and redirect to the app
/// with the API key in a `zulip://` address, encrypted with the app's one-time
/// pad.
pub async fn browser_login(
    State(shared): State<Shared>,
    fields: Fields,
) -> Result<Response, Error> {
    let pad = fields.required("mobile_flow_otp")?;
    let pad: Vec<u8> = pad
        .as_bytes()
        .chunks(2)
        .filter_map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect();
    if pad.len() != 32 {
        return Err(Error::bad("Invalid OTP"));
    }
    let address = shared.read(|organization| {
        let person = organization.people.first().ok_or(Error::WrongPassword)?;
        let key: String = person
            .api_key()
            .bytes()
            .zip(pad)
            .map(|(key, pad)| format!("{:02x}", key ^ pad))
            .collect();
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("otp_encrypted_api_key", &key)
            .append_pair("email", &person.email)
            .append_pair("user_id", &person.id.to_string())
            .append_pair("realm", &organization.url)
            .finish();
        Ok(format!("zulip://login?{query}"))
    })?;
    Ok((
        axum::http::StatusCode::FOUND,
        [(axum::http::header::LOCATION, address)],
    )
        .into_response())
}
