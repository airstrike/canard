//! The linkifiers of an organization. They turn text such as `#391` into links.

use std::borrow::Cow;
use std::fmt::Write;
use std::ops::Range;

use canard_client::address::{self, Url};
use canard_model::linkifier::Linkifier;
use iri_string::spec::UriSpec;
use iri_string::template::UriTemplateString;
use iri_string::template::context::{Context, Visitor};
use regex::{Captures, Regex};
use ui::content::markdown;

/// The linkifiers in the order in which they apply.
#[derive(Default)]
pub struct List {
    /// The linkifiers as the server sent them.
    source: Vec<Linkifier>,
    /// The same ones compiled, without those that are broken.
    rules: Vec<Rule>,
}

impl List {
    /// Compile the linkifiers. A broken one is left out.
    pub fn new(source: Vec<Linkifier>) -> Self {
        let rules = source.iter().filter_map(Rule::new).collect();
        Self { source, rules }
    }

    /// The linkifiers as the server sent them.
    pub fn source(&self) -> &[Linkifier] {
        &self.source
    }

    /// Add links to standard Markdown. Code and existing links stay as they
    /// are.
    pub fn link<'a>(&self, source: &'a str) -> Cow<'a, str> {
        if !self.rules.iter().any(|rule| rule.pattern.is_match(source)) {
            return Cow::Borrowed(source);
        }
        let mut writer = Writer {
            source,
            written: String::with_capacity(2 * source.len()),
            address: String::new(),
        };
        let mut last = 0;
        for closed in markdown::closed(source) {
            // It can be inside the one before it.
            if closed.start < last {
                continue;
            }
            writer.lines(last..closed.start, &self.rules);
            last = closed.end;
            writer.written.push_str(&source[closed]);
        }
        writer.lines(last..source.len(), &self.rules);
        Cow::Owned(writer.written)
    }
}

/// A compiled linkifier.
struct Rule {
    /// The pattern with what has to be around it. Group 2 is the text that
    /// becomes a link.
    pattern: Regex,
    template: UriTemplateString,
}

impl Rule {
    /// Compile a linkifier. `None` if its pattern or its template is broken.
    fn new(linkifier: &Linkifier) -> Option<Self> {
        let Linkifier { pattern, template } = linkifier;
        // The same surroundings as on the server.
        let whole = format!(r#"(?m)(^|\s|\x{{0085}}|\pZ|['"(,:<])({pattern})($|[^\pL\pN])"#);
        let whole = Regex::new(&whole).inspect_err(|error| {
            tracing::warn!("The pattern of a linkifier is broken: {error}");
        });
        let checked = UriTemplateString::try_from(template.as_str()).inspect_err(|error| {
            tracing::warn!("The address {template} of a linkifier is broken: {error}");
        });
        Some(Self {
            pattern: whole.ok()?,
            template: checked.ok()?,
        })
    }

    /// Find the first match in a part of a line.
    fn find<'a>(&self, source: &'a str, part: &Range<usize>) -> Option<Captures<'a>> {
        let text = &source[..part.end];
        // Asking for the groups allocates even without a match.
        if !self.pattern.is_match_at(text, part.start) {
            return None;
        }
        self.pattern.captures_at(text, part.start)
    }
}

/// The groups of a match, which are the variables of the template.
struct Groups<'a>(&'a Captures<'a>);

impl Context for Groups<'_> {
    fn visit<V: Visitor>(&self, visitor: V) -> V::Result {
        match self.0.name(visitor.var_name().as_str()) {
            Some(group) => visitor.visit_string(group.as_str()),
            None => visitor.visit_undefined(),
        }
    }
}

/// Copies a text and adds the links to it.
struct Writer<'a> {
    source: &'a str,
    written: String,
    /// The address of the current link.
    address: String,
}

impl Writer<'_> {
    /// Copy a range of the text, with links in each line. A link never
    /// continues on the next line.
    fn lines(&mut self, range: Range<usize>, rules: &[Rule]) {
        let mut start = range.start;
        for line in self.source[range].split_inclusive('\n') {
            let end = start + line.trim_end_matches('\n').len();
            self.part(start..end, rules);
            start += line.len();
            self.written.push_str(&self.source[end..start]);
        }
    }

    /// Copy a part of a line. The first rule adds its links, and the others
    /// apply to the text between them.
    fn part(&mut self, mut part: Range<usize>, rules: &[Rule]) {
        let Some((rule, others)) = rules.split_first() else {
            self.written.push_str(&self.source[part]);
            return;
        };
        while let Some(groups) = rule.find(self.source, &part) {
            let words = groups.get(2).expect("group 2 is part of every match");
            // Such a pattern would match here again and again.
            if words.is_empty() {
                break;
            }
            self.part(part.start..words.start(), others);
            self.link(words.as_str(), &rule.template, &groups);
            part.start = words.end();
        }
        self.part(part, others);
    }

    /// Write a link, or only its text if Canard doesn't open such addresses.
    fn link(&mut self, words: &str, template: &UriTemplateString, groups: &Captures<'_>) {
        self.address.clear();
        let groups = Groups(groups);
        let is_filled = template
            .expand::<UriSpec, _>(&groups)
            .is_ok_and(|address| write!(self.address, "{address}").is_ok());
        let is_openable = match Url::parse(&self.address) {
            Ok(url) => address::is_openable(&url),
            // Relative to the server.
            Err(_) => self.address.starts_with('/'),
        };
        if is_filled && is_openable {
            markdown::link(words, &self.address, &mut self.written);
        } else {
            self.written.push_str(words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ISSUE: (&str, &str) = (
        r"(?P<repo>[a-z_]+)#(?P<id>\d+)",
        "https://a.example/{repo}/{id}",
    );
    const NUMBER: (&str, &str) = (r"#(?P<id>\d+)", "https://b.example/{id}");

    fn list(linkifiers: &[(&str, &str)]) -> List {
        let linkifiers = linkifiers.iter().map(|(pattern, template)| Linkifier {
            pattern: (*pattern).to_owned(),
            template: (*template).to_owned(),
        });
        List::new(linkifiers.collect())
    }

    /// The text with links that have no special characters in their text.
    fn linked(linkifiers: &[(&str, &str)], source: &str) -> String {
        list(linkifiers).link(source).into_owned()
    }

    #[test]
    fn a_reference_becomes_a_link_with_the_text_as_it_was_typed() {
        assert_eq!(
            linked(&[ISSUE], "Fixed in fearless_simd#391."),
            r"Fixed in [fearless\_simd#391](<https://a.example/fearless\_simd/391>)."
        );
    }

    #[test]
    fn a_reference_has_to_stand_alone() {
        let link = "[#12](<https://b.example/12>)";
        for (before, after) in [
            ("", ""),
            ("see ", " now"),
            ("(", ")"),
            ("\"", "\""),
            ("'", "'s"),
            ("one:", ","),
            ("one,", ";"),
            ("<", ">"),
            ("a\n", "\nb"),
            ("- ", ""),
            ("# ", ""),
            ("a\u{a0}", "\u{3000}b"),
            ("**see ", "**"),
            ("", "_a_"),
        ] {
            assert_eq!(
                linked(&[NUMBER], &format!("{before}#12{after}")),
                format!("{before}{link}{after}")
            );
        }
        for source in [
            "a#12", "#12a", "#12é", "é#12", "/#12", "##12", "**#12**", "[#12]", "\\#12",
        ] {
            assert_eq!(linked(&[NUMBER], source), source);
        }
    }

    #[test]
    fn references_can_share_the_space_between_them() {
        assert_eq!(
            linked(&[NUMBER], "#1 #2,#3\n#4"),
            "[#1](<https://b.example/1>) [#2](<https://b.example/2>),\
             [#3](<https://b.example/3>)\n[#4](<https://b.example/4>)"
        );
        // There has to be something between them.
        assert_eq!(linked(&[NUMBER], "#1#2"), "[#1](<https://b.example/1>)#2");
    }

    #[test]
    fn the_first_linkifier_gets_the_text_and_the_others_what_it_leaves() {
        let short = (r"#(?P<id>\d)\d*", "https://c.example/{id}");
        assert_eq!(
            linked(&[NUMBER, short], "#12"),
            "[#12](<https://b.example/12>)"
        );
        assert_eq!(
            linked(&[short, NUMBER], "#12"),
            "[#12](<https://c.example/1>)"
        );
        let word = (r"(?P<word>now|\d+)", "https://c.example/{word}");
        assert_eq!(
            linked(&[NUMBER, word], "now #12 now"),
            "[now](<https://c.example/now>) [#12](<https://b.example/12>) \
             [now](<https://c.example/now>)"
        );
    }

    #[test]
    fn code_and_links_stay_as_they_are() {
        for source in [
            "`#12`",
            "`a\n#12 `",
            "```\n#12\n```",
            "a\n\n    #12",
            "[see #12](https://c.example)",
            "[[a] see #12](https://c.example)",
            "![see #12](https://c.example/a.png)",
            "<https://c.example/?a=(#12)>",
            "a <b title=\"#12\">c</b>",
        ] {
            assert_eq!(linked(&[NUMBER], source), source);
        }
        assert_eq!(
            linked(&[NUMBER], "`#1` #2 [#3](#4)"),
            "`#1` [#2](<https://b.example/2>) [#3](#4)"
        );
    }

    #[test]
    fn special_characters_are_encoded_in_the_address_and_kept_in_the_text() {
        let page = (
            r"\[\[(?P<name>[^\]]+)\]\]",
            "https://c.example/w/{name}?a&b",
        );
        assert_eq!(
            linked(&[page], "see [[Ö *a*/b_(c)]]"),
            r"see [\[\[Ö \*a\*/b\_(c)\]\]](<https://c.example/w/%C3%96%20%2Aa%2A%2Fb\_%28c%29?a\&b>)"
        );
        let path = (r"src/(?P<path>\S+)", "https://c.example/{+path}{#line}");
        assert_eq!(
            linked(&[path], "src/a/b.rs"),
            "[src/a/b.rs](<https://c.example/a/b.rs>)"
        );
    }

    #[test]
    fn a_broken_linkifier_does_not_stop_the_others() {
        let linkifiers = [
            ("#(?P<id>", "https://c.example/{id}"),
            (r"#(?P<id>\d+)", "https://c.example/{id"),
            NUMBER,
        ];
        assert_eq!(linked(&linkifiers, "#12"), "[#12](<https://b.example/12>)");
    }

    #[test]
    fn only_addresses_that_open_become_links() {
        for (template, address) in [
            ("http://c.example/{id}", Some("http://c.example/12")),
            ("mailto:{id}@c.example", Some("mailto:12@c.example")),
            ("/#narrow/near/{id}", Some("/#narrow/near/12")),
            ("file:///etc/{id}", None),
            ("javascript:alert({id})", None),
            ("zed://issue/{id}", None),
            ("c.example/{id}", None),
        ] {
            let expected = address.map_or("#12".to_owned(), |it| format!("[#12](<{it}>)"));
            assert_eq!(linked(&[(NUMBER.0, template)], "#12"), expected);
        }
    }

    #[test]
    fn a_pattern_can_match_nothing() {
        let anything = (r"(?P<id>\d*)", "https://c.example/{id}");
        assert_eq!(linked(&[anything, NUMBER], "a - b"), "a - b");
        assert_eq!(
            linked(&[anything, NUMBER], "- #12"),
            "- [#12](<https://b.example/12>)"
        );
    }

    #[test]
    fn a_text_without_references_is_not_copied() {
        let list = list(&[ISSUE, NUMBER]);
        assert!(matches!(list.link("*Nothing* here"), Cow::Borrowed(_)));
    }
}
