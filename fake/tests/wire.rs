//! Tests with plain HTTP requests, for features that Canard's client doesn't
//! use yet.

use fake::{Community, Server};
use reqwest::Method;
use serde_json::{Value, json};

struct Account {
    client: reqwest::Client,
    server: String,
    email: &'static str,
    key: &'static str,
}

const WREN: (&str, &str) = ("wren@tidepool.test", "fa4e0000000000000000000000000008");
const INES: (&str, &str) = ("ines@tidepool.test", "fa4e0000000000000000000000000009");
/// A member without special rights, while Ines is an administrator.
const NOA: (&str, &str) = ("noa@tidepool.test", "fa4e0000000000000000000000000014");
const ALL: &str = r#"{"notification_settings_null": true, "bulk_message_deletion": true, "stream_typing_notifications": true,
    "empty_topic_name": true}"#;
/// The minimum of capabilities that a client can declare.
const NONE: &str = r#"{"notification_settings_null": false}"#;

impl Account {
    fn new(server: &Server, (email, key): (&'static str, &'static str)) -> Self {
        Self {
            client: reqwest::Client::new(),
            server: server.url().to_string(),
            email,
            key,
        }
    }

    async fn call(&self, method: Method, path: &str, fields: &[(&str, &str)]) -> Value {
        let request = self
            .client
            .request(method.clone(), format!("{}/api/v1{path}", self.server))
            .basic_auth(self.email, Some(self.key));
        let request = if method == Method::GET {
            request.query(fields)
        } else {
            request.form(fields)
        };
        request.send().await.unwrap().json().await.unwrap()
    }

    async fn get(&self, path: &str, fields: &[(&str, &str)]) -> Value {
        let body = self.call(Method::GET, path, fields).await;
        assert_eq!(body["result"], "success", "{path}: {body}");
        body
    }

    async fn post(&self, path: &str, fields: &[(&str, &str)]) -> Value {
        let body = self.call(Method::POST, path, fields).await;
        assert_eq!(body["result"], "success", "{path}: {body}");
        body
    }

    async fn register(&self, capabilities: &str) -> Value {
        self.post("/register", &[("client_capabilities", capabilities)])
            .await
    }

    /// The events of one type that are waiting in a queue.
    async fn events(&self, queue: &Value, kind: &str) -> Vec<Value> {
        let id = queue["queue_id"].as_str().unwrap();
        let body = self
            .get("/events", &[("queue_id", id), ("dont_block", "true")])
            .await;
        body["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["type"] == kind)
            .cloned()
            .collect()
    }

    async fn messages(&self, narrow: Value) -> Vec<Value> {
        let fields = [
            ("narrow", narrow.to_string()),
            ("anchor", "newest".into()),
            ("num_before", "1000".into()),
            ("num_after", "0".into()),
            ("apply_markdown", "false".into()),
        ];
        let fields: Vec<_> = fields
            .iter()
            .map(|(name, value)| (*name, &**value))
            .collect();
        let body = self.get("/messages", &fields).await;
        body["messages"].as_array().unwrap().clone()
    }
}

async fn pair() -> (Server, Account, Account) {
    let server = Server::start(Community::Tidepool, 0).await.unwrap();
    let wren = Account::new(&server, WREN);
    let ines = Account::new(&server, INES);
    (server, wren, ines)
}

fn ids(messages: &[Value]) -> Value {
    messages
        .iter()
        .map(|message| message["id"].clone())
        .collect()
}

#[tokio::test]
async fn unread_counts_agree_with_the_flags() {
    let (_server, wren, _) = pair().await;
    let state = wren.register(ALL).await;
    let unread = &state["unread_msgs"];
    let flagged = wren
        .messages(json!([{"operator": "is", "operand": "unread"}]))
        .await;
    assert_eq!(unread["count"], flagged.len());
    assert!(!unread["mentions"].as_array().unwrap().is_empty());
    assert!(!unread["pms"].as_array().unwrap().is_empty());
    assert!(!unread["huddles"].as_array().unwrap().is_empty());
    assert!(unread["streams"].as_array().unwrap().len() > 5);
    assert!(
        !state["recent_private_conversations"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn reading_a_topic_clears_it_and_tells_other_clients() {
    let (_server, wren, ines) = pair().await;
    let queue = wren.register(ALL).await;
    let others = ines.register(ALL).await;
    let narrow = json!([
        {"operator": "channel", "operand": 3},
        {"operator": "topic", "operand": "Chart colours"},
        {"operator": "is", "operand": "unread"},
    ]);
    let unread = wren.messages(narrow.clone()).await;
    assert!(!unread.is_empty());
    let topic = [("stream_id", "3"), ("topic_name", "Chart colours")];
    wren.post("/mark_topic_as_read", &topic).await;
    assert!(wren.messages(narrow.clone()).await.is_empty());
    assert!(!ines.messages(narrow).await.is_empty());

    let events = wren.events(&queue, "update_message_flags").await;
    assert_eq!(events[0]["flag"], "read");
    assert_eq!(events[0]["messages"], ids(&unread));
    assert!(
        ines.events(&others, "update_message_flags")
            .await
            .is_empty()
    );

    let first = unread[0]["id"].to_string();
    let fields = [
        ("messages", first.as_str()),
        ("op", "remove"),
        ("flag", "read"),
    ];
    wren.post("/messages/flags", &fields).await;
    let events = wren.events(&queue, "update_message_flags").await;
    assert_eq!(
        events[1]["message_details"][&first]["topic"],
        "Chart colours"
    );

    let state = wren.register(ALL).await;
    wren.post("/mark_all_as_read", &[]).await;
    assert_ne!(state["unread_msgs"]["count"], 0);
    assert_eq!(wren.register(ALL).await["unread_msgs"]["count"], 0);
}

#[tokio::test]
async fn a_page_of_history_can_be_marked_read() {
    let (_server, wren, _) = pair().await;
    let fields = [
        ("narrow", r#"[{"operator": "dm", "operand": [9]}]"#),
        ("anchor", "first_unread"),
        ("num_before", "0"),
        ("num_after", "50"),
        ("op", "add"),
        ("flag", "read"),
    ];
    let body = wren.post("/messages/flags/narrow", &fields).await;
    assert_eq!(body["updated_count"], 2);
    assert_eq!(body["found_newest"], true);
}

#[tokio::test]
async fn direct_messages_reach_only_the_people_in_them() {
    let (_server, wren, ines) = pair().await;
    let tomasz = Account {
        email: "tomasz@tidepool.test",
        key: "fa4e000000000000000000000000000a",
        client: reqwest::Client::new(),
        server: wren.server.clone(),
    };
    let (near, far) = (ines.register(ALL).await, tomasz.register(ALL).await);
    let fields = [("type", "direct"), ("to", "[9]"), ("content", "Psst")];
    let id = wren.post("/messages", &fields).await["id"].clone();

    let events = ines.events(&near, "message").await;
    assert_eq!(events[0]["message"]["id"], id);
    assert_eq!(events[0]["message"]["type"], "private");
    let people = &events[0]["message"]["display_recipient"];
    assert_eq!(people.as_array().unwrap().len(), 2);
    assert!(tomasz.events(&far, "message").await.is_empty());

    let dm = |id| json!([{"operator": "dm", "operand": [id]}]);
    assert_eq!(wren.messages(dm(9)).await, {
        let mut same = ines.messages(dm(8)).await;
        for (ours, theirs) in wren.messages(dm(9)).await.iter().zip(&mut same) {
            theirs["flags"] = ours["flags"].clone();
        }
        same
    });
    let hidden = tomasz
        .call(Method::GET, &format!("/messages/{id}"), &[])
        .await;
    assert_eq!(hidden["result"], "error");
}

#[tokio::test]
async fn edits_and_deletions_are_announced() {
    let (server, wren, ines) = pair().await;
    let old = ines.register(NONE).await;
    let new = ines.register(ALL).await;
    let fields = [
        ("type", "stream"),
        ("to", "2"),
        ("topic", "tea"),
        ("content", "Tee?"),
    ];
    let id = wren.post("/messages", &fields).await["id"].clone();
    let path = format!("/messages/{id}");

    let refused = ines
        .call(Method::PATCH, &path, &[("content", "Mine now")])
        .await;
    assert_eq!(refused["result"], "error");
    let edited = wren
        .call(Method::PATCH, &path, &[("content", "**Tea**?")])
        .await;
    assert_eq!(edited["result"], "success");
    let event = &ines.events(&new, "update_message").await[0];
    assert_eq!(event["orig_content"], "Tee?");
    assert_eq!(event["rendered_content"], "<p><strong>Tea</strong>?</p>");
    let one = ines.get(&path, &[]).await;
    assert_eq!(one["raw_content"], "**Tea**?");
    assert!(one["message"]["last_edit_timestamp"].is_i64());

    let noa = Account::new(&server, NOA);
    let refused = noa.call(Method::DELETE, &path, &[]).await;
    assert_eq!(refused["result"], "error");
    wren.call(Method::DELETE, &path, &[]).await;
    let event = &ines.events(&new, "delete_message").await[0];
    assert_eq!(event["message_ids"], json!([id]));
    let event = &ines.events(&old, "delete_message").await[0];
    assert_eq!(event["message_id"], id);
    assert!(event.get("message_ids").is_none());
}

#[tokio::test]
async fn a_topic_can_be_renamed_whole() {
    let (_server, wren, _) = pair().await;
    let topic = |name| json!([{"operator": "channel", "operand": 5}, {"operator": "topic", "operand": name}]);
    let before = wren.messages(topic("sleep current")).await;
    let path = format!("/messages/{}", before[0]["id"]);
    let fields = [("topic", "Asleep"), ("propagate_mode", "change_all")];
    wren.call(Method::PATCH, &path, &fields).await;
    assert!(wren.messages(topic("sleep current")).await.is_empty());
    let after = wren.messages(topic("Asleep")).await;
    assert_eq!(ids(&after), ids(&before));
    let change = &after[0]["edit_history"][0];
    assert_eq!(change["prev_topic"], "sleep current");
    assert_eq!(change["topic"], "Asleep");
    assert!(change.get("prev_stream").is_none());
    assert_eq!(after[0]["last_moved_timestamp"], change["timestamp"]);
}

#[tokio::test]
async fn a_topic_can_go_to_another_channel() {
    let (_server, wren, ines) = pair().await;
    let queue = ines.register(ALL).await;
    let topic = |channel, name| json!([{"operator": "channel", "operand": channel}, {"operator": "topic", "operand": name}]);
    let before = wren.messages(topic(5, "sleep current")).await;
    let path = format!("/messages/{}", before[0]["id"]);
    let fields = [("stream_id", "6"), ("propagate_mode", "change_all")];
    wren.call(Method::PATCH, &path, &fields).await;
    assert!(wren.messages(topic(5, "sleep current")).await.is_empty());
    assert_eq!(
        ids(&wren.messages(topic(6, "sleep current")).await),
        ids(&before)
    );
    let event = &ines.events(&queue, "update_message").await[0];
    assert_eq!(
        (&event["stream_id"], &event["new_stream_id"]),
        (&json!(5), &json!(6))
    );
    assert_eq!(event["orig_subject"], "sleep current");
}

#[tokio::test]
async fn typing_in_channels_needs_the_capability() {
    let (_server, wren, ines) = pair().await;
    let old = ines.register(NONE).await;
    let new = ines.register(ALL).await;
    let channel = [
        ("type", "stream"),
        ("stream_id", "2"),
        ("topic", ""),
        ("op", "start"),
    ];
    wren.post("/typing", &channel).await;
    wren.post("/typing", &[("to", "[9]"), ("op", "start")])
        .await;
    assert_eq!(ines.events(&old, "typing").await.len(), 1);
    let events = ines.events(&new, "typing").await;
    assert_eq!(events[0]["stream_id"], 2);
    assert_eq!(events[1]["message_type"], "direct");
}

#[tokio::test]
async fn linkifiers_need_the_capability() {
    let (_server, wren, _) = pair().await;
    let old = wren.register(ALL).await;
    let declared = r#"{"notification_settings_null": true, "linkifier_url_template": true}"#;
    let new = wren.register(declared).await;
    assert_eq!(old["realm_linkifiers"], json!([]));
    assert_eq!(new["realm_linkifiers"][0]["id"], 1);
    wren.call(Method::DELETE, "/realm/filters/1", &[]).await;
    assert!(wren.events(&old, "realm_linkifiers").await.is_empty());
    let events = wren.events(&new, "realm_linkifiers").await;
    assert_eq!(events[0]["realm_linkifiers"][0]["id"], 2);
}

#[tokio::test]
async fn the_unnamed_topic_has_a_name_for_older_clients() {
    let (_server, wren, _) = pair().await;
    let names = async |empty: &str| {
        let body = wren
            .get("/users/me/2/topics", &[("allow_empty_topic_name", empty)])
            .await;
        body["topics"][0]["name"].clone()
    };
    assert_eq!(names("true").await, "");
    assert_eq!(names("false").await, "general chat");
}

#[tokio::test]
async fn search_finds_words_and_marks_them() {
    let (_server, wren, _) = pair().await;
    let found = wren
        .messages(json!([{"operator": "search", "operand": "trim register"}]))
        .await;
    assert!(found.len() >= 3);
    assert!(found.iter().all(|message| {
        let content = message["match_content"].as_str().unwrap();
        content.contains("<span class=\"highlight\">")
    }));
    let has = |what: &str, operand: &str| json!([{"operator": what, "operand": operand}]);
    for narrow in [
        has("has", "image"),
        has("is", "starred"),
        has("is", "mentioned"),
        has("is", "resolved"),
        has("sender", "ines@tidepool.test"),
    ] {
        assert!(!wren.messages(narrow.clone()).await.is_empty(), "{narrow}");
    }
    let bad = [
        ("narrow", r#"[["shape", "round"]]"#),
        ("anchor", "newest"),
        ("num_before", "1"),
        ("num_after", "0"),
    ];
    let refused = wren.call(Method::GET, "/messages", &bad).await;
    assert_eq!(refused["result"], "error");
}

#[tokio::test]
async fn every_message_renders() {
    let (server, wren, _) = pair().await;
    let fields = [
        ("anchor", "oldest"),
        ("num_before", "0"),
        ("num_after", "5000"),
    ];
    let body = wren.get("/messages", &fields).await;
    let html: Vec<_> = body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["content"].as_str().unwrap())
        .collect();
    assert!(
        html.iter()
            .all(|html| !html.is_empty() && !html.contains("@**"))
    );
    for part in [
        "message_inline_image",
        "message_embed",
        "spoiler-block",
        "<table>",
        "user-mention",
    ] {
        assert!(html.iter().any(|html| html.contains(part)), "{part}");
    }
    let emoji = wren.get("/realm/emoji", &[]).await;
    let picture = emoji["emoji"]["3"]["source_url"].as_str().unwrap();
    let picture = reqwest::get(format!("{}{picture}", server.url()))
        .await
        .unwrap();
    assert_eq!(picture.status(), 200);
}

#[tokio::test]
async fn everyone_has_a_role_and_every_role_is_taken() {
    let (_server, wren, _) = pair().await;
    let users = wren.get("/users", &[]).await;
    let roles: std::collections::BTreeSet<_> = users["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|user| user["role"].as_i64().unwrap())
        .collect();
    assert_eq!(
        roles.into_iter().collect::<Vec<_>>(),
        [100, 200, 300, 400, 600]
    );
}

#[tokio::test]
async fn controls_work_over_http() {
    let (server, wren, _) = pair().await;
    let queue = wren.register(ALL).await;
    let control = async |path: &str| {
        let url = format!("{}/fake{path}", server.url());
        let response = reqwest::Client::new().post(url).send().await.unwrap();
        response.json::<Value>().await.unwrap()["result"].clone()
    };
    assert_eq!(
        control("/message?from=ines&to=wren&content=Hi").await,
        "success"
    );
    assert_eq!(control("/typing?from=noa&channel=general").await, "success");
    assert_eq!(control("/presence?from=noa&status=idle").await, "success");
    assert_eq!(control("/role?from=noa&role=guest").await, "success");
    assert_eq!(control("/role?from=noa&role=king").await, "error");
    assert_eq!(control("/set?sends=perhaps").await, "error");
    for kind in ["message", "typing", "presence", "realm_user"] {
        assert_eq!(wren.events(&queue, kind).await.len(), 1, "{kind}");
    }
    assert_eq!(control("/set?offline=true").await, "success");
    let status = reqwest::get(format!("{}/fake", server.url()))
        .await
        .unwrap();
    let status: Value = status.json().await.unwrap();
    assert_eq!(status["conditions"]["offline"], true);
    assert_eq!(status["conditions"]["sends"], "ok");
    assert_eq!(control("/reset").await, "success");
    wren.get("/users/me", &[]).await;
}

#[tokio::test]
async fn a_browser_login_hands_back_an_encrypted_key() {
    let (server, _, _) = pair().await;
    let browser = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let pad = canard_client::otp::Pad::from([7; 32]);
    let address = canard_client::address::Server::parse(server.url()).unwrap();
    let known = canard_client::api::server::fetch(&address).await.unwrap();
    let url = known.methods[0].page(&pad);
    let response = browser.get(url.reveal()).send().await.unwrap();
    let address = response.headers()["location"].to_str().unwrap();
    let account = canard_client::otp::parse_callback(address, &pad).unwrap();
    assert_eq!((account.email.as_str(), account.api_key.reveal()), WREN);
    assert_eq!(account.server_url, server.url());
}

#[tokio::test]
async fn archived_channels_need_the_capability_and_take_no_messages() {
    let server = Server::start(Community::Tidepool, 0).await.unwrap();
    let wren = Account::new(&server, WREN);
    let archived = |state: &Value| {
        state["subscriptions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|channel| channel["is_archived"] == true)
            .cloned()
    };
    assert_eq!(archived(&wren.register(NONE).await), None);
    let state = wren
        .register(r#"{"notification_settings_null": true, "archived_channels": true}"#)
        .await;
    let id = archived(&state).unwrap()["stream_id"].to_string();
    let send = [
        ("type", "stream"),
        ("to", &id),
        ("topic", "The last one"),
        ("content", "Hello?"),
    ];
    let answer = wren.call(Method::POST, "/messages", &send).await;
    assert_eq!(answer["result"], "error");
    assert_eq!(state["channel_folders"][2]["order"], 0);
}

#[tokio::test]
async fn capabilities_without_the_required_one_are_refused() {
    let server = Server::start(Community::Tidepool, 0).await.unwrap();
    let wren = Account::new(&server, WREN);
    let fields = [("client_capabilities", r#"{"archived_channels": true}"#)];
    let answer = wren.call(Method::POST, "/register", &fields).await;
    assert_eq!(answer["result"], "error");
}
