//! Markdown with Canard's typography.

mod named;
mod rust;

use std::ops::Range;

use iced::advanced::text::{Highlight, Span};
use iced::font::{Style, Weight};
use iced::widget::text::{Highlighter, LineHeight, Wrapping, highlighter};
use iced::widget::{column, container, markdown, rich_text, row, rule, span};
use iced::{Code, Em};
use icedcn::widget;

use named::Named;

use crate::component::emoji::{self, Run};
use crate::{Element, Fill, Renderer, Shrink, Theme, Widget, font, padding, theme};

pub use markdown::Uri;

/// A text that was read, ready to be drawn.
#[derive(Debug)]
pub struct Content {
    parsed: markdown::Content,
    rust: rust::Blocks,
}

/// Parse Markdown in which every line ends where its author ended it. In
/// standard Markdown the next one would continue it.
pub fn parse(source: &str) -> Content {
    let parsed = markdown::Content::parse(&prepared(source));
    let rust = rust::Blocks::read(parsed.items());
    Content { parsed, rust }
}

/// Load what reading Rust takes, on a thread of its own. The first message with
/// some would hold up the app for that long.
pub fn warm_up() {
    std::thread::spawn(rust::warm_up);
}

/// Mark the ends of lines within a paragraph as breaks. A parser finds them,
/// as those of code, tables and the like have to stay as they are. Blocks of
/// Rust get a name that iced doesn't know, or it would read them as well.
fn prepared(source: &str) -> String {
    use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};

    // The same as iced reads.
    let options = Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS
        | Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    let mut written = String::with_capacity(source.len());
    let mut last = 0;
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match event {
            Event::SoftBreak => {
                written.push_str(&source[last..range.start]);
                written.push('\\');
                last = range.start;
            }
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(name))) if rust::is_named(&name) => {
                if let Some(at) = source[range.clone()].find(name.as_ref()) {
                    let start = range.start + at;
                    written.push_str(&source[last..start]);
                    written.push_str(rust::NAME);
                    last = start + name.len();
                }
            }
            _ => {}
        }
    }
    written.push_str(&source[last..]);
    written
}

/// Someone or something that a text names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mention {
    /// It stands out from the text, and leads to its `link` if it has one. A
    /// quiet one stays more in the background.
    Known {
        words: String,
        link: Option<Uri>,
        is_quiet: bool,
    },
    /// It is like the text around it.
    Unknown(String),
}

/// How round the corners of a mention are.
const ROUND: f32 = 4.0;

/// What the address of a mention starts with in the Markdown.
const MENTION: &str = "mention:";

/// The Markdown for the mention at this position among those that [`view`]
/// gets, which say what it reads.
pub fn mention(position: usize) -> String {
    format!("[@](<{MENTION}{position}>)")
}

/// Render parsed Markdown at the body size, with its `mentions`, publishing `on_link` for each
/// link that is pressed. The colors of its text come from `theme`, which has
/// to be the one the app is drawn with. Where it `is_dim`, what has a color of
/// its own is dimmer, such as links and code. The rest has that of what is
/// around it.
pub fn view<'a, Message: 'static>(
    content: &'a Content,
    theme: &Theme,
    mentions: Vec<Mention>,
    is_dim: bool,
    on_link: impl Fn(Uri) -> Message + 'a,
) -> Element<'a, Message> {
    let viewer = Viewer {
        theme: theme::markdown(theme),
        is_large: is_only_emoji(&content.parsed),
        mentions,
        rust: Some(&content.rust),
        is_dim,
    };
    let items = content.parsed.items();
    let items: Element<'a, Uri> = markdown::view_with(items, settings(), &viewer).boxed();
    items.map(on_link).boxed()
}

/// The parts of a short text with Markdown, to be shown on a line or in a
/// paragraph of their own: headings, lists and the like become plain words.
/// The colors come from `theme`, as in [`view`].
pub(crate) fn parts(source: &str, theme: &Theme) -> Vec<Span<'static, Uri>> {
    const CODE: f32 = 12.0;

    let viewer = Viewer {
        theme: theme::markdown(theme),
        is_large: false,
        mentions: Vec::new(),
        rust: None,
        is_dim: false,
    };
    let settings = markdown::Settings {
        font: font::UI,
        inline_code_size: CODE.into(),
        text_size: theme::TEXT_BASE.into(),
        ..settings()
    };
    let content = markdown::Content::parse(source);
    let mut parts = Vec::new();
    viewer.gather(settings, content.items(), &mut parts);
    parts
}

fn settings() -> markdown::Settings {
    const CODE: f32 = 13.0;

    let size = theme::TEXT_BODY;
    markdown::Settings {
        font: font::BODY,
        inline_code_font: font::MONO,
        code_block_font: font::MONO,
        inline_code_size: CODE.into(),
        code_block_size: CODE.into(),
        h1_size: 22.0.into(),
        h2_size: 19.0.into(),
        h3_size: 17.0.into(),
        spacing: 6.0.into(),
        ..markdown::Settings::with_text_size(size)
            .line_height(LineHeight::Relative(theme::LINE / size))
    }
}

/// Holds the theme as Markdown reads it.
struct Viewer<'a> {
    theme: Theme,
    /// Whether there are no words, so that emoji take their place.
    is_large: bool,
    mentions: Vec<Mention>,
    /// The code in the text that is drawn from here.
    rust: Option<&'a rust::Blocks>,
    is_dim: bool,
}

/// Whether a message is a few emoji and nothing else.
fn is_only_emoji(content: &markdown::Content) -> bool {
    const MOST: usize = 30;

    let [markdown::Item::Paragraph(text)] = content.items() else {
        return false;
    };
    let theme = iced::Theme::Dark;
    let plain = |_: Code, _: &iced::Theme| highlighter::Style::default();
    let spans = text.spans(settings(), &theme, &plain);
    let mut found = 0;
    for span in spans.iter() {
        for run in emoji::runs(&span.text) {
            match run {
                Run::Words(words) if !words.trim().is_empty() => return false,
                Run::Words(_) => {}
                Run::Emoji(emoji) => found += emoji.chars().count(),
            }
        }
    }
    (1..=MOST).contains(&found)
}

impl Viewer<'_> {
    /// The span with less of its own colors, if the text is dim.
    fn shaded<'a>(&self, mut span: Span<'a, Uri>) -> Span<'a, Uri> {
        if self.is_dim {
            span.color = span.color.map(|color| color.scale_alpha(theme::DIM));
            span.highlight = span.highlight.map(|highlight| Highlight {
                background: highlight.background.scale_alpha(theme::DIM),
                ..highlight
            });
        }
        span
    }

    /// What a span stands for, if that is a mention.
    fn mention(&self, span: &Span<'static, Uri>) -> Option<&Mention> {
        let position = span.link.as_ref()?.strip_prefix(MENTION)?;
        self.mentions.get(position.parse::<usize>().ok()?)
    }

    /// A text of this size whose links and names can be pressed.
    fn text<'a>(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
        size: f32,
        line: LineHeight,
    ) -> Element<'a, Uri> {
        let (spans, names) = self.spans(settings, text, line);
        let text = |spans| {
            rich_text(spans)
                .on_link_click(|url| url)
                .letter_spacing(theme::TRACKING)
                .size(size)
                .line_height(line)
                .selectable(true)
                .boxed()
        };
        if names.is_empty() {
            return text(spans);
        }
        let content = text(spans.clone());
        let named = Named {
            content,
            spans,
            names,
            size,
            line,
        };
        named.boxed()
    }

    /// The span as it is drawn, which is another one for a mention.
    fn named(&self, span: &Span<'static, Uri>) -> Span<'static, Uri> {
        match self.mention(span) {
            None => span.clone(),
            Some(Mention::Unknown(words)) => Span {
                text: words.clone().into(),
                link: None,
                color: None,
                ..span.clone()
            },
            Some(Mention::Known {
                words,
                link,
                is_quiet,
            }) => {
                let (ink, ground) = theme::mention(&self.theme, *is_quiet);
                Span {
                    text: words.clone().into(),
                    link: link.clone(),
                    color: ink.map(Into::into),
                    // One that is quiet at rest weighs as much as the text.
                    font: span.font.map(|font| match font.weight {
                        Weight::Normal | Weight::Medium if !is_quiet => {
                            font.weight(Weight::Semibold)
                        }
                        _ => font,
                    }),
                    highlight: Some(Highlight {
                        background: iced::Color::from(ground).into(),
                        border: iced::border::rounded(ROUND),
                    }),
                    padding: padding::horizontal(2),
                    ..span.clone()
                }
            }
        }
    }

    /// A text with its emoji in their own font, at a size of
    /// their own. The line stays as high as it is. Neither they nor code are
    /// as tight as the words. Returns which of these are mentions, too.
    fn spans(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
        line: LineHeight,
    ) -> (Vec<Span<'static, Uri>>, Vec<Range<usize>>) {
        let size = if self.is_large {
            emoji::Size::Large
        } else {
            emoji::Size::Text
        };
        let spans = text.spans(settings, &self.theme, &highlight);
        let mut parts = Vec::with_capacity(spans.len());
        let mut names = Vec::new();
        for span in spans.iter() {
            let start = parts.len();
            let is_name = matches!(self.mention(span), Some(Mention::Known { .. }));
            let span = self.named(span);
            let is_code = span.font.is_some_and(|it| it.family == font::MONO.family);
            let is_link = is_code && span.link.is_some();
            let color = is_link.then(|| theme::code_link(&self.theme).into());
            let span = self.shaded(Span {
                letter_spacing: is_code.then_some(Em::ZERO),
                color: color.or(span.color),
                ..span
            });
            let runs = emoji::runs(&span.text);
            parts.extend(runs.into_iter().map(|run| match run {
                Run::Words(words) => Span {
                    text: words.to_owned().into(),
                    ..span.clone()
                },
                Run::Emoji(emoji) => Span {
                    text: emoji.to_owned().into(),
                    font: Some(font::EMOJI),
                    size: Some(size.pixels().into()),
                    line_height: Some(line),
                    letter_spacing: Some(Em::ZERO),
                    ..span.clone()
                },
            }));
            if is_name {
                names.push(start..parts.len());
            }
        }
        (parts, names)
    }

    /// Collect the text of `items`, with a space between two of them.
    fn gather(
        &self,
        settings: markdown::Settings,
        items: &[markdown::Item],
        parts: &mut Vec<Span<'static, Uri>>,
    ) {
        let line = LineHeight::Absolute((theme::TEXT_BASE * theme::LEADING).into());
        for item in items {
            space(parts);
            match item {
                markdown::Item::Heading(_, text) | markdown::Item::Paragraph(text) => {
                    parts.extend(self.spans(settings, text, line).0);
                }
                markdown::Item::CodeBlock { lines, .. } => {
                    for text in lines {
                        let words = text.spans(settings, &self.theme, &highlight);
                        let words = words.iter().map(|span| span.text.clone());
                        parts.extend(words.map(Span::new));
                        parts.push(Span::new(" "));
                    }
                }
                markdown::Item::List { start, bullets } => {
                    for (index, bullet) in (0..).zip(bullets) {
                        space(parts);
                        if let Some(start) = start {
                            parts.push(Span::new(format!("{}. ", start + index)));
                        }
                        let (markdown::Bullet::Point { items }
                        | markdown::Bullet::Task { items, .. }) = bullet;
                        self.gather(settings, items, parts);
                    }
                }
                markdown::Item::Image { alt, .. } => {
                    parts.extend(self.spans(settings, alt, line).0);
                }
                markdown::Item::Quote(items) => self.gather(settings, items, parts),
                markdown::Item::Rule | markdown::Item::Table { .. } => {}
            }
        }
    }

    fn line(&self) -> LineHeight {
        LineHeight::Absolute(if self.is_large {
            (emoji::Size::Large.pixels() + 8.0).into()
        } else {
            theme::LINE.into()
        })
    }
}

impl<'a> markdown::Viewer<'a, Uri, Theme, Renderer> for Viewer<'a> {
    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn highlighter(&self) -> &dyn Highlighter<Code, Theme> {
        &highlight
    }

    fn on_link_click(url: Uri) -> Uri {
        url
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
    ) -> impl Widget<Uri, Theme, Renderer> + 'a {
        self.text(settings, text, settings.text_size.0, self.line())
    }

    fn heading(
        &self,
        settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        text: &'a markdown::Text,
    ) -> impl Widget<Uri, Theme, Renderer> + 'a {
        let size = match level {
            markdown::HeadingLevel::H1 => settings.h1_size,
            markdown::HeadingLevel::H2 => settings.h2_size,
            markdown::HeadingLevel::H3 => settings.h3_size,
            markdown::HeadingLevel::H4 => settings.h4_size,
            markdown::HeadingLevel::H5 => settings.h5_size,
            markdown::HeadingLevel::H6 => settings.h6_size,
        };
        let bold = markdown::Settings {
            font: settings.font.weight(Weight::Bold),
            inline_code_font: settings.inline_code_font.weight(Weight::Bold),
            inline_code_size: size * (settings.inline_code_size / settings.text_size),
            ..settings
        };
        let line = LineHeight::Absolute(settings.line_height.to_absolute(size));
        self.text(bold, text, size.0, line)
    }

    /// An outlined panel. Long lines wrap in it.
    fn code_block(
        &self,
        settings: markdown::Settings,
        language: Option<&'a str>,
        code: &'a str,
        lines: &'a [markdown::Text],
    ) -> impl Widget<Uri, Theme, Renderer> + 'a {
        let lines: Vec<Vec<Span<'a, Uri>>> =
            match self.rust.and_then(|blocks| blocks.get(language, code)) {
                Some(lines) => {
                    let font = settings.code_block_font;
                    let draw = |line| rust::spans(code, line, self.theme(), font);
                    lines.iter().map(draw).collect()
                }
                None => {
                    let draw = |line: &markdown::Text| {
                        let mut spans = line
                            .spans(settings, self.theme(), self.highlighter())
                            .to_vec();
                        sort_support(&mut spans, self.theme());
                        spans
                    };
                    lines.iter().map(draw).collect()
                }
            };
        let lines = column(lines.into_iter().map(|line| {
            let spans: Vec<_> = line.into_iter().map(|it| self.shaded(it)).collect();
            rich_text(spans)
                .on_link_click(Self::on_link_click)
                .font(settings.code_block_font)
                .size(settings.code_block_size)
                .line_height(LineHeight::Relative(1.4))
                .wrapping(Wrapping::WordOrGlyph)
                .width(Fill)
                .selectable(true)
        }))
        .width(Fill);
        Element::from(
            widget::container(lines.boxed())
                .width(Fill)
                .padding([11, 13])
                .style(theme::container::code(self.is_dim)),
        )
    }

    /// The words of a picture, as a link that opens it.
    fn image(
        &self,
        settings: markdown::Settings,
        url: &'a Uri,
        _title: &'a str,
        alt: &markdown::Text,
    ) -> impl Widget<Uri, Theme, Renderer> + 'a {
        let words: String = alt
            .spans(settings, self.theme(), self.highlighter())
            .iter()
            .map(|span| span.text.as_ref())
            .collect();
        let words = if words.is_empty() {
            url.to_string()
        } else {
            words
        };
        let link = span(words)
            .link(url.clone())
            .color(self.theme.primary.tint_text);
        rich_text([self.shaded(link)])
            .on_link_click(Self::on_link_click)
            .font(settings.font)
            .letter_spacing(theme::TRACKING)
            .size(settings.text_size)
            .line_height(settings.line_height)
    }

    /// A bar to the left of the quoted items.
    fn quote(
        &self,
        settings: markdown::Settings,
        contents: &'a [markdown::Item],
    ) -> impl Widget<Uri, Theme, Renderer> + 'a {
        row![
            rule::vertical(4).style(theme::rule::strong),
            column(
                contents
                    .iter()
                    .map(|content| markdown::item(self, settings, content).boxed()),
            )
            .spacing(settings.spacing.0),
        ]
        .height(Shrink)
        .spacing(12)
    }

    fn rule(&self) -> impl Widget<Uri, Theme, Renderer> + 'a {
        container(rule::horizontal(1).style(theme::rule::strong)).padding(padding::vertical(6))
    }
}

/// Set what comes next apart from what is there.
fn space(parts: &mut Vec<Span<'static, Uri>>) {
    if parts.last().is_some_and(|part| !part.text.ends_with(' ')) {
        parts.push(Span::new(" "));
    }
}

/// Give what comes with a language the color of functions, unless it is a macro.
/// The highlighter has both in one class.
fn sort_support(spans: &mut [Span<'static, Uri>], theme: &Theme) {
    let [support, function] = [Code::Support, Code::Function]
        .map(|code| theme::syntax(theme, code).map(iced::Color::from));
    for span in spans {
        if span.color == support && !span.text.ends_with('!') {
            span.color = function;
        }
    }
}

fn highlight(code: Code, theme: &Theme) -> highlighter::Style {
    highlighter::Style {
        color: theme::syntax(theme, code).map(Into::into),
        style: (code == Code::Comment).then_some(Style::Italic),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    /// The words of a message as they are drawn.
    fn words(source: &str) -> Vec<String> {
        let content = parse(source);
        let theme = testing::theme();
        let mut ui = testing::view(
            view(&content, &theme, Vec::new(), false, |_| ()),
            (600.0, 800.0),
        );
        testing::words(&mut ui)
    }

    #[test]
    fn a_line_ends_where_its_author_ended_it() {
        for (source, expected) in [
            ("one\ntwo\nthree", "one\ntwo\nthree"),
            ("one\r\ntwo", "one\ntwo"),
            ("one \ntwo", "one\ntwo"),
            // These are breaks already.
            ("one  \ntwo", "one\ntwo"),
            ("one\\\ntwo", "one\ntwo"),
            ("one\\\\\ntwo", "one\\\ntwo"),
            ("**one\ntwo**", "one\ntwo"),
            (
                "<https://a.example>\n<https://b.example>",
                "https://a.example\nhttps://b.example",
            ),
            // Code within a line goes on over its end.
            ("`one\ntwo`", "one two"),
        ] {
            let drawn = words(source).concat().replace(" \n", "\n");
            assert_eq!(drawn, expected, "{source}");
        }
    }

    #[test]
    fn a_mention_leads_where_it_says_and_an_unknown_one_nowhere() {
        let content = parse(&format!("see {}\n\nor {}", mention(0), mention(1)));
        let known = Mention::Known {
            words: "#boats".into(),
            link: Some("there".into()),
            is_quiet: false,
        };
        let mentions = vec![known, Mention::Unknown("#secret".into())];
        let theme = testing::theme();
        let mut ui = testing::view(
            view(&content, &theme, mentions, false, |it| it),
            (600.0, 80.0),
        );
        let words = testing::words(&mut ui).concat();
        assert!(words.contains("see #boats") && words.contains("or #secret"));
        // On the name in each of the two lines.
        for y in [10.0, 45.0] {
            testing::click(&mut ui, 45.0, y);
        }
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["there"]);
    }

    #[test]
    fn a_name_lights_up_under_the_pointer_whether_it_leads_somewhere_or_not() {
        let content = parse(&format!("{} and more", mention(0)));
        let theme = testing::theme();
        const SIZE: (f32, f32) = (400.0, 40.0);
        for (link, is_quiet) in [(Some("there".into()), false), (None, false), (None, true)] {
            let words = "@night watch".to_owned();
            let name = Mention::Known {
                words,
                link,
                is_quiet,
            };
            let look = || view(&content, &theme, vec![name.clone()], false, |it| it);
            let draw = |at| testing::picture(look(), SIZE, Some(at), &theme, 1.0).pixels;
            let (on, beside) = ((20.0, 10.0), (390.0, 35.0));
            assert_ne!(draw(on), draw(beside));
            let interaction = testing::interaction(look(), SIZE, on);
            assert_eq!(interaction, iced::mouse::Interaction::Pointer);
        }
    }

    #[test]
    fn code_keeps_the_colors_of_its_theme_and_loses_some_on_its_way() {
        let content = parse("`plain` and [`link`](https://a.example)\n\n```\nwords\n```");
        let settled = testing::theme();
        for published in &theme::code::PUBLISHED {
            let scheme = theme::scheme::DARK.clone();
            let theme = Theme::from(&scheme.with_code(published.into()));
            let ink = |is_dim| {
                let viewer = Viewer {
                    theme: theme::markdown(&theme),
                    is_large: false,
                    mentions: Vec::new(),
                    rust: None,
                    is_dim,
                };
                let [markdown::Item::Paragraph(text), _] = content.parsed.items() else {
                    panic!("a paragraph above a block");
                };
                let (spans, _) = viewer.spans(settings(), text, viewer.line());
                let color = |words: &str| spans.iter().find(|it| it.text == words)?.color;
                let block = theme::container::code(is_dim)(&theme).text_color;
                [
                    color("plain").unwrap(),
                    color("link").unwrap(),
                    block.map(Into::into).unwrap(),
                ]
            };
            let name = published.name;
            let code = iced::Color::from(theme.code.foreground);
            assert_ne!(theme.code.base, settled.code.base, "{name}");
            let [plain, link, block] = ink(false);
            assert_eq!([plain, block], [code; 2], "{name}");
            for (dim, full) in ink(true).into_iter().zip([plain, link, block]) {
                assert!((dim.a - full.a * theme::DIM).abs() < 0.01, "{name}");
                assert_eq!((dim.r, dim.g, dim.b), (full.r, full.g, full.b), "{name}");
            }
        }
    }

    #[test]
    fn what_comes_with_a_language_has_the_color_of_functions() {
        let content = parse("```python\nreturn print(len(a))\n```");
        let paper = theme::scheme::find("paper-light").unwrap();
        let theme = Theme::from(&paper);
        let [markdown::Item::CodeBlock { lines, .. }] = content.parsed.items() else {
            panic!("one block");
        };
        let mut spans: Vec<_> = lines
            .iter()
            .flat_map(|line| line.spans(settings(), &theme, &highlight).to_vec())
            .collect();
        sort_support(&mut spans, &theme);
        for (word, code) in [
            ("return", Code::Keyword),
            ("print", Code::Function),
            ("len", Code::Function),
        ] {
            let span = spans.iter().find(|it| it.text.trim() == word).expect(word);
            let wanted = theme::syntax(&theme, code).map(iced::Color::from);
            assert_eq!(span.color, wanted, "{word}");
        }
    }

    #[test]
    fn code_in_other_languages_is_left_to_iced() {
        let theme = Theme::from(&theme::scheme::find("paper-light").unwrap());
        for source in [
            "```python\n# a\ndef b(c):\n    print(len(c), 'd', 1)\n```",
            "```js\nconst a = `b`; console.log(a)\n```",
            "```\nfn a() {}\n```",
        ] {
            let spans = |content: &markdown::Content| -> Vec<_> {
                let [markdown::Item::CodeBlock { lines, .. }] = content.items() else {
                    panic!("one block");
                };
                let lines = lines.iter();
                lines
                    .flat_map(|it| it.spans(settings(), &theme, &highlight).to_vec())
                    .map(|it| (it.text, it.color, it.font))
                    .collect()
            };
            assert_eq!(prepared(source), source);
            let content = parse(source);
            let markdown::Item::CodeBlock { language, code, .. } = &content.parsed.items()[0]
            else {
                panic!("a block");
            };
            assert!(content.rust.get(language.as_deref(), code).is_none());
            let found = spans(&content.parsed);
            assert_eq!(found, spans(&markdown::Content::parse(source)));
        }
    }

    #[test]
    fn a_block_of_rust_is_drawn_with_all_its_words() {
        let source = "a\nb\n\n~~~ rust,ignore\nfn a() {\n\n    b\n}\n~~~\n\nc\nd";
        assert_eq!(words(source).concat(), "a\nbfn a() {    b}c\nd");
    }

    #[test]
    fn only_the_lines_of_a_paragraph_change() {
        for source in [
            "one\n\ntwo",
            "```\none\ntwo\n```",
            "    one\n    two",
            "- one\n- two\n  - three\n1. four\n2. five",
            "| a | b |\n|---|---|\n| one | two |\n| three | four |",
            "# one\ntwo",
            "one\n---\ntwo",
            "one\n",
            "> one\n\ntwo",
        ] {
            assert_eq!(prepared(source), source);
        }
        // A quote and an item keep their lines as well.
        assert_eq!(prepared("> one\n> two"), "> one\\\n> two");
        assert_eq!(prepared("- one\n  two\n- three"), "- one\\\n  two\n- three");
    }
}
