//! Run both invented communities on this machine.
//!
//! ```bash
//! cargo run -p fake                         # ports 9991 and 9992
//! cargo run -p fake -- delay=800 chatter=5  # start with some conditions set
//! cargo run -p fake -- port=7000            # ports 7000 and 7001
//! ```
//!
//! It listens on 127.0.0.1 only, keeps everything in memory and forgets it
//! when it stops. Nothing it serves comes from outside.
//!
//! # Signing in
//!
//! | Community | Address | Email |
//! |---|---|---|
//! | Tidepool Workshop, large | `http://127.0.0.1:9991` | `wren@tidepool.test` |
//! | Allotment Twelve, small | `http://127.0.0.1:9992` | `wren@allotment.test` |
//!
//! Any password works, except `wrong`. Every member can sign in, with their
//! first name as the email; `GET /fake` lists them. Unreads, mentions and
//! starred messages are arranged for Wren. "Continue with GitHub" signs in as
//! Wren too, but it goes through a `zulip://` address, which macOS hands to
//! whichever installed app claims it.
//!
//! # Launching Canard against it
//!
//! Canard keeps accounts and caches under the home directory (see
//! `src/directory.rs`). Give it another one, so it neither reads nor changes
//! the accounts saved on this machine:
//!
//! ```bash
//! cargo build -p canard
//! mkdir -p "/tmp/canard-home/Library/Application Support/canard"
//! cat > "/tmp/canard-home/Library/Application Support/canard/accounts.json" <<'JSON'
//! [{"server_url": "http://127.0.0.1:9991", "email": "wren@tidepool.test",
//!   "api_key": "fa4e0000000000000000000000000008"},
//!  {"server_url": "http://127.0.0.1:9992", "email": "wren@allotment.test",
//!   "api_key": "fa4e0000000000000000000000000008"}]
//! JSON
//! HOME=/tmp/canard-home ./target/debug/canard
//! ```
//!
//! Leave the file out to start at the login form. Build first and change
//! `HOME` only for the app: Cargo under another home would download its
//! toolchain and registry again.
//!
//! # Controls
//!
//! Settings can be given on the command line, for both communities, or
//! changed in one of them while it runs:
//!
//! ```bash
//! curl -X POST "http://127.0.0.1:9991/fake/set?delay=2000&sends=once"
//! ```
//!
//! | Setting | Effect |
//! |---|---|
//! | `delay=800` | Every response takes this many milliseconds longer |
//! | `sends=ok`, `once`, `fail` or `lost` | Sending always works, fails once, always fails, or works once without a response |
//! | `loads=…` | The same for history and topic lists |
//! | `uploads=…` | The same for files |
//! | `pictures=…` | The same for thumbnails, logos of listed communities and pictures from other sites, which are refused with a 400 |
//! | `pages=…` | The same for the pages of another site, under `/pages` |
//! | `changes=…` | The same for edits, deletions, reactions, flags and settings |
//! | `communities=…` | The same for the page of communities at `/communities/` |
//! | `edition=2` | `/pages/edition` has its second edition |
//! | `entrance=any`, `password` or `browser` | Which ways in the server offers: a password and GitHub, only a password, or only GitHub and GitLab |
//! | `offline=true` | Every connection breaks, polls included |
//! | `old=true` | The server is from before topics without a name: it says so, and finds nothing under an empty name |
//! | `chatter=5` | Someone types and then sends a message, every this many seconds; 0 stops it |
//!
//! The rest are requests under `http://127.0.0.1:9991/fake`:
//!
//! | Request | Effect |
//! |---|---|
//! | `GET /fake` | Show the state, the logins and the channels |
//! | `POST /fake/reset` | Reset all settings |
//! | `POST /fake/expire` | Delete the event queues, so clients register again |
//! | `POST /fake/message?from=ines&channel=general&content=Hi` | Send a message; `topic` is optional |
//! | `POST /fake/message?from=ines&to=wren&content=Hi` | Send a direct message; `to=wren,bram` makes a group |
//! | `POST /fake/typing?from=ines&to=wren&seconds=10` | Show someone as typing; also takes `channel` and `topic` |
//! | `POST /fake/presence?from=ines&status=idle` | Change someone's presence; `active` or `idle` |
//! | `POST /fake/role?from=ines&role=moderator` | Change a role; `owner`, `admin`, `moderator`, `member` or `guest` |
//! | `POST /fake/direct?start=admins&with=everyone` | Set who may start direct conversations, and who must be part of each one; `everyone`, `admins` or `nobody` |
//! | `POST /fake/deactivate?from=ines` | Deactivate an account |
//! | `POST /fake/setting?from=wren&name=send_private_typing_notifications&value=false` | Change one of someone's own settings |
//!
//! Some changes have no control, because the API of Zulip has a request for
//! them. This adds a linkifier, and a `DELETE` of `realm/filters/3` removes it:
//!
//! ```bash
//! curl -u wren@tidepool.test:fa4e0000000000000000000000000008 \
//!   http://127.0.0.1:9991/api/v1/realm/filters \
//!   --data-urlencode 'pattern=TG-(?P<id>\d+)' \
//!   --data-urlencode 'url_template=https://example.com/gauges/{id}'
//! ```
//!
//! # Where it is strict
//!
//! Like the real server, it holds back what a client doesn't say it can
//! handle in `client_capabilities` when it registers:
//!
//! - Without `bulk_message_deletion`, a deletion names one `message_id` and
//!   has no `message_ids`.
//! - Without `stream_typing_notifications`, typing in channels isn't reported.
//! - Without `empty_topic_name`, the unnamed topic is called "general chat".
//! - Without `linkifier_url_template`, there are no linkifiers.
//! - `unread_msgs` needs `update_message_flags` among the fetched event types.
//! - Files need the caller's credentials, or `api_key` in the address.
//! - Presence says when someone was last active, however long ago. Whether
//!   that counts as offline is up to the client.

use fake::{Community, Server};

const PORT: u16 = 9991;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "fake=info".into()),
        )
        .init();

    let mut port = PORT;
    let mut settings = Vec::new();
    for argument in std::env::args().skip(1) {
        match argument.split_once('=') {
            Some(("port", value)) => port = value.parse()?,
            Some((name, value)) => settings.push((name.to_string(), value.to_string())),
            None => return Err(format!("expected name=value, got {argument}").into()),
        }
    }

    let servers = [
        Server::start(Community::Tidepool, port).await?,
        Server::start(Community::Allotment, port + 1).await?,
    ];
    for server in &servers {
        for (name, value) in &settings {
            server.set(name, value)?;
        }
        tracing::info!("listening on {0}, controls at {0}/fake", server.url());
    }
    tokio::signal::ctrl_c().await?;
    Ok(())
}
