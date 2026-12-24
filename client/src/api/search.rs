//! Full-text search in messages.

use canard_model::message;
use canard_model::people::People;
use serde::Deserialize;

use crate::{error, preview, response, zulip};

/// A page of search results, newest first.
#[derive(Debug, Clone, Default)]
pub struct Page {
    pub found: Vec<Found>,
    /// Whether there are no older results.
    pub has_oldest: bool,
}

/// Where to search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Scope {
    /// All channels of the organization, without direct messages.
    #[default]
    Channels,
    /// The direct conversation between these people.
    Direct(People),
}

/// A message that contains all the search words.
#[derive(Debug, Clone)]
pub struct Found {
    pub message: message::Message,
    /// Its text without formatting, split where matches start and end.
    pub text: Vec<Part>,
}

impl Found {
    /// Update the text after the message was edited. `html` is the rendered
    /// content, if the server sent it. Matches of the search `words` are marked
    /// again.
    pub fn edit(&mut self, content: &str, html: Option<&str>, words: &str) {
        content.clone_into(&mut self.message.content);
        let parts = html.map_or_else(|| read_plain(content), read);
        let text: String = parts.into_iter().map(|part| part.text).collect();
        self.text = mark(&text, words);
    }
}

/// A piece of the text of a result.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    /// Whether it is a match of the search.
    pub is_match: bool,
}

#[derive(Debug, Deserialize)]
struct Content {
    #[serde(default)]
    messages: Vec<Raw>,
    #[serde(default)]
    found_oldest: bool,
}

#[derive(Debug, Deserialize)]
struct Raw {
    #[serde(flatten)]
    message: message::Message,
    /// The rendered message, with each match in a `<span class="highlight">`.
    #[serde(default)]
    match_content: Option<String>,
}

/// Search a `scope` for `words`. Returns the newest results, or the newest ones
/// before the message with the id `before`.
pub async fn search(
    client: &zulip::Client,
    scope: &Scope,
    words: &str,
    before: Option<i64>,
) -> error::Result<Page> {
    /// How many messages are requested for a page.
    const COUNT: &str = "25";
    /// The first feature level with the `dm` operator.
    const DIRECT: u64 = 177;

    let is_new = client.has(DIRECT);
    let scope = match scope {
        Scope::Channels => {
            let direct = if is_new { "dm" } else { "private" };
            serde_json::json!({"operator": "is", "operand": direct, "negated": true})
        }
        Scope::Direct(people) => {
            let with = if is_new { "dm" } else { "pm-with" };
            serde_json::json!({"operator": with, "operand": people})
        }
    };
    let narrow = serde_json::json!([{"operator": "search", "operand": words}, scope]);
    let anchor = before.map_or_else(|| "newest".to_owned(), |id| id.to_string());
    let request = client.get("/api/v1/messages").query(&[
        ("narrow", &*narrow.to_string()),
        ("anchor", &anchor),
        ("num_before", COUNT),
        ("num_after", "0"),
        ("apply_markdown", "false"),
        ("allow_empty_topic_name", "true"),
    ]);
    let content: Content = response::read(request).await?;
    // The page includes the anchor, which was already in the page before.
    let raw = content.messages.into_iter().rev();
    let raw = raw.filter(|raw| before.is_none_or(|before| raw.message.id < before));
    let found = raw.map(
        |Raw {
             message,
             match_content,
         }| {
            let text = match match_content {
                Some(html) => read(&html),
                None => read_plain(&message.content),
            };
            Found { message, text }
        },
    );
    Ok(Page {
        found: found.collect(),
        has_oldest: content.found_oldest,
    })
}

/// The raw content of a message as one part, for when the server sent no HTML.
fn read_plain(content: &str) -> Vec<Part> {
    vec![Part {
        text: content.to_owned(),
        is_match: false,
    }]
}

/// Split a text into parts that match one of the `words` and parts that don't.
/// Case is ignored.
fn mark(text: &str, words: &str) -> Vec<Part> {
    let is_same = |a: char, b: char| a.to_lowercase().eq(b.to_lowercase());
    let mut words: Vec<&str> = words.split_whitespace().collect();
    // Try longer words first, so that the longest one matches.
    words.sort_by_key(|word| std::cmp::Reverse(word.chars().count()));
    let characters: Vec<char> = text.chars().collect();
    let mut parts: Vec<Part> = Vec::new();
    let mut at = 0;
    while at < characters.len() {
        let found = words.iter().find_map(|word| {
            let count = word.chars().count();
            let here = characters.get(at..at + count)?;
            let fits = here.iter().zip(word.chars()).all(|(a, b)| is_same(*a, b));
            fits.then_some(count)
        });
        let count = found.unwrap_or(1);
        let piece: String = characters[at..at + count].iter().collect();
        let is_match = found.is_some();
        match parts.last_mut() {
            Some(part) if part.is_match == is_match => part.text.push_str(&piece),
            _ => parts.push(Part {
                text: piece,
                is_match,
            }),
        }
        at += count;
    }
    parts
}

/// The text of a rendered message on one line, with the matches as separate
/// parts.
fn read(html: &str) -> Vec<Part> {
    // Previews of links and images are at the end. They are not part of what
    // the sender wrote.
    let end = html.find("<div class=\"message_").unwrap_or(html.len());
    let mut parts = Vec::new();
    // The open `<span>`s, each with whether it marks a match.
    let mut spans: Vec<bool> = Vec::new();
    for (index, piece) in html[..end].split('<').enumerate() {
        let (tag, words) = match index {
            0 => ("", piece),
            _ => piece.split_once('>').unwrap_or((piece, "")),
        };
        let name = tag.split([' ', '/']).next().unwrap_or_default();
        let is_match = spans.contains(&true);
        match name {
            "span" => {
                let class = preview::attribute(&tag[name.len()..], "class");
                spans.push(class.is_some_and(|class| class == "highlight"));
            }
            "img" => {
                let name = preview::attribute(&tag[name.len()..], "alt");
                push(&mut parts, &name.unwrap_or_default(), is_match);
            }
            "" if tag == "/span" => {
                spans.pop();
            }
            "" if matches!(tag, "/a" | "/strong" | "/em" | "/code" | "/del" | "") => {}
            "a" | "strong" | "em" | "code" | "del" => {}
            // Any other tag starts a new line or paragraph, which becomes a
            // space.
            _ => push(&mut parts, " ", false),
        }
        let is_match = spans.contains(&true);
        push(&mut parts, &preview::unescape(words), is_match);
    }
    if let Some(last) = parts.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    parts.retain(|part| !part.text.is_empty());
    parts
}

/// Append text, with each run of whitespace collapsed to one space.
fn push(parts: &mut Vec<Part>, words: &str, is_match: bool) {
    for character in words.chars() {
        let is_space = character.is_whitespace();
        let follows = parts.last().and_then(|part| part.text.chars().last());
        if is_space && follows.is_none_or(|last| last == ' ') {
            continue;
        }
        let character = if is_space { ' ' } else { character };
        match parts.last_mut() {
            Some(part) if part.is_match == is_match => part.text.push(character),
            _ => parts.push(Part {
                text: character.to_string(),
                is_match,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(html: &str) -> String {
        show(read(html))
    }

    fn show(parts: Vec<Part>) -> String {
        let parts = parts.into_iter();
        parts
            .map(|part| match part.is_match {
                true => format!("[{}]", part.text),
                false => part.text,
            })
            .collect()
    }

    #[test]
    fn matches_are_told_from_the_words_around_them() {
        let html = r#"<p>Set the <span class="highlight">trim</span> &amp; hold</p>
<p>it &lt;b&gt;, <strong>then <span class="highlight">register</span></strong>.</p>"#;
        assert_eq!(
            marked(html),
            "Set the [trim] & hold it <b>, then [register]."
        );
    }

    #[test]
    fn the_words_are_found_again_in_a_text_that_changed() {
        assert_eq!(
            show(mark("Trim the \u{c9}tai", "trim \u{e9}t")),
            "[Trim] the [\u{c9}t]ai"
        );
        assert_eq!(show(mark("", "trim")), "");
        assert_eq!(show(mark("a trim", "")), "a trim");
    }

    #[test]
    fn a_span_around_a_match_ends_after_it() {
        let html = r#"<p><span class="user-mention" data-user-id="8">@Ines <span class="highlight">Vale</span> G</span> hi</p>"#;
        assert_eq!(marked(html), "@Ines [Vale] G hi");
    }

    #[test]
    fn emoji_keep_their_names_and_previews_are_left_out() {
        let html = r#"<p>So <img alt=":shipit:" class="emoji" src="/x.png" title="shipit"> it<br>
goes</p><div class="message_embed"><div>A page</div></div>"#;
        assert_eq!(marked(html), "So :shipit: it goes");
    }

    #[test]
    fn broken_html_is_no_reason_to_stop() {
        for html in [
            "",
            "<",
            "</span></span>a",
            "<span class=",
            "a > b < c",
            "é<é",
        ] {
            read(html);
        }
    }
}
