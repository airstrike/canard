//! Parses redirects by a `<meta>` tag, as in `<meta http-equiv="refresh"
//! content="0; url=/there">`.

use reqwest::Url;

/// Parse the `content` of such a tag the way browsers do. Returns the delay in
/// seconds and the address, which is resolved against `base`. `None` if it
/// isn't valid, or has no address and only reloads the page.
pub fn parse(content: &str, base: &Url) -> Option<(u64, Url)> {
    let space = |it: char| it.is_ascii_whitespace();
    let content = content.trim_start_matches(space);
    let end = content.find(|it: char| !it.is_ascii_digit());
    let (seconds, rest) = content.split_at(end.unwrap_or(content.len()));
    let seconds = match seconds {
        "" if !rest.starts_with('.') => return None,
        "" => 0,
        // There are only digits here, so parsing fails only if the number is
        // too large.
        _ => seconds.parse().unwrap_or(u64::MAX),
    };
    let rest = rest.trim_start_matches(|it: char| it.is_ascii_digit() || it == '.');
    if !rest.starts_with(|it: char| space(it) || ";,".contains(it)) {
        return None;
    }
    let rest = rest.trim_start_matches(space);
    let rest = rest.strip_prefix([';', ',']).unwrap_or(rest);
    let rest = rest.trim_start_matches(space);
    if rest.is_empty() {
        return None;
    }
    let link = match named(rest) {
        Some(link) => unquoted(link),
        // A relative address can start with the letters "url" or "u" too.
        None if rest.starts_with(['u', 'U']) => rest,
        None => unquoted(rest),
    };
    Some((seconds, base.join(link).ok()?))
}

/// The text after `url=`.
fn named(text: &str) -> Option<&str> {
    let (name, rest) = text.split_at_checked(3)?;
    let rest = rest.trim_start_matches(|it: char| it.is_ascii_whitespace());
    let value = rest
        .strip_prefix('=')
        .filter(|_| name.eq_ignore_ascii_case("url"))?;
    Some(value.trim_start_matches(|it: char| it.is_ascii_whitespace()))
}

/// The text inside quotes. The closing quote can be missing.
fn unquoted(text: &str) -> &str {
    let quote = text.chars().next().filter(|it| "\"'".contains(*it));
    quote.map_or(text, |quote| {
        let inside = &text[1..];
        inside.split_once(quote).map_or(inside, |(link, _)| link)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(content: &str) -> Option<(u64, String)> {
        let base = Url::parse("https://a.example/b/c").unwrap();
        parse(content, &base).map(|(seconds, url)| (seconds, url.into()))
    }

    #[test]
    fn an_address_is_read_as_browsers_do() {
        for content in [
            "0; URL='/iced/'",
            "0;url=/iced/",
            "0,url=/iced/",
            "0 url=/iced/",
            "  0  ;  uRl  =  \"/iced/\"  ",
            "0;url='/iced/' and more",
            "0;url='/iced/",
            "0;/iced/",
            "0;'/iced/'",
            "0 /iced/",
            "0.7;url=/iced/",
            ".5;url=/iced/",
            "0;url=https://a.example/iced/",
            "0;url=//a.example/iced/",
            "0;url=../iced/",
            "0;url=/iced/  ",
        ] {
            let there = "https://a.example/iced/".to_owned();
            assert_eq!(read(content), Some((0, there)), "{content}");
        }
        assert_eq!(read("12;url=d").unwrap().0, 12);
        assert_eq!(read("99999999999999999999;url=d").unwrap().0, u64::MAX);
    }

    #[test]
    fn what_only_starts_like_the_name_is_an_address() {
        for (content, path) in [
            ("0;url", "b/url"),
            ("0;up", "b/up"),
            ("0;urls/1", "b/urls/1"),
            ("0;url/a=b", "b/url/a=b"),
            ("0;ürl=d", "b/%C3%BCrl=d"),
        ] {
            let there = format!("https://a.example/{path}");
            assert_eq!(read(content), Some((0, there)), "{content}");
        }
    }

    #[test]
    fn what_leads_nowhere_is_none() {
        for content in [
            "",
            " ",
            "0",
            "5 ",
            "0;",
            "soon",
            "url=/a",
            "-1;url=/a",
            "0x;url=/a",
            "0;url=http://",
            ";url=/a",
        ] {
            assert_eq!(read(content), None, "{content}");
        }
    }
}
