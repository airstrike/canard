//! Parses Zulip's flavor of Markdown: replies, quotes, mentions, pictures and
//! links.

mod github;
pub mod links;
mod reference;

use std::borrow::Cow;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use canard_client::upload;
use canard_model::message;
use regex::Regex;
use ui::component::Tone;
use ui::component::embed;
use ui::component::reply::Piece;
use ui::content::markdown;
use ui::theme::code::Palette;
use ui::{Element, Theme};

use self::links::Link;
use self::reference::Reference;
use crate::org::emoji::catalog::Standard;
use crate::org::{Org, linkifier};

/// The parsed content of a message.
pub struct Content {
    markdown: markdown::Content,
    /// The mentions of users, groups, channels and topics, in the order they
    /// appear in the Markdown.
    references: Vec<Reference>,
    /// The uploaded pictures, which show below the text.
    pub pictures: Vec<Picture>,
    /// The links to other sites.
    pub links: Vec<Link>,
    /// The card, if this is a message of the GitHub integration. `markdown` is
    /// then the body of the card.
    card: Option<github::Card>,
}

impl Content {
    /// Draw the text or the card. Mentions show the current names.
    pub fn view<'a, Message: Clone + 'static>(
        &'a self,
        org: &Org,
        theme: &Theme,
        palette: &Palette,
        is_dim: bool,
        on_link: impl Fn(markdown::Uri) -> Message + 'a,
    ) -> Element<'a, Message> {
        let mentions = self.references.iter().map(|it| it.resolve(org));
        let mentions = mentions.collect();
        let Some(card) = &self.card else {
            return markdown::view(&self.markdown, theme, palette, mentions, is_dim, on_link);
        };
        let on_press = card.url.clone().map(&on_link);
        let body = card
            .body
            .is_some()
            .then(|| markdown::view(&self.markdown, theme, palette, mentions, is_dim, on_link));
        embed::card(&*card.title, on_press)
            .site(Some(&*card.person))
            .description(card.note.as_deref())
            .edge(match card.event {
                github::Event::Opened => Some(Tone::Success),
                github::Event::Closed => Some(Tone::Danger),
                github::Event::Pushed | github::Event::Merged => Some(Tone::Accent),
                github::Event::Other => None,
            })
            .body(body)
            .into()
    }

    /// Whether it shows as a card. A card has no link previews below it.
    pub fn is_card(&self) -> bool {
        self.card.is_some()
    }
}

/// A picture in a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub name: String,
    pub path: upload::Path,
}

/// The quote at the start of a reply.
pub(super) struct Quote<'a> {
    /// The name in the line above the quote, in the form of a mention.
    sender: Option<&'a str>,
    /// The link in that line, to the quoted message.
    pub link: Option<&'a str>,
    words: &'a str,
    /// The message below the quote.
    rest: &'a str,
}

impl<'a> Quote<'a> {
    /// Parse the quote at the start of a message, if there is one. A quote
    /// further down is part of the text.
    pub fn parse(content: &'a str) -> Option<Self> {
        let (first, below) = content.split_once('\n')?;
        let named = first
            .strip_prefix("@_**")
            .and_then(|name| name.split_once("**"));
        let sender = named.map(|(name, _)| name);
        let link = named
            .and_then(|(_, said)| said.split_once("]("))
            .and_then(|(_, link)| link.split_once(')'))
            .map(|(link, _)| link);
        let (opening, inside) = match sender {
            Some(_) => below.split_once('\n')?,
            None => (first, below),
        };
        let (marks, _) = fence(opening).filter(|(_, language)| *language == "quote")?;
        let mut length = 0;
        for line in inside.split_inclusive('\n') {
            if line.trim() == marks {
                let rest = &inside[length + line.len()..];
                return Some(Self {
                    sender,
                    link,
                    words: inside[..length].trim_end_matches('\n'),
                    rest: rest.strip_prefix('\n').unwrap_or(rest),
                });
            }
            length += line.len();
        }
        None
    }

    /// Whether this message can be the quoted one: it has the same sender and
    /// text.
    pub fn is_of(&self, message: &message::Message) -> bool {
        let is_sender = self.sender.map(Named::parse).is_some_and(|sender| {
            let is_named = message.sender_full_name == sender.name;
            sender.id.map_or(is_named, |id| id == message.sender_id)
        });
        is_sender && message.content.trim_end_matches('\n') == self.words
    }
}

/// Put a message in a quote block. Its fence is longer than any in the message,
/// as an equal one would end the quote.
pub fn quote(content: &str) -> String {
    let mut longest = 2;
    let mut run = 0;
    for character in content.chars() {
        run = if character == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    format!("{fence}quote\n{content}\n{fence}")
}

/// Cut a text to the length that fits above a reply.
fn shorten(pieces: Vec<Piece>) -> Vec<Piece> {
    const MAX: usize = 80;

    let mut left = MAX;
    let mut kept = Vec::new();
    for piece in pieces {
        let (Piece::Words(words) | Piece::Link(words)) = &piece;
        let length = words.chars().count();
        if length <= left {
            left -= length;
            kept.push(piece);
            continue;
        }
        let start = |words: String| words.chars().take(left).collect();
        kept.push(match piece {
            Piece::Words(words) => Piece::Words(start(words)),
            Piece::Link(words) => Piece::Link(start(words)),
        });
        kept.push(Piece::Words("...".to_owned()));
        break;
    }
    kept
}

/// A user in a mention, as in `Ada Lovelace|7`. The id is only there if several
/// users have the name.
#[derive(Debug, PartialEq, Eq)]
struct Named<'a> {
    name: &'a str,
    id: Option<i64>,
}

impl<'a> Named<'a> {
    fn parse(written: &'a str) -> Self {
        let numbered = written.rsplit_once('|');
        let numbered = numbered.and_then(|(name, id)| Some((name, id.parse().ok()?)));
        match numbered {
            Some((name, id)) => Self { name, id: Some(id) },
            None => Self {
                name: written,
                id: None,
            },
        }
    }

    /// Whether the mention is for this user, or for everyone.
    fn is_for(&self, id: i64, name: &str) -> bool {
        self.id
            .map_or([name, "all", "everyone"].contains(&self.name), |own| {
                own == id
            })
    }
}

/// The message that a reply quotes.
#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub sender: String,
    /// Only set if the mention contains the id.
    pub sender_id: Option<i64>,
    /// The link to the quoted message.
    pub link: Option<String>,
    /// The start of the quoted text, on one line and without markup.
    pub preview: Vec<Piece>,
}

impl Reply {
    /// Parse the quote from the start of a message, if there is one.
    pub fn parse(content: &str, emoji: &Standard) -> Option<Self> {
        let quote = Quote::parse(content)?;
        let sender = quote.sender.map(Named::parse);
        Some(Self {
            sender: sender.as_ref().map_or("Quoted", |it| it.name).to_owned(),
            sender_id: sender.and_then(|it| it.id),
            link: quote.link.map(str::to_owned),
            preview: shorten(pieces(quote.words, emoji)),
        })
    }
}

/// Parses the messages of an organization, with its emoji and linkifiers.
#[derive(Default)]
pub struct Reader {
    /// The address of the server, to tell its own pictures from others.
    pub server: String,
    /// The emoji catalog, for shortcodes in messages.
    pub emoji: Arc<Standard>,
    linkifiers: Arc<linkifier::List>,
}

impl Reader {
    /// A reader for this server. It has only the usual emoji and no linkifiers.
    pub fn new(server: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            ..Self::default()
        }
    }

    /// Use these emoji and linkifiers. `None` if they are the current ones.
    /// Otherwise returns which texts have to be parsed again.
    pub fn update(
        &mut self,
        emoji: &Arc<Standard>,
        linkifiers: &Arc<linkifier::List>,
    ) -> Option<impl Fn(&str) -> bool + use<>> {
        let has_emoji = !Arc::ptr_eq(&self.emoji, emoji);
        let has_linkifiers = !Arc::ptr_eq(&self.linkifiers, linkifiers);
        if !has_emoji && !has_linkifiers {
            return None;
        }
        self.emoji = Arc::clone(emoji);
        self.linkifiers = Arc::clone(linkifiers);
        // Every shortcode has a colon.
        Some(move |content: &str| has_linkifiers || content.contains(':'))
    }

    /// Parse a message. One of the GitHub integration can become a card.
    pub fn read(&self, message: &message::Message) -> Content {
        let Some(mut card) = github::parse(message) else {
            return self.parse(&message.content);
        };
        let emoji = &self.emoji;
        card.person = emojify(&card.person, emoji).into_owned();
        card.title = emojify(&card.title, emoji).into_owned();
        card.note = card.note.map(|note| emojify(&note, emoji).into_owned());
        let body = card.body.as_deref().unwrap_or_default();
        let mut references = Vec::new();
        let text = lines(body, emoji, &mut Names::Marked(&mut references)).join("\n");
        Content {
            markdown: markdown::parse(&self.linkifiers.link(&text)),
            references,
            pictures: Vec::new(),
            links: Vec::new(),
            card: Some(card),
        }
    }

    /// Parse the body of a message, without the quote it replies to.
    pub fn parse(&self, content: &str) -> Content {
        let (text, pictures) = split(content, &self.server);
        let mut references = Vec::new();
        let text = standard(&text, &self.emoji, &mut Names::Marked(&mut references));
        Content {
            markdown: markdown::parse(&self.linkifiers.link(&text)),
            references,
            pictures,
            links: links::parse(content, &self.server),
            card: None,
        }
    }
}

/// A Markdown link or picture. The pattern matches code first, so that links in
/// code are skipped.
static LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"`+[^`]*`+|!?\[([^\]]*)\]\(\s*<?([^\s)>]+)>?(?:\s+"[^"]*")?\s*\)"#));

/// Whether a message may have link previews: it links to another site and is not
/// shown as a card.
pub fn has_previews(message: &message::Message) -> bool {
    let content = &message.content;
    let has_link = content.contains("https://") || content.contains("http://");
    has_link && !github::is_card(message)
}

/// Whether a message has a video that was uploaded to `server`.
pub fn has_video(content: &str, server: &str) -> bool {
    has_upload(content, server, upload::Path::is_video)
}

/// Whether a message has a picture or a video that was uploaded to `server`.
pub fn has_media(content: &str, server: &str) -> bool {
    has_upload(content, server, |path| path.is_picture() || path.is_video())
}

fn has_upload(content: &str, server: &str, is_it: impl Fn(&upload::Path) -> bool) -> bool {
    let links = LINK_RE
        .captures_iter(content)
        .filter_map(|link| link.get(2));
    links
        .filter_map(|link| upload::Path::parse(server, link.as_str()))
        .any(|path| is_it(&path))
}

/// Take the pictures that were uploaded to `server` out of a message. A line
/// with only pictures is removed. A line with other text keeps its links.
pub fn split(content: &str, server: &str) -> (String, Vec<Picture>) {
    let mut pictures: Vec<Picture> = Vec::new();
    let mut kept = Vec::new();
    let mut open: Option<&str> = None;
    for line in content.lines() {
        // Links in quotes and code stay as they are.
        if let Some(marks) = open {
            if line.trim() == marks {
                open = None;
            }
            kept.push(line);
            continue;
        }
        open = fence(line).map(|(marks, _)| marks);
        let mut found = false;
        let rest = LINK_RE.replace_all(line, |link: &regex::Captures<'_>| {
            let path = link
                .get(2)
                .and_then(|url| upload::Path::parse(server, url.as_str()))
                .filter(upload::Path::is_picture);
            let Some(path) = path else {
                return link[0].to_owned();
            };
            found = true;
            if !pictures.iter().any(|known| known.path == path) {
                let name = Some(&link[1]).filter(|name| !name.is_empty());
                pictures.push(Picture {
                    name: name.unwrap_or(path.name()).to_owned(),
                    path,
                });
            }
            String::new()
        });
        if !found || !rest.trim().is_empty() {
            kept.push(line);
        }
    }
    (kept.join("\n").trim_end().to_owned(), pictures)
}

/// The text of a message on one line, without markup.
pub fn snippet(content: &str, emoji: &Standard) -> String {
    let words = pieces(content, emoji).into_iter().map(|piece| match piece {
        Piece::Words(words) | Piece::Link(words) => words,
    });
    words.collect()
}

/// The same as [`snippet`], but with links as separate pieces.
fn pieces(content: &str, emoji: &Standard) -> Vec<Piece> {
    // Markers around a link, from the private use area of Unicode. No font has
    // a letter for them.
    const START: char = '\u{E000}';
    const END: char = '\u{E001}';
    static NAMED_RE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"!?\[([^\]]*)\]\([^)]*\)|<(https?:[^>]*)>"));
    // A code fence, the start of a quote, heading or list item, or marks for
    // bold, italic, code or strikethrough.
    static MARK_RE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?m)^[\s>]*(?:```|~~~).*$|^\s*(?:>|#+|[-*])\s+|~~|[*`]"));
    let content = prepare(&redact(content), emoji).replace([START, END], "");
    let content = NAMED_RE.replace_all(&content, |found: &regex::Captures<'_>| {
        let words = found.get(1).or(found.get(2)).map_or("", |it| it.as_str());
        if words.trim().is_empty() {
            return String::new();
        }
        format!("{START}{}{END}", words.trim())
    });
    let content = MARK_RE.replace_all(&content, "");
    let words: Vec<&str> = content.split_whitespace().collect();
    let mut pieces = Vec::new();
    for part in words.join(" ").split_inclusive([START, END]) {
        let piece = match part.strip_suffix(END) {
            Some(words) => Piece::Link(words.to_owned()),
            None => Piece::Words(part.trim_end_matches(START).to_owned()),
        };
        if !matches!(&piece, Piece::Words(words) | Piece::Link(words) if words.is_empty()) {
            pieces.push(piece);
        }
    }
    pieces
}

/// The [`snippet`] of a message, or the name of its first picture if it has no
/// text.
pub fn summary(content: &str, server: &str, emoji: &Standard) -> String {
    let (text, pictures) = split(content, server);
    let words = snippet(&text, emoji);
    match pictures.into_iter().next() {
        Some(picture) if words.is_empty() => picture.name,
        _ => words,
    }
}

/// Remove the hidden text of spoilers, and keep their titles.
fn redact(content: &str) -> String {
    let mut kept = Vec::new();
    let mut rest = content.lines();
    while let Some(line) = rest.next() {
        // A spoiler can be inside a quote.
        let bare = |line: &str| line.trim_start_matches(['>', ' ', '\t']).to_owned();
        let opening = bare(line);
        let spoiler = fence(&opening).and_then(|(marks, language)| {
            let title = language.strip_prefix("spoiler")?;
            (title.is_empty() || title.starts_with(' ')).then(|| (marks, title.trim()))
        });
        let Some((marks, title)) = spoiler else {
            kept.push(line.to_owned());
            continue;
        };
        kept.push(if title.is_empty() {
            "(spoiler)".to_owned()
        } else {
            format!("{title} (spoiler)")
        });
        rest.by_ref().find(|line| bare(line).trim() == marks);
    }
    kept.join("\n")
}

/// What to do with the mentions in a text.
enum Names<'a> {
    /// Write them as plain text.
    Plain,
    /// Mark them so that they are drawn as mentions, and collect them here.
    Marked(&'a mut Vec<Reference>),
}

/// Convert a message to standard Markdown, with mentions as plain text. The
/// quote of a reply is left out.
pub fn prepare(content: &str, emoji: &Standard) -> String {
    standard(content, emoji, &mut Names::Plain)
}

fn standard(content: &str, emoji: &Standard, names: &mut Names<'_>) -> String {
    let content = Quote::parse(content).map_or(content, |quote| quote.rest);
    lines(content, emoji, names).join("\n")
}

/// Convert Zulip's extensions to standard Markdown, line by line: quote blocks,
/// bare web addresses and mentions.
fn lines(content: &str, emoji: &Standard, names: &mut Names<'_>) -> Vec<String> {
    let mut written = Vec::new();
    let mut rest = content.lines();
    while let Some(line) = rest.next() {
        let Some((fence, language)) = fence(line) else {
            written.push(mark_up(line, emoji, names));
            continue;
        };
        let inside: Vec<&str> = rest
            .by_ref()
            .take_while(|line| line.trim() != fence)
            .collect();
        let inside = inside.join("\n");
        if language == "quote" {
            let quoted = lines(&inside, emoji, names);
            written.extend(quoted.iter().map(|line| format!("> {line}")));
            // Without the empty line, the next line would continue the quote.
            written.push(String::new());
        } else {
            written.extend([line.to_owned(), inside, fence.to_owned()]);
        }
    }
    written
}

/// The marks and the language of a line that opens a code fence.
fn fence(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let mark = line.chars().next().filter(|mark| "`~".contains(*mark))?;
    let language = line.trim_start_matches(mark);
    let marks = &line[..line.len() - language.len()];
    // Backticks later in the line make it inline code.
    (marks.len() >= 3 && !language.contains('`')).then(|| (marks, language.trim()))
}

/// Replace emoji shortcodes with emoji, and mentions with names.
pub fn emojify<'a>(text: &'a str, emoji: &Standard) -> Cow<'a, str> {
    static NAME_RE: LazyLock<Regex> = LazyLock::new(|| {
        let reference = Reference::PATTERN;
        pattern(&format!(
            r"`+[^`]*`+|:(?<emoji>[\w+-]+):|(?<reference>{reference})"
        ))
    });
    NAME_RE.replace_all(text, |found: &regex::Captures<'_>| {
        if let Some(name) = found.name("emoji") {
            let characters = emoji.spelled(name.as_str());
            return characters.unwrap_or(&found[0]).to_owned();
        }
        let named = found.name("reference");
        let named = named.and_then(|it| reference(text, it.range()));
        named.map_or_else(|| found[0].to_owned(), |it| it.words())
    })
}

/// The mention at `range` of a text. `None` if it is inside a word.
fn reference(text: &str, range: Range<usize>) -> Option<Reference> {
    let before = text[..range.start].chars().next_back();
    reference::can_follow(before).then(|| Reference::parse(&text[range]))?
}

/// Mark the bare web addresses of a line as links, and replace emoji shortcodes
/// with emoji. Mentions are handled as `names` says.
fn mark_up(line: &str, emoji: &Standard, names: &mut Names<'_>) -> String {
    // Code, links and addresses in angle brackets are matched first, so that
    // they stay as they are.
    static MARKS_RE: LazyLock<Regex> = LazyLock::new(|| {
        let reference = Reference::PATTERN;
        pattern(&format!(
            r"`+[^`]*`+|\[[^\]]*\]\([^)]*\)|<[^>]*>|(?<address>https?://[^\s<>`]+)|:(?<emoji>[\w+-]+):|(?<reference>{reference})",
        ))
    });
    MARKS_RE
        .replace_all(line, |found: &regex::Captures<'_>| {
            if let Some(name) = found.name("emoji") {
                let characters = emoji.spelled(name.as_str());
                return characters.unwrap_or(&found[0]).to_owned();
            }
            if let Some(named) = found.name("reference") {
                let Some(reference) = reference(line, named.range()) else {
                    return found[0].to_owned();
                };
                return match names {
                    Names::Plain => reference.words(),
                    Names::Marked(references) => {
                        references.push(reference);
                        markdown::mention(references.len() - 1)
                    }
                };
            }
            let Some(address) = found.name("address") else {
                return found[0].to_owned();
            };
            let link = links::address(address.as_str());
            format!("<{link}>{}", &address.as_str()[link.len()..])
        })
        .into_owned()
}

/// Whether Zulip `content` mentions this user, or everyone.
pub fn mentions(content: &str, id: i64, name: &str) -> bool {
    let named = content.split("@**").skip(1);
    named
        .filter_map(|rest| rest.split_once("**"))
        .any(|(written, _)| Named::parse(written).is_for(id, name))
}

/// Compile a pattern of this module.
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the pattern is a constant that the tests compile")
}

#[cfg(test)]
mod tests {
    use canard_model::linkifier::Linkifier;
    use ui::testing;

    use super::*;
    use crate::fixture;

    const SERVER: &str = "https://harbor.example";

    fn read(preview: Vec<Piece>) -> String {
        let words = preview.into_iter().map(|piece| match piece {
            Piece::Words(words) | Piece::Link(words) => words,
        });
        words.collect()
    }

    #[test]
    fn a_reply_has_the_words_of_a_link_in_place_of_its_markup() {
        let preview = |words: &str| {
            let content = format!("@_**Ada|7** said:\n```quote\n{words}\n```\nYes");
            let reply = Reply::parse(&content, &Standard::default());
            reply.unwrap().preview
        };
        let words = |words: &str| Piece::Words(words.into());
        let link = |words: &str| Piece::Link(words.into());
        assert_eq!(preview("[iced](https://docs.iced.rs)"), [link("iced")]);
        assert_eq!(
            preview("See **both**: https://a.example/b, [the *plan*](https://b.example) - now"),
            [
                words("See both: "),
                link("https://a.example/b"),
                words(", "),
                link("the plan"),
                words(" - now")
            ]
        );
        // The address of a link does not count towards the length.
        let address = "long/".repeat(40);
        let content = format!("[here](https://a.example/{address}) it is");
        assert_eq!(preview(&content), [link("here"), words(" it is")]);
        let content = format!("Go: https://a.example/{address}");
        let shown = preview(&content);
        assert_eq!(shown.len(), 3);
        assert_eq!(shown[2], words("..."));
        assert_eq!(read(shown).chars().count(), 83);
    }

    #[test]
    fn a_snippet_leaves_out_what_a_spoiler_hides() {
        for (content, read) in [
            (
                "```spoiler The end\nShe did\n```\nOh",
                "The end (spoiler) Oh",
            ),
            ("Oh\n~~~~ spoiler\n```\nShe did\n```\n~~~~", "Oh (spoiler)"),
            ("```spoilers\nno\n```", "no"),
        ] {
            assert_eq!(snippet(content, &Standard::default()), read);
        }
    }

    #[test]
    fn names_of_emoji_turn_into_them_except_in_code_and_addresses() {
        for (content, read) in [
            ("Done :tada::+1:", "Done \u{1F389}\u{1F44D}"),
            ("at 10:30:45 :duck_boat:", "at 10:30:45 :duck_boat:"),
            ("`:tada:` it", "`:tada:` it"),
            ("```\n:tada:\n```", "```\n:tada:\n```"),
            ("https://a.example/:eyes:/", "<https://a.example/:eyes:/>"),
        ] {
            assert_eq!(prepare(content, &Standard::default()), read);
        }
        let quote = "```quote\nLook :eyes:\n```\nYes";
        let Reply { preview, .. } = Reply::parse(quote, &Standard::default()).unwrap();
        assert_eq!(read(preview), "Look \u{1F440}");
    }

    /// The text of a message, and the names of its pictures.
    fn parts(content: &str) -> (String, Vec<String>) {
        let (text, pictures) = split(content, SERVER);
        (text, pictures.into_iter().map(|it| it.name).collect())
    }

    #[test]
    fn a_line_with_only_picture_links_is_replaced_by_the_pictures() {
        for (content, text, names) in [
            ("[a.png](/user_uploads/2/a.png)", "", vec!["a.png"]),
            ("![](/user_uploads/2/x/a.png)", "", vec!["a.png"]),
            (
                "Look:\n[a](https://harbor.example/user_uploads/2/a.JPG \"A\") ![b](/user_uploads/2/b.webp)\nNice?",
                "Look:\nNice?",
                vec!["a", "b"],
            ),
            (
                "See [the plan](/user_uploads/2/a.gif) first",
                "See [the plan](/user_uploads/2/a.gif) first",
                vec!["the plan"],
            ),
            (
                "[a](/user_uploads/2/a.png)\n[again](/user_uploads/2/a.png)",
                "",
                vec!["a"],
            ),
        ] {
            let names = names.into_iter().map(String::from).collect();
            assert_eq!(parts(content), (text.to_owned(), names), "{content}");
        }
    }

    #[test]
    fn other_files_other_sites_and_code_stay_as_they_are() {
        for content in [
            "[a.csv](/user_uploads/2/a.csv)",
            "[a.png](https://elsewhere.example/user_uploads/2/a.png)",
            "![a](https://elsewhere.example/a.png)",
            "`[a.png](/user_uploads/2/a.png)`",
            "```\n[a.png](/user_uploads/2/a.png)\n```",
            "```quote\n[a.png](/user_uploads/2/a.png)\n```\nYes",
        ] {
            assert_eq!(parts(content), (content.to_owned(), Vec::new()));
        }
    }

    #[test]
    fn a_quote_holds_text_with_fences_of_its_own() {
        for quoted in [
            "```rust\nfn main() {}\n```",
            "````\n```\n````",
            "`one`",
            "plain",
        ] {
            let sent = format!("@_**Ada** said:\n{}\n\nThanks!", quote(quoted));
            let parsed = Quote::parse(&sent).unwrap();
            assert_eq!(parsed.sender, Some("Ada"));
            assert_eq!(parsed.words, quoted);
            assert_eq!(parsed.rest, "Thanks!");
        }
        assert!(quote("plain").starts_with("```quote\n"));
    }

    #[test]
    fn extract_reply_from_zulip_format() {
        let content = "@_**Alice** [said](https://example.com/#narrow/stream/1/topic/test/near/100):\n```quote\nHello world\n```\n\nMy reply here";
        let result = Reply::parse(content, &Standard::default());
        assert!(result.is_some());
        let Reply {
            sender, preview, ..
        } = result.unwrap();
        assert_eq!(sender, "Alice");
        assert_eq!(read(preview), "Hello world");
    }

    #[test]
    fn extract_reply_no_match() {
        let content = "Just a normal message";
        assert!(Reply::parse(content, &Standard::default()).is_none());
    }

    #[test]
    fn extract_reply_truncates_long_preview() {
        let long_quote = "a".repeat(200);
        let content = format!(
            "@_**Bob** [said](https://example.com/link):\n```quote\n{long_quote}\n```\n\nReply"
        );
        let result = Reply::parse(&content, &Standard::default());
        assert!(result.is_some());
        let Reply {
            sender, preview, ..
        } = result.unwrap();
        assert_eq!(sender, "Bob");
        assert_eq!(read(preview), format!("{}...", "a".repeat(80)));
    }

    #[test]
    fn preprocess_strips_reply_quote() {
        let content = "@_**Alice** [said](https://example.com/link):\n```quote\nOriginal message\n```\n\nMy reply";
        let processed = prepare(content, &Standard::default());
        assert_eq!(processed, "My reply");
        assert!(!processed.contains("quote"));
    }

    #[test]
    fn extract_standalone_quote_block() {
        let content = "```quote\nSome quoted text\n```\n\nActual message body";
        let result = Reply::parse(content, &Standard::default());
        assert!(result.is_some());
        let Reply {
            sender, preview, ..
        } = result.unwrap();
        assert_eq!(sender, "Quoted");
        assert_eq!(read(preview), "Some quoted text");
    }

    #[test]
    fn preprocess_strips_standalone_quote() {
        let content = "```quote\nQuoted text here\n```\n\nMessage after quote";
        let processed = prepare(content, &Standard::default());
        assert_eq!(processed, "Message after quote");
    }

    #[test]
    fn reply_re_preferred_over_quote_re() {
        let content =
            "@_**Alice** [said](https://example.com/link):\n```quote\nHello\n```\n\nReply";
        let result = Reply::parse(content, &Standard::default());
        assert!(result.is_some());
        let Reply { sender, .. } = result.unwrap();
        assert_eq!(sender, "Alice"); // Not "Quoted"
    }

    #[test]
    fn quote_with_multiline_content() {
        let content = "```quote\nLine one\nLine two\nLine three\n```\n\nBody";
        let result = Reply::parse(content, &Standard::default());
        assert!(result.is_some());
        let Reply { preview, .. } = result.unwrap();
        assert_eq!(read(preview), "Line one Line two Line three");
    }

    #[test]
    fn strip_mention_id_from_sender() {
        let content =
            "@_**Ada Lovelace|7** [said](https://example.com/link):\n```quote\nHello\n```\n\nReply";
        let result = Reply::parse(content, &Standard::default());
        assert!(result.is_some());
        let reply = result.unwrap();
        assert_eq!(reply.sender, "Ada Lovelace"); // ID suffix stripped
        assert_eq!(reply.sender_id, Some(7));
        assert_eq!(reply.link.as_deref(), Some("https://example.com/link"));
    }

    #[test]
    fn standalone_quote_with_mention_before() {
        let content = "@_**Bob|999** \n```quote\nSome text\n```\n\nBody";
        let result = Reply::parse(content, &Standard::default());
        assert!(result.is_some());
        let Reply {
            sender, preview, ..
        } = result.unwrap();
        assert_eq!(sender, "Bob");
        assert_eq!(read(preview), "Some text");
    }

    #[test]
    fn a_mention_is_for_the_person_it_names() {
        for content in [
            "Hi @**Ada**!",
            "Hi @**Ada|7**!",
            "Hi @**Ada B|7**!",
            "Hi @**all**!",
        ] {
            assert!(mentions(content, 7, "Ada"), "{content}");
        }
        for content in ["Hi Ada!", "Hi @_**Ada|7**!", "Hi @**Ada B|8**!"] {
            assert!(!mentions(content, 7, "Ada"), "{content}");
        }
    }

    #[test]
    fn a_quote_within_a_message_keeps_the_text_around_it() {
        let content = "Before\n```` quote\nOne\n```rust\nlet a = 1;\n```\n````\nAfter";
        assert!(Reply::parse(content, &Standard::default()).is_none());
        assert_eq!(
            prepare(content, &Standard::default()),
            "Before\n> One\n> ```rust\n> let a = 1;\n> ```\n\nAfter"
        );
    }

    #[test]
    fn a_bare_address_becomes_a_link() {
        for (content, processed) in [
            ("See https://a.example/b.", "See <https://a.example/b>."),
            ("(https://a.example)", "(<https://a.example>)"),
            ("https://a.example/b_(c)", "<https://a.example/b_(c)>"),
            ("(https://a.example/b_(c))", "(<https://a.example/b_(c)>)"),
            ("`https://a.example`", "`https://a.example`"),
            ("[a](https://a.example)", "[a](https://a.example)"),
            ("<https://a.example>", "<https://a.example>"),
            ("(<https://a.example>)", "(<https://a.example>)"),
            ("[a](<https://a.example>)", "[a](<https://a.example>)"),
            ("```\nhttps://a.example\n```", "```\nhttps://a.example\n```"),
        ] {
            assert_eq!(prepare(content, &Standard::default()), processed);
        }
    }

    #[test]
    fn names_are_marked_but_for_those_in_code_links_and_words() {
        let named = |content: &str| {
            let found = Reader::new(SERVER).parse(content).references;
            found.iter().map(Reference::words).collect::<Vec<_>>()
        };
        assert_eq!(
            named("@**Ada** see (#**boats>A leak**), @_**Bo|3** and @*crew*"),
            ["@Ada", "#boats \u{203a} A leak", "Bo", "@crew"]
        );
        assert_eq!(named("Yes\n```quote\n@**Bo**\n```"), ["@Bo"]);
        assert_eq!(named("> #**boats**"), ["#boats"]);
        for content in [
            "`#**boats**`",
            "```\n@**Ada**\n```",
            "[@**Ada**](https://a.example)",
            "a@**Ada**",
            "# **boats**",
            "#**bo\nats**",
        ] {
            assert!(named(content).is_empty(), "{content}");
        }
    }

    #[test]
    fn a_name_in_an_excerpt_is_plain() {
        let content = "@**Ada|7** see #**boats>A leak@42** or `#**boats**`";
        let plain = "@Ada see #boats \u{203a} A leak or";
        let emoji = Standard::default();
        assert_eq!(emojify(content, &emoji), format!("{plain} `#**boats**`"));
        let words = snippet("@**Ada|7** see #**boats>A leak@42** or", &emoji);
        assert_eq!(words, plain);
    }

    #[test]
    fn a_snippet_has_only_words() {
        let content = "# Hi @**Ada|7**\nsee [the *board*](https://a.example) or https://b.example\n```rust\nlet a = 1;\n```\n> **old** `code`";
        assert_eq!(
            snippet(content, &Standard::default()),
            "Hi @Ada see the board or https://b.example let a = 1; old code"
        );
    }

    /// Turns `#12` into a link.
    fn numbers() -> Arc<linkifier::List> {
        Arc::new(linkifier::List::new(vec![Linkifier {
            pattern: r"#(?P<id>\d+)".into(),
            template: "https://a.example/{id}".into(),
        }]))
    }

    /// The link that opens when the start of a text is pressed.
    fn pressed(content: &Content, words: &str) -> Option<String> {
        let (theme, palette) = (testing::theme(), testing::palette());
        let org = fixture::org();
        let view = content.view(&org, &theme, &palette, false, |url| url);
        let mut ui = testing::view(view, (600.0, 800.0));
        let place = ui.find(words).unwrap().bounds();
        testing::click(&mut ui, place.x + 4.0, place.center_y());
        ui.into_messages().next()
    }

    #[test]
    fn a_reference_is_a_link_in_quotes_and_cards_but_not_in_code() {
        let mut reader = Reader::new(SERVER);
        let _ = reader.update(&Arc::default(), &numbers());
        let link = Some("https://a.example/12".to_owned());
        for content in [
            "#12",
            "> #12",
            "Look:\n```quote\n#12\n```\nYes",
            "- a\n- #12",
        ] {
            assert_eq!(pressed(&reader.parse(content), "#12"), link, "{content}");
        }
        for content in ["`#12`", "```\n#12\n```"] {
            assert_eq!(pressed(&reader.parse(content), "#12"), None, "{content}");
        }

        let mut message = fixture::message(
            1,
            1,
            "notifications",
            fixture::NOW,
            "ada [commented](https://github.com/a/b/pull/7#issuecomment-1) on \
             [PR #7 Tides](https://github.com/a/b/pull/7):\n\n``` quote\n#12\n```",
        );
        message.client = "ZulipGitHubWebhook".into();
        let card = reader.read(&message);
        assert!(card.is_card());
        assert_eq!(pressed(&card, "#12"), link);
    }

    #[test]
    fn canard_makes_no_preview_for_a_link_of_a_linkifier() {
        let mut reader = Reader::new(SERVER);
        let _ = reader.update(&Arc::default(), &numbers());
        let links = reader.parse("#12 https://b.example/").links;
        let addresses: Vec<_> = links.iter().map(|it| it.url.as_str()).collect();
        assert_eq!(addresses, ["https://b.example/"]);
    }
}
