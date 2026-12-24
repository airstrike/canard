//! Zulip's Markdown as HTML, near enough to the real thing to develop with.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::{Emoji, Organization};

/// Render a message.
pub fn html(content: &str, organization: &Organization) -> String {
    let mut out = String::new();
    let mut plain = String::new();
    let mut lines = content.lines();
    while let Some(line) = lines.next() {
        let ticks = line.len() - line.trim_start_matches('`').len();
        if ticks < 3 {
            plain.push_str(&linked(line));
            plain.push('\n');
            continue;
        }
        let fence = &line[..ticks];
        let info = line[ticks..].trim();
        let inner: Vec<_> = lines
            .by_ref()
            .take_while(|inner| inner.trim_end() != fence)
            .collect();
        let inner = inner.join("\n");
        if info == "quote" {
            flush(&mut plain, &mut out, organization);
            out.push_str("<blockquote>\n");
            out.push_str(&html(&inner, organization));
            out.push_str("\n</blockquote>\n");
        } else if let Some(header) = info.strip_prefix("spoiler") {
            flush(&mut plain, &mut out, organization);
            out.push_str("<div class=\"spoiler-block\"><div class=\"spoiler-header\">\n");
            out.push_str(&html(header.trim(), organization));
            out.push_str("\n</div><div class=\"spoiler-content\" aria-hidden=\"true\">\n");
            out.push_str(&html(&inner, organization));
            out.push_str("\n</div></div>\n");
        } else {
            plain.push_str(&format!("{line}\n{inner}\n{fence}\n"));
        }
    }
    flush(&mut plain, &mut out, organization);
    out.trim_end().to_string()
}

/// Turn the plain addresses in a line into links, as Zulip does.
fn linked(line: &str) -> String {
    let words = line.split(' ').map(|word| {
        if word.starts_with("https://") {
            format!("<{word}>")
        } else {
            word.to_string()
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

fn flush(plain: &mut String, out: &mut String, organization: &Organization) {
    if plain.trim().is_empty() {
        plain.clear();
        return;
    }
    let mut previews = String::new();
    let mut in_code = false;
    let events = Parser::new_ext(
        plain,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .map(|event| {
        match &event {
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Start(Tag::Link { dest_url, .. }) => {
                previews.push_str(&preview(dest_url));
            }
            _ => {}
        }
        match event {
            Event::Text(text) if !in_code && text.contains(':') => {
                Event::InlineHtml(emoji(&escape(&text)).into())
            }
            Event::SoftBreak => Event::HardBreak,
            // Zulip shows HTML as plain text.
            Event::Html(text) | Event::InlineHtml(text) => Event::Text(text),
            event => event,
        }
    })
    .collect::<Vec<_>>();
    let mut rendered = String::new();
    pulldown_cmark::html::push_html(&mut rendered, events.into_iter());
    out.push_str(&names(&rendered, organization));
    out.push_str(&previews);
    plain.clear();
}

/// The preview that Zulip appends for some links: an uploaded image, or the
/// title and description of a page.
fn preview(url: &str) -> String {
    if url.starts_with("/user_uploads/") && url.ends_with(".png") {
        return format!(
            "<div class=\"message_inline_image\"><a href=\"{url}\"><img src=\"{url}\"></a></div>\n"
        );
    }
    if let Some(name) = url.strip_prefix("https://video.example/watch/") {
        let picture = external(name);
        return format!(
            "<div class=\"youtube-video message_inline_image\"><a data-id=\"{name}\" \
             href=\"{url}\"><img src=\"{picture}\"></a></div>\n"
        );
    }
    let (title, description, picture) = match url {
        "https://example.com/harbour-almanac" => (
            "The Harbour Almanac",
            "A century of tide tables, retyped by volunteers.",
            "harbour.png",
        ),
        "https://example.com/tide-clock" => (
            "tide-clock: a clock with one hand",
            "Laser cut files &amp; firmware for a clock that shows the tide instead of the time.",
            "clock.png",
        ),
        _ => return String::new(),
    };
    let picture = external(picture);
    format!(
        "<div class=\"message_embed\">\
         <a class=\"message_embed_image\" href=\"{url}\" \
         style=\"background-image: url(&quot;{picture}&quot;)\"></a>\
         <div class=\"data-container\"><div class=\"message_embed_title\">\
         <a href=\"{url}\" title=\"{title}\">{title}</a></div>\
         <div class=\"message_embed_description\">{description}</div></div></div>\n"
    )
}

/// The address of the server's copy of a picture from another website.
fn external(name: &str) -> String {
    format!("/external_content/f00d/{name}")
}

/// Replace `:name:` with a span if there is an emoji of that name.
fn emoji(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(':') {
        let after = &rest[start + 1..];
        let found = after
            .find(':')
            .and_then(|end| Emoji::named(&after[..end]).map(|emoji| (emoji, &after[end + 1..])));
        out.push_str(&rest[..start]);
        match found {
            Some((emoji, remaining)) if emoji.custom => {
                out.push_str(&format!(
                    "<img alt=\":{0}:\" class=\"emoji\" \
                     src=\"/user_avatars/2/emoji/images/{1}.png\" title=\"{0}\">",
                    emoji.name, emoji.code
                ));
                rest = remaining;
            }
            Some((emoji, remaining)) => {
                out.push_str(&format!(
                    "<span aria-label=\"{0}\" class=\"emoji emoji-{1}\" role=\"img\" \
                     title=\"{0}\">:{0}:</span>",
                    emoji.name, emoji.code
                ));
                rest = remaining;
            }
            None => {
                out.push(':');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Turn the bold text after `@`, `@_` and `#` into mentions and channel links.
fn names(html: &str, organization: &Organization) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find("<strong>") {
        let (before, tagged) = rest.split_at(start);
        let inner = &tagged["<strong>".len()..];
        let Some(end) = inner.find("</strong>") else {
            break;
        };
        let name = &inner[..end];
        let replaced = if let Some(before) = before.strip_suffix("@_") {
            mention(name, Volume::Silent, organization).map(|html| (before, html))
        } else if let Some(before) = before.strip_suffix('@') {
            mention(name, Volume::Loud, organization).map(|html| (before, html))
        } else if let Some(before) = before.strip_suffix('#') {
            channel(name, organization).map(|html| (before, html))
        } else {
            None
        };
        match replaced {
            Some((before, html)) => {
                out.push_str(before);
                out.push_str(&html);
            }
            None => {
                out.push_str(before);
                out.push_str(&format!("<strong>{name}</strong>"));
            }
        }
        rest = &inner[end + "</strong>".len()..];
    }
    out.push_str(rest);
    out
}

/// Whether a mention notifies the person.
#[derive(Clone, Copy)]
enum Volume {
    Loud,
    Silent,
}

fn mention(name: &str, volume: Volume, organization: &Organization) -> Option<String> {
    let (class, at) = match volume {
        Volume::Loud => ("user-mention", "@"),
        Volume::Silent => ("user-mention silent", ""),
    };
    if ["all", "everyone", "channel", "topic"].contains(&name) {
        return Some(format!(
            "<span class=\"{class} channel-wildcard-mention\" data-user-id=\"*\">{at}{name}</span>"
        ));
    }
    let name = name.split('|').next().unwrap_or(name);
    let person = organization
        .people
        .iter()
        .find(|person| escape(person.name) == name)?;
    Some(format!(
        "<span class=\"{class}\" data-user-id=\"{}\">{at}{name}</span>",
        person.id
    ))
}

fn channel(name: &str, organization: &Organization) -> Option<String> {
    let (name, topic) = match name.split_once("&gt;") {
        Some((name, topic)) => (name, Some(topic)),
        None => (name, None),
    };
    let channel = organization
        .channels
        .iter()
        .find(|channel| channel.name == name)?;
    let id = channel.id;
    Some(match topic {
        Some(topic) => format!(
            "<a class=\"stream-topic\" data-stream-id=\"{id}\" \
             href=\"/#narrow/channel/{id}-{name}/topic/{}\">#{name} &gt; {topic}</a>",
            super::hash_encode(topic)
        ),
        None => format!(
            "<a class=\"stream\" data-stream-id=\"{id}\" \
             href=\"/#narrow/channel/{id}-{name}\">#{name}</a>"
        ),
    })
}

/// Escape text for HTML.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Encode text for the part of a Zulip address after `#`.
pub fn hash_encode(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
        .replace('.', "%2E")
        .replace('%', ".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::Community;

    fn render(content: &str) -> String {
        html(content, &Community::Tidepool.organization("http://fake"))
    }

    #[test]
    fn quotes_and_spoilers_become_blocks() {
        let html = render("```quote\nfirst\n```\n\nsecond");
        assert!(html.starts_with("<blockquote>\n<p>first</p>"), "{html}");
        assert!(html.ends_with("<p>second</p>"), "{html}");
        assert!(render("```spoiler Ending\nThe duck did it\n```").contains("spoiler-content"));
    }

    #[test]
    fn mentions_name_the_person() {
        let html = render("@**Wren Halloway** see #**design**");
        assert!(html.contains("data-user-id=\"8\">@Wren Halloway"), "{html}");
        assert!(html.contains("class=\"stream\""), "{html}");
    }

    #[test]
    fn html_and_code_stay_text() {
        assert!(render("<b>hi</b>").contains("&lt;b&gt;"));
        assert!(render("```rust\nlet a: u8 = 1;\n```").contains("language-rust"));
    }
}
