//! Messages that answer others, against a server.

use canard_client::api;

use super::harbor::{harbor, look, signed_in, visit};
use super::*;
use crate::app::chat::composer;

const DESIGN: i64 = 3;

#[tokio::test]
async fn a_press_on_a_reply_leads_to_what_it_answers() {
    let (_server, mut canard) = harbor().await;
    let client = canard.orgs[0].client.clone();
    let words = "Where did [the *ladder*](https://a.example/ladder) go?";
    let sent = api::message::send(&client, DESIGN, "", words).await;
    let id = sent.unwrap();
    visit(&mut canard, DESIGN).await;
    let org = &canard.orgs[0];
    let answered = org.app.as_ref().unwrap().chat.message(id).unwrap();
    let draft = composer::Draft {
        reply: Some(composer::Reply::to(answered, org)),
        ..composer::Draft::default()
    };
    let quote = draft.content();
    assert!(quote.starts_with("@_**Wren Halloway|8** [said](http"));
    // An earlier Canard only wrote a name.
    let bare = format!("@_**Wren Halloway** said:\n```quote\n{words}\n```");
    for quote in [quote, bare] {
        let mut canard = signed_in(&client).await;
        let content = format!("{quote}\n\nBehind the van");
        let sent = api::message::send(&client, DESIGN, "", &content).await;
        sent.unwrap();
        visit(&mut canard, DESIGN).await;
        look(&mut canard, WINDOW).await;
        let pressed: Vec<_> = {
            let mut ui = testing::view(canard.view(), WINDOW);
            testing::click_last(&mut ui, "Where did the ladder go?");
            ui.into_messages().collect()
        };
        assert!(!pressed.is_empty());
        let mut marked = None;
        for message in pressed {
            let task = canard.update(message);
            let app = canard.orgs[0].app.as_ref().unwrap();
            marked = marked.or(app.chat.marked());
            for message in testing::finish(task).await {
                let _ = canard.update(message);
                let app = canard.orgs[0].app.as_ref().unwrap();
                marked = marked.or(app.chat.marked());
            }
        }
        assert_eq!(marked, Some(id), "{quote}");
    }
}
