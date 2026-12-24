//! Tests of the login screen against a fake server.

use ui::content::image::Handle;
use ui::runtime::keyboard::key::Named;
use ui::testing;

use canard_client::api;

use super::*;

const WINDOW: (f32, f32) = (800.0, 900.0);
const EMAIL: &str = "wren@tidepool.test";

async fn tidepool() -> fake::Server {
    let server = fake::Server::start(fake::Community::Tidepool, 0).await;
    server.unwrap()
}

fn words(auth: &Auth) -> Vec<String> {
    let mut ui = testing::view(auth.view(), WINDOW);
    testing::settle(&mut ui);
    testing::words(&mut ui)
}

fn shows(auth: &Auth, sought: &str) -> bool {
    words(auth).iter().any(|it| it.contains(sought))
}

/// Handle messages and everything that follows from them. Returns the account
/// if that signs in.
async fn settle(auth: &mut Auth, messages: Vec<Message>) -> Option<session::Account> {
    let mut account = None;
    let mut waiting = std::collections::VecDeque::from(messages);
    while let Some(message) = waiting.pop_front() {
        let action = auth.update(message);
        if let Some(Instruction::Authenticated(known)) = action.instruction {
            account = Some(known);
        }
        waiting.extend(testing::finish(action.task).await);
    }
    account
}

/// Do something on the screen, and handle everything that follows from it.
async fn act(
    auth: &mut Auth,
    act: impl FnOnce(&mut testing::View<'_, Message>),
) -> Option<session::Account> {
    let messages = {
        let mut ui = testing::view(auth.view(), WINDOW);
        testing::settle(&mut ui);
        act(&mut ui);
        ui.into_messages().collect()
    };
    settle(auth, messages).await
}

async fn press(auth: &mut Auth, label: &str) -> Option<session::Account> {
    act(auth, |ui| {
        ui.click(label).unwrap();
    })
    .await
}

async fn tap(auth: &mut Auth, field: &str, key: Named) -> Option<session::Account> {
    act(auth, |ui| {
        ui.click(field).unwrap();
        ui.drain().for_each(drop);
        let _ = ui.tap_key(key);
    })
    .await
}

async fn find(auth: &mut Auth, typed: &str) {
    let typed = server::Message::Typed(typed.into());
    settle(auth, vec![Message::Server(typed)]).await;
}

async fn fill(auth: &mut Auth, message: entrance::Message) {
    settle(auth, vec![Message::Entrance(message)]).await;
}

/// The login screen after this server was chosen.
async fn entered(server: &fake::Server) -> Auth {
    let mut auth = Auth::beside(server);
    find(&mut auth, server.url()).await;
    press(&mut auth, "Continue").await;
    auth
}

#[tokio::test]
async fn the_server_comes_first_and_then_what_it_offers() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    assert!(!shows(&auth, "Email") && !shows(&auth, "GitHub"));
    find(&mut auth, server.url()).await;
    tap(&mut auth, "Server", Named::Enter).await;
    let shown = words(&auth);
    for sought in [
        "Tidepool Workshop",
        server.url(),
        "Email",
        "Password",
        "Continue with GitHub",
    ] {
        assert!(shown.iter().any(|it| it == sought), "{sought}");
    }

    server.set("entrance", "browser").unwrap();
    let auth = entered(&server).await;
    assert!(shows(&auth, "Continue with GitHub") && shows(&auth, "Continue with GitLab"));
    assert!(!shows(&auth, "Password") && !shows(&auth, "Sign In"));

    server.set("entrance", "password").unwrap();
    let auth = entered(&server).await;
    assert!(shows(&auth, "Password") && !shows(&auth, "Continue with"));
}

#[tokio::test]
async fn communities_are_loaded_once_someone_searches() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    assert!(testing::finish(auth.focus()).await.is_empty());
    assert!(shows(&auth, "Public communities show up here"));
    let first = auth.update(Message::Server(server::Message::Typed("k".into())));
    let messages = testing::finish(first.task).await;
    assert!(matches!(
        &messages[..],
        [Message::Server(server::Message::Listed(Ok(known)))] if known.len() == 6
    ));
    settle(&mut auth, messages).await;
    let next = auth.update(Message::Server(server::Message::Typed("ke".into())));
    assert!(testing::finish(next.task).await.is_empty(), "it asks once");
    assert!(shows(&auth, "Kelp Institute"));
    // The address is shown next to the name, before any request to that server.
    assert!(shows(&auth, "kelp.example"));
    find(&mut auth, "nowhere to be found").await;
    assert!(shows(&auth, "No community found."));
}

fn has_logo(auth: &Auth, address: &str) -> bool {
    let address = canard_client::address::Server::parse(address).unwrap();
    auth.server.logo(&address).is_some()
}

/// The logos that were requested since the last call.
fn logos(server: &fake::Server) -> Vec<String> {
    let requests = server.requests().into_iter();
    let logos = requests.filter_map(|it| Some(it.split_once("/static/communities/")?.1.into()));
    logos.collect()
}

#[tokio::test]
async fn only_the_logos_of_communities_that_match_are_loaded_and_only_once() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    let typed = Message::Server(server::Message::Typed("kelp".into()));
    let list = testing::finish(auth.update(typed).task).await;
    let [listed] = <[Message; 1]>::try_from(list).unwrap();
    let logo = auth.update(listed).task;
    // The initials are shown while the logo is loading.
    assert!(shows(&auth, "Kelp Institute") && shows(&auth, "KI"));
    let arrived = testing::finish(logo).await;
    settle(&mut auth, arrived).await;
    assert!(shows(&auth, "Kelp Institute") && !shows(&auth, "KI"));
    assert_eq!(logos(&server), ["3.png"]);

    find(&mut auth, "lantern").await;
    assert_eq!(logos(&server), ["2.png"]);
    find(&mut auth, "kelp").await;
    assert!(!shows(&auth, "KI"), "it is still there");
    assert!(logos(&server).is_empty());
}

#[tokio::test]
async fn a_logo_that_is_missing_or_not_encrypted_leaves_the_initials() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    for (name, initials, asked) in [
        ("Uist Knitters", "UK", 1),
        ("Saltmarsh Observatory", "SO", 0),
        ("Tugboat", "T", 0),
    ] {
        for asked in [asked, 0] {
            find(&mut auth, name).await;
            assert!(words(&auth).iter().any(|it| it == initials), "{name}");
            assert_eq!(logos(&server).len(), asked, "{name}");
        }
    }
    server.set("pictures", "fail").unwrap();
    find(&mut auth, "kelp").await;
    assert!(shows(&auth, "KI") && !has_logo(&auth, "kelp.example"));
}

#[tokio::test]
async fn few_logos_are_downloaded_at_once_and_none_after_the_screen_is_left() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    let known = (0..20).map(|number| api::community::Community {
        address: canard_client::address::Server::parse(&format!("c{number}.example")).unwrap(),
        name: format!("Cove {number}"),
        description: String::new(),
        icon: format!("{}/static/communities/{number}.png", server.url())
            .parse()
            .ok(),
    });
    let known = known.collect();
    let typed = server::Message::Typed("cove".into());
    drop(auth.update(Message::Server(typed)));
    let listed = Message::Server(server::Message::Listed(Ok(known)));
    let mut arrived = testing::finish(auth.update(listed).task).await;
    assert_eq!(arrived.len(), 6);
    // Each finished download starts the next one.
    let next = auth.update(arrived.remove(0)).task;
    let next = testing::finish(next).await;
    assert_eq!(next.len(), 1);
    assert_eq!(logos(&server).len(), 7);
    settle(&mut auth, arrived.into_iter().chain(next).collect()).await;
    assert_eq!(logos(&server).len(), 13);
    assert!(has_logo(&auth, "c19.example"));

    let mut auth = Auth::beside(&server);
    find(&mut auth, "nowhere").await;
    let kelp = server::Message::Typed("kelp".into());
    let logo = auth.update(Message::Server(kelp)).task;
    drop(auth);
    assert!(testing::finish(logo).await.is_empty());
}

#[tokio::test]
async fn a_logo_that_is_known_is_there_at_once_after_the_choice() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    find(&mut auth, server.url()).await;
    let address = canard_client::address::Server::parse(server.url()).unwrap();
    let logo = Some(Handle::from_rgba(1, 1, vec![255; 4]));
    let pictured = server::Message::Pictured { address, logo };
    settle(&mut auth, vec![Message::Server(pictured)]).await;
    let ask = auth.update(Message::Server(server::Message::Submit)).task;
    for answer in testing::finish(ask).await {
        drop(auth.update(answer));
    }
    assert!(shows(&auth, "Tidepool Workshop") && !shows(&auth, "TW"));
    fill(&mut auth, entrance::Message::Pictured(None)).await;
    assert!(!shows(&auth, "TW"), "it stays if there is no better one");
}

#[tokio::test]
async fn an_address_can_be_typed_while_the_communities_are_missing() {
    let server = tidepool().await;
    server.set("communities", "once").unwrap();
    let mut auth = Auth::beside(&server);
    find(&mut auth, "kelp").await;
    assert!(shows(&auth, "Couldn't load the public communities."));
    press(&mut auth, "Retry").await;
    assert!(shows(&auth, "Kelp Institute"));

    server.set("communities", "fail").unwrap();
    let auth = entered(&server).await;
    assert!(shows(&auth, "Tidepool Workshop"));
}

#[tokio::test]
async fn the_arrows_move_through_the_places() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    find(&mut auth, "i").await;
    let taken = |auth: &mut Auth| {
        let submit = Message::Server(server::Message::Submit);
        drop(auth.update(submit));
        let asked = auth.server.asked().unwrap();
        let _ = auth.update(Message::Server(server::Message::Back));
        asked
    };
    let first = taken(&mut auth);
    tap(&mut auth, "Server", Named::ArrowDown).await;
    let second = taken(&mut auth);
    assert_ne!(first, second);
    for _ in 0..3 {
        tap(&mut auth, "Server", Named::ArrowUp).await;
    }
    assert_eq!(taken(&mut auth), first);
}

#[tokio::test]
async fn a_server_is_asked_only_once_it_was_chosen() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    let typed = server::Message::Typed(server.url().into());
    let task = auth.update(Message::Server(typed)).task;
    let messages = testing::finish(task).await;
    let is_listing = |it: &Message| matches!(it, Message::Server(server::Message::Listed(_)));
    assert!(messages.iter().all(is_listing), "{messages:?}");
    assert!(auth.server.asked().is_none());
}

#[tokio::test]
async fn a_server_that_does_not_answer_is_named_and_can_be_changed() {
    let server = tidepool().await;
    let mut auth = Auth::beside(&server);
    find(&mut auth, "http://127.0.0.1:1").await;
    press(&mut auth, "Continue").await;
    assert!(shows(&auth, "Couldn't reach http://127.0.0.1:1."));
    // A site that responds, but isn't a Zulip server.
    let address = canard_client::address::Server::parse("boats.example").unwrap();
    find(&mut auth, "boats.example").await;
    drop(auth.update(Message::Server(server::Message::Submit)));
    assert!(shows(&auth, "Connecting..."));
    let other = Message::Server(server::Message::Answered {
        address,
        answer: Err(canard_client::Error::Missing("name")),
    });
    settle(&mut auth, vec![other.clone()]).await;
    assert!(shows(&auth, "There is no Zulip server at boats.example."));
    find(&mut auth, "ship").await;
    settle(&mut auth, vec![other]).await;
    assert!(!shows(&auth, "There is no"), "a late answer says nothing");
}

#[tokio::test]
async fn escape_goes_back_one_step_at_a_time() {
    let server = tidepool().await;
    let mut auth = entered(&server).await;
    fill(&mut auth, entrance::Message::UseKey).await;
    assert!(shows(&auth, "API key"));
    tap(&mut auth, "Email", Named::Escape).await;
    assert!(shows(&auth, "Password"));
    tap(&mut auth, "Email", Named::Escape).await;
    assert!(shows(&auth, "First, find your server."));
    let back = Message::Server(server::Message::Back);
    let left = auth.update(back.clone()).instruction;
    assert!(matches!(left, Some(Instruction::Cancelled)));
    assert!(Auth::new().update(back).instruction.is_none());
    assert!(!shows(&Auth::new(), "Cancel"), "there is nothing to go to");
}

#[tokio::test]
async fn the_server_decides_whether_a_password_is_right() {
    let server = tidepool().await;
    let mut auth = entered(&server).await;
    fill(&mut auth, entrance::Message::Login(format!(" {EMAIL} "))).await;
    fill(&mut auth, entrance::Message::Password("wrong".into())).await;
    assert!(tap(&mut auth, "Password", Named::Enter).await.is_none());
    assert!(shows(&auth, "Your username or password is incorrect"));
    fill(&mut auth, entrance::Message::Password("right".into())).await;
    let account = press(&mut auth, "Sign In").await.unwrap();
    assert_eq!(account.email, EMAIL);
    assert_eq!(account.server_url, server.url());
    assert_eq!(account.api_key.reveal(), crate::fixture::KEY);
}

#[tokio::test]
async fn where_the_browser_cannot_come_back_a_key_signs_in() {
    let server = tidepool().await;
    server.set("entrance", "browser").unwrap();
    let mut auth = entered(&server).await;
    press(&mut auth, "Continue with GitLab").await;
    // The user is told before the browser opens.
    assert!(shows(&auth, "Your browser can't bring you back"));
    assert!(shows(&auth, "sign in with GitLab."));
    press(&mut auth, "Open Browser").await;
    fill(&mut auth, entrance::Message::Login(EMAIL.into())).await;
    fill(&mut auth, entrance::Message::Key("nonsense".into())).await;
    assert!(press(&mut auth, "Sign In").await.is_none());
    assert!(shows(&auth, "Invalid API key"));
    let key = format!(" {}\n", crate::fixture::KEY);
    fill(&mut auth, entrance::Message::Key(key.into())).await;
    let account = tap(&mut auth, "API key", Named::Enter).await.unwrap();
    assert_eq!(account.email, EMAIL);
    assert_eq!(account.api_key.reveal(), crate::fixture::KEY);
}

#[tokio::test]
async fn the_browser_signs_in_where_it_can_come_back() {
    let server = tidepool().await;
    let mut auth = entered(&server).await;
    auth.entrance.as_mut().unwrap().take_links();
    press(&mut auth, "Continue with GitHub").await;
    assert!(shows(&auth, "Sign in with GitHub in your browser."));
    assert!(!shows(&auth, "Your browser can't bring you back"));
    let bad = Message::Returned("zulip://login?email=a".into());
    assert!(settle(&mut auth, vec![bad]).await.is_none());
    assert!(shows(&auth, "Sign-in failed. Try again."));
    press(&mut auth, "Back").await;
    assert!(shows(&auth, "Continue with GitHub"));
}

/// The address that a server redirects the browser to, for a pad of zeros.
fn callback(server: &str) -> Message {
    let key: String = "k".repeat(32);
    let key: String = key.bytes().map(|byte| format!("{byte:02x}")).collect();
    let address = format!("zulip://login?otp_encrypted_api_key={key}&email={EMAIL}&realm={server}");
    Message::Returned(address.into())
}

#[test]
fn the_browser_signs_in_only_to_the_server_that_was_asked() {
    let mut auth = Auth::waiting();
    let refused = auth.update(callback("https://harbor.example"));
    assert!(refused.instruction.is_none());
    assert!(shows(&auth, "You signed in to a different server."));
    let taken = auth.update(callback("https://iced.zulipchat.com"));
    let Some(Instruction::Authenticated(account)) = taken.instruction else {
        panic!("it is the right one");
    };
    assert_eq!(account.api_key.reveal(), "k".repeat(32));
    // Without a browser login in progress, the address is ignored.
    let late = Auth::new().update(callback("https://iced.zulipchat.com"));
    assert!(late.instruction.is_none());
}

#[tokio::test]
async fn a_password_that_was_given_up_does_not_sign_in_later() {
    let server = tidepool().await;
    let mut auth = entered(&server).await;
    fill(&mut auth, entrance::Message::Login(EMAIL.into())).await;
    fill(&mut auth, entrance::Message::Password("right".into())).await;
    let submit = Message::Entrance(entrance::Message::Submit);
    let task = auth.update(submit.clone()).task;
    assert!(shows(&auth, "Signing in..."));
    let _ = auth.update(Message::Entrance(entrance::Message::Back));
    assert!(testing::finish(task).await.is_empty());

    let answer = entrance::Message::Answered(Ok(session::Account {
        email: EMAIL.into(),
        ..crate::fixture::account()
    }));
    let late = auth.update(Message::Entrance(answer));
    assert!(late.instruction.is_none());
    let task = auth.update(submit).task;
    drop(auth);
    assert!(testing::finish(task).await.is_empty());
}

#[tokio::test]
async fn what_is_typed_goes_to_the_labeled_field_and_tab_to_the_next() {
    let server = tidepool().await;
    let mut auth = entered(&server).await;
    act(&mut auth, |ui| {
        ui.click("Email").unwrap();
        let _ = ui.typewrite("a");
        testing::focus_next(ui);
        let _ = ui.typewrite("s");
    })
    .await;
    let entrance = auth.entrance.as_ref().unwrap();
    assert_eq!(entrance.typed(), ("a", "s"));
}

#[tokio::test]
async fn neither_a_message_nor_the_log_shows_a_secret() {
    let server = tidepool().await;
    let mut auth = entered(&server).await;
    auth.entrance.as_mut().unwrap().take_links();
    let messages = [
        Message::Entrance(entrance::Message::Browse(0)),
        Message::Returned("zulip://login?email=hush&key=hush".into()),
        callback("https://elsewhere.example"),
        Message::Entrance(entrance::Message::Password("hush".into())),
        Message::Entrance(entrance::Message::Key("hush".into())),
    ];
    let shown = format!("{messages:?}");
    assert!(
        !shown.contains("hush") && !shown.contains("6b6b"),
        "{shown}"
    );
    let log = crate::fixture::logged(|| {
        for message in messages {
            let _ = auth.update(message);
        }
        let _ = Auth::new().update(callback("https://iced.zulipchat.com"));
    });
    assert!(log.contains("not valid"), "{log}");
    assert!(!log.contains("hush") && !log.contains("6b6b") && !log.contains("kkkk"));
}
