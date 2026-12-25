//! Cards for the messages of Zulip's GitHub integration. Zulip only sends the
//! Markdown that its templates produce, so the card is parsed from that. A
//! message that does not match completely shows as normal text.

use std::borrow::Cow;
use std::sync::LazyLock;

use canard_model::message;
use regex::{Captures, Regex};

use super::pattern;

/// The `client` of the messages that the integration sends.
const CLIENT: &str = "ZulipGitHubWebhook";

/// The content of a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// The GitHub name of the user who did it, or a mention of their Zulip
    /// user.
    pub person: String,
    /// Such as "[tidepool/gauge] Pull request opened: #7 Sleep".
    pub title: String,
    /// The link of the title. Messages about a branch or a tag have none.
    pub url: Option<String>,
    pub event: Event,
    /// The line below the title, such as the branches of a pull request.
    pub note: Option<String>,
    /// The commits or the quoted text, as Markdown. Long ones are cut.
    pub body: Option<String>,
}

/// The kind of event, which decides the color of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Pushed,
    Opened,
    Closed,
    Merged,
    Other,
}

/// Whether a message is from the GitHub integration and can be shown as a card.
pub fn is_card(message: &message::Message) -> bool {
    parse(message).is_some()
}

/// Parse the card of a message, if it is from the GitHub integration.
pub fn parse(message: &message::Message) -> Option<Card> {
    if message.client != CLIENT {
        return None;
    }
    let content = message.content.replace("\r\n", "\n");
    let content = content.trim();
    push(content)
        .or_else(|| reference(content))
        .or_else(|| event(content, message.topic.as_str()))
}

/// A name on GitHub, such as `octocat` or `dependabot[bot]`, or a silent
/// mention of the Zulip user.
const PERSON: &str = r"@_\*\*.+?\*\*|[\w-]+(?:\[bot\])?";

/// Parse a push with commits.
fn push(content: &str) -> Option<Card> {
    static PUSH_RE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^(?<person>{PERSON}) \[(?<verb>pushed|force pushed)\]\((?<url>https?://[^\s()]+)\) (?<count>\d+) commits? to branch (?<branch>\S+?)(?: of \[(?<repository>[^\[\]]+)\]\(https?://[^\s()]+\))?\.(?: Commits by (?<authors>[^\n]+)\.)?\n\n(?<rows>\* (?:.|\n)+)$"
        ))
    });
    static ROW_RE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"^\* (?<words>.*) \(\[(?<id>[0-9a-f]{7,40})\]\((?<url>https?://[^\s()]+)\)\)$")
    });
    static MORE_RE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^\[and (?:\d+ )?more commit\(s\)\]$"));
    /// How many commits a card shows.
    const MAX: usize = 10;

    let found = PUSH_RE.captures(content)?;
    let url = &found["url"];
    let count: usize = found["count"].parse().ok()?;
    let mut rows: Vec<&str> = found["rows"].lines().collect();
    rows.pop_if(|last| MORE_RE.is_match(last));
    let rows: Option<Vec<Captures<'_>>> = rows.iter().map(|row| ROW_RE.captures(row)).collect();
    let rows = rows.filter(|rows| !rows.is_empty())?;
    let mut lines: Vec<String> = rows
        .iter()
        .take(MAX)
        .map(|row| {
            let (id, words) = (&row["id"][..7], literal(&row["words"]));
            format!("[`{id}`]({}) {words}", &row["url"])
        })
        .collect();
    let rest = count.max(rows.len()) - lines.len();
    if rest > 0 {
        let commits = if rest == 1 { "commit" } else { "commits" };
        lines.push(format!("[and {rest} more {commits}]({url})"));
    }

    let named = found.name("repository").map(|it| it.as_str());
    let repository = match named {
        Some(name) => name,
        None => Item::parse(url)?.repository.rsplit('/').next()?,
    };
    let commits = if count == 1 { "commit" } else { "commits" };
    let pushed = match &found["verb"] {
        "pushed" => format!("{count} new {commits}"),
        _ => format!("{count} {commits} force pushed"),
    };
    Some(Card {
        person: found["person"].to_owned(),
        title: format!("[{repository}:{}] {pushed}", &found["branch"]),
        url: Some(url.to_owned()),
        event: Event::Pushed,
        note: found
            .name("authors")
            .map(|authors| format!("Commits by {}", authors.as_str())),
        body: Some(lines.join("\n")),
    })
}

/// Parse the creation or deletion of a branch or a tag. These messages have no
/// link.
fn reference(content: &str) -> Option<Card> {
    static REFERENCE_RE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^(?<person>{PERSON}) (?<words>(?:created|deleted|pushed|removed) (?:branch|tag) [^\s\[\]]+)$"
        ))
    });
    let found = REFERENCE_RE.captures(content)?;
    let words = &found["words"];
    Some(Card {
        person: found["person"].to_owned(),
        title: capitalized(words.strip_suffix('.').unwrap_or(words)),
        url: None,
        event: Event::Other,
        note: None,
        body: None,
    })
}

/// Parse any other event: a sentence about what a user did, with a link to an
/// issue, commit or similar, and sometimes a quote.
fn event(content: &str, topic: &str) -> Option<Card> {
    /// The brackets in the text of a link are balanced, as in `[WIP]`.
    const LINK: &str = r"\[(?<words>(?:[^\[\]]|\[[^\[\]]*\])+)\]\((?<url>https?://[^\s()]+)\)";
    /// The actions whose word is itself a link.
    const ACTIONS: [&str; 4] = ["pushed", "force pushed", "deleted", "commented"];
    static SENTENCE_RE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^(?::(?<emoji>\w+): )?(?:\[(?<linked>[^\[\]]+)\]\(https?://[^/\s()]+/[^/\s()]+\)|(?<person>{PERSON})) (?<rest>.+)$"
        ))
    });
    static LINK_RE: LazyLock<Regex> = LazyLock::new(|| pattern(LINK));
    // Every action in the templates is in the past tense, such as "opened" or
    // "has locked". Sentences whose subject is not a user don't have one here.
    static ACTION_RE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^(?:has |force )?(?<verb>[a-z]+ed)\b"));

    let (sentence, below) = content.split_once('\n').unwrap_or((content, ""));
    let quote = match below.trim_start_matches('\n') {
        "" => None,
        quoted => Some(quote(quoted)?),
    };
    let found = SENTENCE_RE.captures(sentence)?;
    let person = found.name("linked").or(found.name("person"))?.as_str();
    let emoji = found.name("emoji").map(|it| it.as_str());
    let rest = found.name("rest")?.as_str();

    // The title links to the comment, or else to the last issue, commit or
    // similar.
    let links: Vec<Captures<'_>> = LINK_RE.captures_iter(rest).collect();
    let items = links.iter().filter_map(|link| {
        let url = link.name("url")?.as_str();
        Item::parse(url).map(|item| (url, item))
    });
    let items: Vec<_> = items.collect();
    let comment = items.iter().find(|(url, _)| url.contains('#'));
    let (url, item) = comment.or(items.last())?;

    // The name of a check can look like an action.
    let first = links
        .first()
        .filter(|link| link.get(0).is_some_and(|it| it.start() == 0));
    if first.is_some_and(|link| !ACTIONS.contains(&&link["words"])) {
        return None;
    }

    // The sentence with its links replaced by plain text.
    let mut plain = String::new();
    let mut last = 0;
    for link in &links {
        let whole = link.get(0)?;
        plain.push_str(&rest[last..whole.start()].replace('`', ""));
        plain.push_str(&named(&link["words"], &link["url"], topic));
        last = whole.end();
    }
    let tail = rest[last..].replace('`', "");
    let tail = tail.strip_suffix(['.', ':']).unwrap_or(&tail);
    if plain.contains("](") || tail.contains("](") {
        return None;
    }
    let verb = ACTION_RE.captures(&plain)?;
    let verb = verb.name("verb")?.as_str();

    let subject = || {
        let [link] = &links[..] else { return None };
        let (action, _) = plain.split_once(&named(&link["words"], &link["url"], topic))?;
        let action = action.trim_end();
        let is_plain = action == verb || action == "closed without merge";
        let has_branches = tail.starts_with(" from ") && tail.contains(" to ");
        let is_known = tail.is_empty() || has_branches || tail.starts_with(" (");
        let words = plain[action.len()..].trim_start();
        let (kind, name) = words.split_once(" #")?;
        let kind = match kind {
            "PR" => "Pull request",
            "issue" => "Issue",
            "discussion" => "Discussion",
            _ => return None,
        };
        (is_plain && is_known).then(|| format!("{kind} {action}: #{name}"))
    };
    let review = |state: &str| {
        let name = plain.strip_prefix("submitted PR review for ")?;
        tail.is_empty().then(|| format!("{state}: {name}"))
    };
    let is_subject = subject();
    let special = match emoji {
        // Only the emoji tells the result of the review.
        Some("thumbs_up") => Some(review("Pull request approved")?),
        Some("repeat") => Some(review("Changes requested")?),
        // These emoji repeat what the sentence says.
        None | Some("check" | "cross_mark" | "memo" | "speech_balloon") => is_subject.clone(),
        Some(_) => return None,
    };
    let (words, note) = match special {
        Some(title) => (title, Some(capitalized(tail.trim()))),
        None => {
            // A release usually has the same name as its tag.
            let is_said = tail
                .strip_prefix(" for tag ")
                .is_some_and(|tag| plain.ends_with(&format!(" {tag}")));
            let tail = if is_said { "" } else { tail };
            let words = plain.strip_prefix("has ").unwrap_or(&plain);
            (capitalized(&format!("{words}{tail}")), None)
        }
    };
    Some(Card {
        person: person.to_owned(),
        title: format!("[{}] {words}", item.repository),
        url: Some((*url).to_owned()),
        event: match verb {
            _ if is_subject.is_none() => Event::Other,
            "opened" | "reopened" => Event::Opened,
            "closed" => Event::Closed,
            "merged" => Event::Merged,
            _ => Event::Other,
        },
        note: note.filter(|it| !it.is_empty()),
        body: quote.map(excerpt).filter(|it| !it.is_empty()),
    })
}

/// A page in a repository, such as an issue or a commit.
struct Item<'a> {
    /// With the owner, as in `tidepool/gauge`.
    repository: &'a str,
    /// The number of the issue, pull request or discussion.
    number: Option<&'a str>,
}

impl<'a> Item<'a> {
    fn parse(url: &'a str) -> Option<Self> {
        let (_, address) = url.split_once("://")?;
        let address = address.split(['?', '#']).next()?;
        let (_, path) = address.split_once('/')?;
        let mut parts = path.split('/');
        let (owner, name) = (parts.next()?, parts.next()?);
        let kind = parts.next().filter(|it| !it.is_empty())?;
        let number = parts.next().filter(|number| {
            let is_numbered = ["pull", "issues", "discussions"].contains(&kind);
            is_numbered && !number.is_empty() && number.chars().all(|it| it.is_ascii_digit())
        });
        Some(Self {
            repository: &path[..owner.len() + 1 + name.len()],
            number,
        })
    }
}

/// The text of a link to an issue, a pull request or a discussion, with its
/// number and title. The title is usually only in the topic. If an
/// administrator set a different topic, the message has it.
fn named(words: &str, url: &str, topic: &str) -> String {
    const KINDS: [&str; 5] = [
        "PR",
        "PR review",
        "PR review comment",
        "issue",
        "discussion",
    ];

    let words = match words.strip_prefix("Issue ") {
        Some(rest) => format!("issue {rest}"),
        None => words.to_owned(),
    };
    let kind = words.split(" #").next().unwrap_or_default();
    let kind = kind.trim_end_matches(" for").trim_end_matches(" on");
    let number = Item::parse(url).and_then(|item| item.number);
    let Some(number) = number.filter(|_| KINDS.contains(&kind)) else {
        return words;
    };
    let words = match words.contains(" #") {
        true => words,
        false if words == "PR review comment" => format!("{words} on #{number}"),
        false if words == "PR review" => format!("{words} for #{number}"),
        false => format!("{words} #{number}"),
    };
    if !words.ends_with(&format!(" #{number}")) {
        return words;
    }
    let title = ["PR", "issue", "discussion"].iter().find_map(|kind| {
        let (_, title) = topic.split_once(&format!("{kind} #{number}"))?;
        title.strip_prefix(": ").or(title.strip_prefix(' '))
    });
    match title.map(str::trim).filter(|title| !title.is_empty()) {
        Some(title) => format!("{words} {title}"),
        None => words,
    }
}

/// The text in a quote block that takes up all of `block`. Zulip cuts messages
/// that are too long, and the end of the block is then missing.
fn quote(block: &str) -> Option<&str> {
    const CUT: &str = "[message truncated]";

    let (first, inside) = block.split_once('\n')?;
    let marks = first.trim_end_matches("quote").trim_end();
    let is_fence = marks.len() >= 3 && marks.chars().all(|it| it == '`');
    if !is_fence || first.len() == marks.len() {
        return None;
    }
    let inside = match inside.strip_suffix(marks) {
        Some(inside) if inside.is_empty() || inside.ends_with('\n') => inside,
        _ if inside.ends_with(CUT) => inside,
        _ => return None,
    };
    // The block must not end earlier, as the text below that would not be
    // quoted.
    let is_whole = !inside.lines().any(|line| line.trim() == marks);
    is_whole.then(|| inside.trim_matches('\n'))
}

/// The start of a quoted text. The title of the card links to the full text.
fn excerpt(text: &str) -> String {
    /// How many lines a card shows, and roughly how many characters fit in a
    /// line.
    const LINES: usize = 10;
    const WIDTH: usize = 68;
    /// HTML comments with instructions from issue templates. GitHub does not
    /// show them.
    static COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)<!--.*?-->\n?"));

    let text = COMMENT_RE.replace_all(text, "");
    let mut left = LINES;
    let mut kept: Vec<Cow<'_, str>> = Vec::new();
    let mut open: Option<&str> = None;
    for line in text.trim().lines() {
        let length = line.chars().count();
        // An empty line is only the gap between paragraphs, so it does not
        // count.
        let height = length.div_ceil(WIDTH);
        if left == 0 || height > left {
            if left > 0 && open.is_none() {
                kept.push(shortened(line, left * WIDTH).into());
            } else {
                kept.extend(open.map(Cow::from));
                kept.push("…".into());
            }
            break;
        }
        left -= height;
        match (open, super::fence(line)) {
            (Some(marks), _) if line.trim() == marks => open = None,
            (None, Some((marks, _))) => open = Some(marks),
            _ => {}
        }
        kept.push(line.into());
    }
    kept.join("\n")
}

/// The part of a line that fits in this many characters. It never cuts a word,
/// a link or code in half.
fn shortened(line: &str, most: usize) -> String {
    let end = line.char_indices().nth(most).map_or(line.len(), |it| it.0);
    let mut kept = &line[..end];
    kept = kept.rfind(' ').map_or(kept, |end| &kept[..end]);
    let is_open = |kept: &str| kept.rfind('[') > kept.rfind(')');
    if is_open(kept) {
        kept = &kept[..kept.rfind('[').unwrap_or(kept.len())];
    }
    if kept.matches('`').count() % 2 == 1 {
        kept = &kept[..kept.rfind('`').unwrap_or(kept.len())];
    }
    format!("{} …", kept.trim_end())
}

/// The first line of a commit message as Markdown. Special characters are
/// escaped outside of code, or `Vec<T>` would lose its `<T>` as HTML.
fn literal(words: &str) -> String {
    let parts: Vec<&str> = words.split('`').collect();
    let last = parts.len() - 1;
    let parts = parts.iter().enumerate().map(|(index, part)| {
        let is_code = index % 2 == 1 && index < last;
        if is_code {
            (*part).to_owned()
        } else {
            part.replace('<', r"\<")
        }
    });
    parts.collect::<Vec<_>>().join("`")
}

fn capitalized(words: &str) -> String {
    let mut characters = words.chars();
    let first = characters.next().map(|it| it.to_ascii_uppercase());
    first.into_iter().chain(characters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    const GAUGE: &str = "https://github.com/tidepool/gauge";

    /// Parse a message of the integration. `](@` in a link stands for the
    /// address of the repository.
    fn read(content: &str, topic: &str) -> Option<Card> {
        let content = content.replace("](@", &format!("]({GAUGE}"));
        let mut message = fixture::message(1, 1, topic, fixture::NOW, &content);
        message.client = CLIENT.into();
        parse(&message)
    }

    fn card(content: &str) -> Card {
        read(content, "notifications").unwrap_or_else(|| panic!("no card for {content}"))
    }

    #[test]
    fn a_push_lists_its_commits() {
        let read = card(
            "ada [pushed](@/compare/1...2) 2 commits to branch release/0.3. Commits by ada (1) and Bo Lind (1).\n\n\
             * Return a Vec<T> from `Vec<U>` (again) ([0d1a26e67d8](@/commit/0d1a26e67d8f))\n\
             * Tides ([9a8749ea8fe](@/commit/9a8749ea8fe7))",
        );
        assert_eq!(read.person, "ada");
        assert_eq!(read.title, "[gauge:release/0.3] 2 new commits");
        assert_eq!(read.url, Some(format!("{GAUGE}/compare/1...2")));
        assert_eq!(read.event, Event::Pushed);
        assert_eq!(
            read.note.as_deref(),
            Some("Commits by ada (1) and Bo Lind (1)")
        );
        assert_eq!(
            read.body.unwrap(),
            format!(
                "[`0d1a26e`]({GAUGE}/commit/0d1a26e67d8f) Return a Vec\\<T> from `Vec<U>` (again)\n\
                 [`9a8749e`]({GAUGE}/commit/9a8749ea8fe7) Tides"
            )
        );
    }

    #[test]
    fn a_long_push_ends_in_a_link_to_the_comparison() {
        let row = "* Tides ([9a8749ea8fe](@/commit/9a8749ea8fe7))\n";
        for (total, rows, end) in [
            (50, 20, "[and 30 more commit(s)]"),
            (12, 12, ""),
            (11, 11, ""),
        ] {
            let read = card(&format!(
                "ada [force pushed](@/compare/1...2) {total} commits to branch main of [tidepool/gauge](@).\n\n{}{end}",
                row.repeat(rows)
            ));
            assert_eq!(
                read.title,
                format!("[tidepool/gauge:main] {total} commits force pushed")
            );
            let body = read.body.unwrap();
            assert_eq!(body.lines().count(), 11);
            let commits = if total == 11 { "commit" } else { "commits" };
            let last = format!("[and {} more {commits}]({GAUGE}/compare/1...2)", total - 10);
            assert_eq!(body.lines().last(), Some(&*last));
        }
    }

    #[test]
    fn issues_and_pull_requests_have_their_state_in_the_title() {
        for (content, title, event, note) in [
            (
                "ada opened [PR #1 [WIP] Read `Vec<T>`](@/pull/1) from `ada:changes` to `tidepool:main` (assigned to bo).",
                "Pull request opened: #1 [WIP] Read `Vec<T>`",
                Event::Opened,
                Some("From ada:changes to tidepool:main (assigned to bo)"),
            ),
            (
                ":cross_mark: ada closed without merge [PR #1 Tides](@/pull/1).",
                "Pull request closed without merge: #1 Tides",
                Event::Closed,
                None,
            ),
            (
                "dependabot[bot] merged [PR #1 Does it work?](@/pull/1)",
                "Pull request merged: #1 Does it work?",
                Event::Merged,
                None,
            ),
            (
                "ada closed [issue #2 Leaks](@/issues/2).",
                "Issue closed: #2 Leaks",
                Event::Closed,
                None,
            ),
            (
                "ada reopened [issue #2](@/issues/2).",
                "Issue reopened: #2",
                Event::Opened,
                None,
            ),
        ] {
            let read = card(content);
            assert_eq!(read.title, format!("[tidepool/gauge] {title}"));
            assert_eq!((read.event, read.note.as_deref()), (event, note));
        }
    }

    #[test]
    fn every_other_event_keeps_its_sentence() {
        for (content, title, path) in [
            (
                "ada [commented](@/issues/2#issuecomment-9) on [issue #2 Leaks](@/issues/2).",
                "Commented on issue #2 Leaks",
                "/issues/2#issuecomment-9",
            ),
            (
                "ada edited a [comment](@/pull/1#issuecomment-9) on [PR #1](@/pull/1).",
                "Edited a comment on PR #1",
                "/pull/1#issuecomment-9",
            ),
            (
                "ada [commented](@/commit/9049f1265b7d#commitcomment-1) on [9049f1265b7](@/commit/9049f1265b7d).",
                "Commented on 9049f1265b7",
                "/commit/9049f1265b7d#commitcomment-1",
            ),
            (
                "[ada](https://github.com/ada) added the good first issue label to [Issue #2 Leaks](@/issues/2).",
                "Added the good first issue label to issue #2 Leaks",
                "/issues/2",
            ),
            (
                "ada requested [bo](https://github.com/bo) for a review on [PR #1](@/pull/1).",
                "Requested bo for a review on PR #1",
                "/pull/1",
            ),
            (
                "ada assigned dependabot[bot] to [PR #1](@/pull/1).",
                "Assigned dependabot[bot] to PR #1",
                "/pull/1",
            ),
            (
                "ada linked [PR #1](@/pull/1) to the milestone `spring`.",
                "Linked PR #1 to the milestone spring",
                "/pull/1",
            ),
            (
                "ada removed [PR #1 Tides](@/pull/1) from the merge queue.",
                "Removed PR #1 Tides from the merge queue",
                "/pull/1",
            ),
            (
                "ada has marked [PR #1](@/pull/1) as ready for review.",
                "Marked PR #1 as ready for review",
                "/pull/1",
            ),
            (
                ":thumbs_up: ada submitted [PR review for #1 Tides](@/pull/1#pullrequestreview-5).",
                "Pull request approved: #1 Tides",
                "/pull/1#pullrequestreview-5",
            ),
            (
                ":repeat: ada submitted [PR review](@/pull/1#pullrequestreview-5).",
                "Changes requested: #1",
                "/pull/1#pullrequestreview-5",
            ),
            (
                ":speech_balloon: ada created [PR review comment](@/pull/1#discussion_r5).",
                "Created PR review comment on #1",
                "/pull/1#discussion_r5",
            ),
            (
                "ada published release [0.3](@/releases/tag/0.3) for tag 0.3.",
                "Published release 0.3",
                "/releases/tag/0.3",
            ),
            (
                "ada published release [Quiet nights](@/releases/tag/0.3) for tag 0.3.",
                "Published release Quiet nights for tag 0.3",
                "/releases/tag/0.3",
            ),
            (
                "ada [deleted](@/compare/2e8cf535fb38...000000000000) the branch sleep.",
                "Deleted the branch sleep",
                "/compare/2e8cf535fb38...000000000000",
            ),
        ] {
            let read = card(content);
            assert_eq!(read.title, format!("[tidepool/gauge] {title}"));
            assert_eq!(read.url, Some(format!("{GAUGE}{path}")));
            assert_eq!(read.event, Event::Other, "{content}");
        }
        let tag = card("@_**Ada Novak|7** created tag v1.2.");
        assert_eq!(tag.person, "@_**Ada Novak|7**");
        assert_eq!((&*tag.title, tag.url), ("Created tag v1.2", None));
    }

    #[test]
    fn a_title_that_only_the_topic_has_is_taken_from_there() {
        let title = |content: &str, topic: &str| read(content, topic).unwrap().title;
        let opened = "ada opened [PR #4](@/pull/4).";
        for (topic, expected) in [
            (
                "gauge / PR #4 Sleep",
                "[tidepool/gauge] Pull request opened: #4 Sleep",
            ),
            (
                "gauge / PR #44 Sleep",
                "[tidepool/gauge] Pull request opened: #4",
            ),
            ("notifications", "[tidepool/gauge] Pull request opened: #4"),
        ] {
            assert_eq!(title(opened, topic), expected);
        }
        let review = "ada submitted [PR review](@/pull/4#pullrequestreview-1).";
        assert_eq!(
            title(review, "gauge / PR #4 Sleep"),
            "[tidepool/gauge] Submitted PR review for #4 Sleep"
        );
    }

    #[test]
    fn a_long_quote_is_cut_between_words_and_outside_of_blocks() {
        let body = |words: &str| {
            let content = format!("ada opened [PR #1](@/pull/1):\n\n```` quote\n{words}\n````");
            card(&content).body
        };
        assert_eq!(
            body("Short\n\n```rust\nlet a;\n```")
                .unwrap()
                .lines()
                .count(),
            5
        );
        assert_eq!(
            body("<!-- What\nis it? -->\nTides").as_deref(),
            Some("Tides")
        );
        assert_eq!(body("<!-- What is it? -->"), None);
        let code = body(&format!("```\n{}```", "let a;\n".repeat(30))).unwrap();
        assert!(code.ends_with("let a;\n```\n…"), "{code}");
        assert_eq!(code.lines().count(), 12);
        let words = body(&"tide ".repeat(400)).unwrap();
        assert!(words.ends_with("tide …") && words.chars().count() <= 682);
        let link = body(&format!(
            "{}[a long link](https://a.example)",
            "a ".repeat(338)
        ));
        assert!(link.unwrap().ends_with("a …"));
        // Zulip leaves out the end of a message that is too long.
        let cut = "ada opened [PR #1](@/pull/1):\n\n``` quote\nTides\n[message truncated]";
        assert_eq!(card(cut).body.unwrap(), "Tides\n[message truncated]");
    }

    #[test]
    fn text_that_does_not_match_entirely_gets_no_card() {
        for content in [
            "GitHub webhook has been successfully configured by ada.",
            "[ada](https://github.com/ada) starred the repository [tidepool/gauge](@).",
            "ada forked [gauge](@).",
            "ada created new deployment.",
            ":check: Deployment changed status to success.",
            ":warning: Check [fixed](@/actions/runs/2) completed (failure). ([e9a540c97cd](@/commit/e9a540c97cd4))",
            "Check [fixed](@/actions/runs/2) completed (failure). ([e9a540c97cd](@/commit/e9a540c97cd4))",
            "[9049f1265b7](@/commit/9049f1265b7d) changed its status to success.",
            "[Issue #4 Leaks](@/issues/4) was transferred from [tidepool/buoy#4](https://github.com/tidepool/buoy/issues/4).",
            "The repository [tidepool/gauge](@) was added to team tides.",
            "ada:\n* created [Home](@/wiki/Home)",
            "GitHub Pages build, triggered by ada, has finished building.",
            "ada deleted discussion #3.",
            ":tada: ada merged [PR #1](@/pull/1).",
            // Text that the templates don't produce.
            "ada opened [PR #1](@/pull/1).\nAnd more",
            "ada opened [PR #1](@/pull/1):\n\n``` quote\nOne\n```\nAnd more",
            "ada opened [PR #1](@/pull/1):\n\n```\nOne\n```",
            "ada [pushed](@/compare/1...2) 1 commit to branch main.\n\n* Tides",
            "ada [pushed](@/compare/1...2) 1 commit to branch main.\n\n* Tides ([9a8749ea8fe](@/commit/9a87))\n\nAnd more",
            "ada opened [PR #1 a](b](@/pull/1).",
            "",
        ] {
            assert_eq!(read(content, "gauge"), None, "{content}");
        }
    }

    #[test]
    fn a_person_who_writes_the_same_words_gets_no_card() {
        let words = format!("ada closed [issue #2]({GAUGE}/issues/2).");
        let mut message = fixture::message(1, 1, "gauge", fixture::NOW, &words);
        for client in ["", "website", "ZulipGitLabWebhook"] {
            message.client = client.into();
            assert_eq!(parse(&message), None);
        }
        message.client = CLIENT.into();
        assert!(is_card(&message));
    }
}
