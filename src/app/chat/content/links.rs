//! The web links in the Markdown of a message, and whether they can have a
//! preview. A link in angle brackets has none: `<https://a.example>`, or
//! `[a](<https://a.example>)`.

use std::ops::Range;

use canard_client::address::{self, Url};

use super::fence;

/// A link to another site. A message lists each address once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub url: Url,
    pub preview: Preview,
}

impl Link {
    /// Whether the author turned off the preview.
    pub fn is_refused(&self) -> bool {
        self.preview == Preview::Refused
    }

    /// Whether it links to this address.
    pub fn is_to(&self, address: &str) -> bool {
        Url::parse(address).is_ok_and(|url| url == self.url)
    }

    /// Whether it links to a web page, which can have a title and description.
    /// A link to a picture does not.
    pub fn is_page(&self) -> bool {
        const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "svg"];

        let kind = self.url.path().rsplit_once('.').map(|(_, kind)| kind);
        let is_picture =
            kind.is_some_and(|kind| PICTURES.iter().any(|it| it.eq_ignore_ascii_case(kind)));
        self.preview == Preview::Wanted && !is_picture
    }
}

/// Whether a link can have a preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Preview {
    /// The author turned it off.
    Refused,
    /// The link is in a spoiler, so Canard does not load a preview. The server
    /// can still send one.
    Hidden,
    Wanted,
}

/// A link at its position in the text.
struct Written {
    /// The position of the address, without brackets or the text of the link.
    range: Range<usize>,
    preview: Preview,
}

/// The links of a message from `server` to other sites, except those in code
/// and in quotes. An address that appears twice can have a preview if one of
/// its links can.
pub fn parse(content: &str, server: &str) -> Vec<Link> {
    let mut links: Vec<Link> = Vec::new();
    for Written { range, preview } in elsewhere(content, server) {
        let Ok(url) = Url::parse(&content[range]) else {
            continue;
        };
        match links.iter_mut().find(|link| link.url == url) {
            Some(link) => link.preview = link.preview.max(preview),
            None => links.push(Link { url, preview }),
        }
    }
    links
}

/// Turn off the previews of a message: put every link to another site in angle
/// brackets, and leave the rest as it is.
pub fn refuse(content: &str, server: &str) -> String {
    let mut written = String::with_capacity(content.len());
    let mut last = 0;
    for link in elsewhere(content, server) {
        if link.preview == Preview::Refused {
            continue;
        }
        let Range { start, end } = link.range;
        written.push_str(&content[last..start]);
        written.push('<');
        written.push_str(&content[start..end]);
        written.push('>');
        last = end;
    }
    written.push_str(&content[last..]);
    written
}

/// The web address at the start of `text`. Punctuation at its end belongs to
/// the sentence, and so does a closing bracket that has no opening one in the
/// address.
pub fn address(text: &str) -> &str {
    let end = text.find(|it: char| it.is_whitespace() || "<>`\"".contains(it));
    let mut address = &text[..end.unwrap_or(text.len())];
    while let Some(last) = address.chars().next_back() {
        let is_closing = |open| address.matches(last).count() > address.matches(open).count();
        let is_after = match last {
            ')' => is_closing('('),
            ']' => is_closing('['),
            _ => ".,;:!?'*_~".contains(last),
        };
        if !is_after {
            break;
        }
        address = &address[..address.len() - last.len_utf8()];
    }
    address
}

fn elsewhere(content: &str, server: &str) -> Vec<Written> {
    let home = address::resolve(server, "/");
    let home = home.as_ref().and_then(Url::host_str);
    let mut links = Vec::new();
    find(content, 0, Preview::Wanted, &mut links);
    links.retain(|link| {
        let url = Url::parse(&content[link.range.clone()]);
        url.is_ok_and(|url| url.has_host() && url.host_str() != home)
    });
    links
}

/// Find the links in `text`, which starts at `offset` in the message.
fn find(text: &str, offset: usize, preview: Preview, links: &mut Vec<Written>) {
    // Code and links can continue on the next line, but not in the next
    // paragraph.
    let mut paragraph = 0..0;
    let mut lines = text.split_inclusive('\n');
    let mut at = 0;
    while let Some(line) = lines.next() {
        let start = at;
        at += line.len();
        let opening = fence(line);
        let is_quoted = line.trim_start().starts_with('>');
        if opening.is_none() && !is_quoted && !line.trim().is_empty() {
            paragraph.end = at;
            continue;
        }
        scan(
            &text[paragraph.clone()],
            offset + paragraph.start,
            preview,
            links,
        );
        if let Some((marks, language)) = opening {
            let inside = at;
            let mut end = at;
            for line in lines.by_ref() {
                at += line.len();
                if line.trim() == marks {
                    break;
                }
                end = at;
            }
            if language
                .strip_prefix("spoiler")
                .is_some_and(|title| title.is_empty() || title.starts_with(' '))
            {
                let title = start..inside;
                scan(&text[title.clone()], offset + title.start, preview, links);
                find(&text[inside..end], offset + inside, Preview::Hidden, links);
            }
        }
        paragraph = at..at;
    }
    scan(
        &text[paragraph.clone()],
        offset + paragraph.start,
        preview,
        links,
    );
}

/// Find the links in a paragraph.
fn scan(text: &str, offset: usize, preview: Preview, links: &mut Vec<Written>) {
    let mut at = 0;
    while let Some(next) = text[at..].find(['`', '\\', '[', '<', 'h']) {
        at += next;
        let rest = &text[at..];
        let mut push = |range: Range<usize>, preview| {
            let range = offset + at + range.start..offset + at + range.end;
            if is_web(&text[range.start - offset..range.end - offset]) {
                links.push(Written { range, preview });
            }
        };
        at += match rest.as_bytes()[0] {
            b'`' => code(rest),
            b'\\' if rest[1..].starts_with('`') => 2,
            b'[' => match named(rest) {
                Some((range, is_bracketed, length)) => {
                    push(
                        range,
                        if is_bracketed {
                            Preview::Refused
                        } else {
                            preview
                        },
                    );
                    length
                }
                None => 1,
            },
            b'<' if is_web(&rest[1..]) => {
                let end = rest.find(|it: char| it == '>' || it.is_whitespace());
                match end.filter(|end| rest[*end..].starts_with('>')) {
                    Some(end) => {
                        push(1..end, Preview::Refused);
                        end + 1
                    }
                    None => 1,
                }
            }
            b'h' if is_web(rest) => {
                let length = address(rest).len();
                push(0..length, preview);
                length
            }
            _ => 1,
        };
    }
}

fn is_web(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://")
}

/// The length of the code at the start of `text`, or of the backticks alone if
/// they are not closed.
fn code(text: &str) -> usize {
    let marks = text.len() - text.trim_start_matches('`').len();
    let mut at = marks;
    while let Some(next) = text[at..].find('`') {
        at += next;
        let length = text[at..].len() - text[at..].trim_start_matches('`').len();
        at += length;
        if length == marks {
            return at;
        }
    }
    marks
}

/// Parse a link such as `[text](address "title")`. Returns the range of its
/// address, whether that is in angle brackets, and the length of the link.
fn named(text: &str) -> Option<(Range<usize>, bool, usize)> {
    let close = closing(text, '[', ']')?;
    let inside = text[close + 1..].strip_prefix('(')?;
    let rest = inside.trim_start();
    let start = text.len() - rest.len();
    let (range, is_bracketed, after) = if let Some(rest) = rest.strip_prefix('<') {
        let end = rest.find(['>', '\n'])?;
        let after = rest[end..].strip_prefix('>')?;
        (start + 1..start + 1 + end, true, after)
    } else {
        let mut depth = 0;
        let end = rest.find(|it: char| {
            match it {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            depth < 0 || it.is_whitespace()
        })?;
        (start..start + end, false, &rest[end..])
    };
    let mut after = after.trim_start();
    if let Some(quote) = after.chars().next().filter(|it| "\"'".contains(*it)) {
        after = after[1..].split_once(quote)?.1.trim_start();
    }
    let after = after.strip_prefix(')')?;
    Some((range, is_bracketed, text.len() - after.len()))
}

/// The position of the bracket that closes the one at the start of `text`.
fn closing(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    let mut characters = text.char_indices();
    let end = characters.find(|(_, it)| {
        if *it == open {
            depth += 1;
        } else if *it == close {
            depth -= 1;
        }
        depth == 0
    });
    end.map(|(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "https://harbor.example";

    fn found(content: &str) -> Vec<(String, Preview)> {
        let links = parse(content, SERVER).into_iter();
        links.map(|it| (it.url.to_string(), it.preview)).collect()
    }

    #[test]
    fn angle_brackets_refuse_a_preview() {
        use Preview::{Refused, Wanted};
        for (content, preview) in [
            ("https://a.example/b", Wanted),
            ("(https://a.example/b)", Wanted),
            ("[a](https://a.example/b)", Wanted),
            ("[a](https://a.example/b \"A\")", Wanted),
            ("[https://c.example](https://a.example/b)", Wanted),
            ("<https://a.example/b>", Refused),
            ("(<https://a.example/b>)", Refused),
            ("[a](<https://a.example/b>)", Refused),
            ("[a](<https://a.example/b> 'A')", Refused),
            ("<https://a.example/b> or https://a.example/b", Wanted),
        ] {
            let expected = ("https://a.example/b".to_owned(), preview);
            assert_eq!(found(content), [expected], "{content}");
        }
    }

    #[test]
    fn links_in_code_and_quotes_and_to_the_server_have_no_preview() {
        for content in [
            "`https://a.example`",
            "``a ` https://a.example``",
            "`a\nhttps://a.example`",
            "```\nhttps://a.example\n\nhttps://b.example\n```",
            "~~~rust\nhttps://a.example\n~~~",
            "```\nhttps://a.example",
            "> https://a.example",
            "```quote\nhttps://a.example\n```\nYes",
            "https://harbor.example/#narrow/channel/7",
            "[a.pdf](/user_uploads/2/a.pdf)",
            "[a](https://harbor.example/user_uploads/2/a.png)",
            "[a](mailto:a@b.example)",
            "https://",
        ] {
            assert_eq!(found(content), [], "{content}");
        }
    }

    #[test]
    fn a_link_beside_code_is_none_of_it() {
        for content in [
            "`a` https://a.example/",
            "it's a ` and https://a.example/",
            "`a\n\nhttps://a.example/ `",
            "\\`https://a.example/`",
            "```\ncode\n```\nhttps://a.example/",
        ] {
            let expected = ("https://a.example/".to_owned(), Preview::Wanted);
            assert_eq!(found(content), [expected], "{content}");
        }
    }

    #[test]
    fn a_spoiler_keeps_its_links_to_itself() {
        let content = "```spoiler https://a.example/\nhttps://b.example/\n```";
        let expected = [
            ("https://a.example/".to_owned(), Preview::Wanted),
            ("https://b.example/".to_owned(), Preview::Hidden),
        ];
        assert_eq!(found(content), expected);
    }

    #[test]
    fn an_address_ends_before_the_punctuation_around_it() {
        for (text, expected) in [
            ("https://a.example.", "https://a.example"),
            ("https://a.example/b?c=1, or", "https://a.example/b?c=1"),
            ("https://a.example/b_(c)", "https://a.example/b_(c)"),
            ("https://a.example/b_(c)).", "https://a.example/b_(c)"),
            ("https://a.example/b_(c) (d)", "https://a.example/b_(c)"),
            ("https://a.example/b)", "https://a.example/b"),
            ("https://a.example]", "https://a.example"),
            ("https://a.example/?b[]", "https://a.example/?b[]"),
            ("https://a.example**", "https://a.example"),
            ("https://a.example/\"", "https://a.example/"),
            ("https://a.example/ü!", "https://a.example/ü"),
        ] {
            assert_eq!(address(text), expected, "{text}");
        }
    }

    #[test]
    fn refusing_previews_only_adds_the_brackets() {
        for (content, refused) in [
            ("https://a.example", "<https://a.example>"),
            (
                "See (https://a.example/b_(c)), or https://b.example.",
                "See (<https://a.example/b_(c)>), or <https://b.example>.",
            ),
            (
                "[a](https://a.example/b_(c) \"A\") **https://b.example**",
                "[a](<https://a.example/b_(c)> \"A\") **<https://b.example>**",
            ),
            (
                "![a](https://a.example/a.png)",
                "![a](<https://a.example/a.png>)",
            ),
            (
                "<https://a.example> [b](<https://b.example>)\r\n\r\n  https://c.example  \n",
                "<https://a.example> [b](<https://b.example>)\r\n\r\n  <https://c.example>  \n",
            ),
            (
                "`https://a.example`\n```\nhttps://b.example\n```\n> https://c.example\nhttps://d.example",
                "`https://a.example`\n```\nhttps://b.example\n```\n> https://c.example\n<https://d.example>",
            ),
            (
                "```spoiler Oh\nhttps://a.example\n```",
                "```spoiler Oh\n<https://a.example>\n```",
            ),
            (
                "[a](/user_uploads/2/a.png) https://harbor.example/x",
                "[a](/user_uploads/2/a.png) https://harbor.example/x",
            ),
            ("[a [b](https://a.example", "[a [b](<https://a.example>"),
        ] {
            assert_eq!(refuse(content, SERVER), refused);
            assert_eq!(refuse(refused, SERVER), refused);
            let left = parse(refused, SERVER);
            assert!(left.iter().all(|it| it.preview == Preview::Refused));
        }
    }

    #[test]
    fn strange_text_is_no_trouble() {
        for content in [
            "[",
            "[]",
            "[](",
            "[](<",
            "[](<>)",
            "<",
            "<https://",
            "`",
            "\\",
            "h",
            "[é](ü",
            "[a](é)",
            "```",
            "```spoiler",
            ">",
        ] {
            assert_eq!(refuse(content, SERVER), content);
        }
    }
}
