//! Markdown with Canard's typography.

mod common;
mod named;
mod rust;
mod words;

use std::ops::Range;
use std::sync::OnceLock;

use iced::advanced::text::{Highlight, Span};
use iced::font::Weight;
use iced::widget::text::{Highlighter, LineHeight, Wrapping, highlighter};
use iced::widget::{checkbox, column, container, markdown, rich_text, row, rule, span};
use iced::{Code, LetterSpacing, Right, Task};
use icedcn::widget;

use named::Named;

use crate::component::emoji::{self, Run};
use crate::component::text;
use crate::font::typography;
use crate::theme::code::Palette;
use crate::{Element, Fill, Renderer, Shrink, Theme, Widget, padding, theme};

pub use markdown::Uri;

/// Parsed Markdown, ready to be drawn.
#[derive(Debug)]
pub struct Content {
    parsed: markdown::Content,
    /// The highlighted blocks of Rust, once they were drawn with the
    /// highlighter loaded.
    rust: OnceLock<rust::Blocks>,
}

impl Content {
    /// The highlighted blocks of Rust. `None` while the highlighter is loading.
    /// If it couldn't load, there are none, and the code has no colors.
    fn rust(&self) -> Option<&rust::Blocks> {
        let works = rust::works()?;
        Some(self.rust.get_or_init(|| {
            if works {
                rust::Blocks::read(self.parsed.items())
            } else {
                rust::Blocks::default()
            }
        }))
    }
}

/// Parse the Markdown of a message. Every line break of the author is kept,
/// while standard Markdown would join the lines of a paragraph.
pub fn parse(source: &str) -> Content {
    Content {
        parsed: markdown::Content::parse(&prepared(source)),
        rust: OnceLock::new(),
    }
}

/// Load the highlighter for Rust on a background thread. Blocks of Rust have no
/// colors before the task is done. The view has to be drawn again after that.
pub fn load() -> Task<()> {
    Task::future(rust::load())
}

/// Turn the line breaks within a paragraph into hard breaks. A parser finds
/// them, since the line breaks in code, tables and the like must stay as they
/// are. Blocks of Rust get a language name that iced doesn't know, or it would
/// highlight them as well.
fn prepared(source: &str) -> String {
    use pulldown_cmark::{CodeBlockKind, Event, Tag};

    let mut written = String::with_capacity(source.len());
    let mut last = 0;
    for (event, range) in events(source) {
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

/// Read Markdown with the same options as iced.
fn events(source: &str) -> pulldown_cmark::OffsetIter<'_> {
    use pulldown_cmark::{Options, Parser};

    let options = Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS
        | Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    Parser::new_ext(source, options).into_offset_iter()
}

/// The ranges of a source where no link can be added: code, links, pictures and
/// HTML. A range can be inside the one before it, such as a picture in a link.
pub fn closed(source: &str) -> impl Iterator<Item = Range<usize>> {
    use pulldown_cmark::{Event, Tag};

    let closed = events(source).filter(|(event, _)| {
        matches!(
            event,
            Event::Code(_)
                | Event::Html(_)
                | Event::InlineHtml(_)
                | Event::Start(
                    Tag::CodeBlock(_)
                        | Tag::Link { .. }
                        | Tag::Image { .. }
                        | Tag::HtmlBlock
                        | Tag::MetadataBlock(_)
                )
        )
    });
    closed.map(|(_, range)| range)
}

/// Write the Markdown for a link to `written`. `words` and `address` are plain
/// text, so characters such as `*` show as they are.
pub fn link(words: &str, address: &str, written: &mut String) {
    written.push('[');
    escape(words, written);
    written.push_str("](<");
    escape(address, written);
    written.push_str(">)");
}

/// Write plain text with a backslash before each character that has a meaning
/// in Markdown.
fn escape(text: &str, written: &mut String) {
    for character in text.chars() {
        if "\\`*_[]<>&~|".contains(character) {
            written.push('\\');
        }
        written.push(character);
    }
}

/// A mention of a person, a group, a channel or a topic in a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mention {
    /// Highlighted, and opens `link` on press if there is one. If it
    /// `is_quiet`, it stands out less.
    Known {
        words: String,
        link: Option<Uri>,
        is_quiet: bool,
    },
    /// Drawn like the text around it.
    Unknown(String),
}

/// The corner radius of a mention's background.
const ROUND: f32 = 4.0;

/// The prefix of a mention's link address in the Markdown.
const MENTION: &str = "mention:";

/// The Markdown for a mention. `position` is its index in the `mentions` that
/// are passed to [`view`], which has its text and its link.
pub fn mention(position: usize) -> String {
    format!("[@](<{MENTION}{position}>)")
}

/// Draw parsed Markdown at the body size, with its `mentions`. Pressing a link
/// publishes `on_link`. The text colors come from `theme`, which must be the
/// one that the app is drawn with, and those of code from `palette`. `is_dim` dims
/// everything with a color of its own, such as links and code. The rest has the
/// color of the text around it, which the caller dims.
pub fn view<'a, Message: 'static>(
    content: &'a Content,
    theme: &Theme,
    palette: &Palette,
    mentions: Vec<Mention>,
    is_dim: bool,
    on_link: impl Fn(Uri) -> Message + 'a,
) -> Element<'a, Message> {
    let settings = settings(theme);
    let viewer = Viewer {
        theme: theme::markdown(theme),
        is_large: is_only_emoji(&content.parsed, settings),
        mentions,
        palette: Some(palette.clone()),
        rust: content.rust(),
        is_dim,
    };
    let items = content.parsed.items();
    let items: Element<'a, Uri> = markdown::view_with(items, settings, &viewer).boxed();
    items.map(on_link).boxed()
}

/// The spans of a short text with Markdown, for a single line or a paragraph of
/// its own. Headings, lists and the like become plain text. The colors come
/// from `theme`, as in [`view`].
pub(crate) fn parts(source: &str, theme: &Theme) -> Vec<Span<'static, Uri>> {
    let viewer = Viewer {
        theme: theme::markdown(theme),
        is_large: false,
        mentions: Vec::new(),
        palette: None,
        rust: None,
        is_dim: false,
    };
    let settings = markdown::Settings {
        font: theme
            .font_sans
            .regular
            .weight(text::weight(icedcn::Weight::Normal).into()),
        inline_code_size: theme::interface(12.0).into(),
        text_size: theme::interface(theme::TEXT_BASE).into(),
        ..settings(theme)
    };
    let content = markdown::Content::parse(source);
    let mut parts = Vec::new();
    viewer.gather(settings, content.items(), &mut parts);
    parts
}

fn settings(theme: &Theme) -> markdown::Settings {
    let typography = typography::current();
    let message = typography.message();
    let code = typography.code();
    let mono = theme.font_mono.weight(code.weight.iced());
    let scale = message.size / theme::TEXT_BODY;
    markdown::Settings {
        font: theme.font_sans.regular.weight(message.weight.iced()),
        inline_code_font: mono,
        code_block_font: mono,
        inline_code_size: code.size.into(),
        code_block_size: code.size.into(),
        h1_size: (22.0 * scale).into(),
        h2_size: (19.0 * scale).into(),
        h3_size: (17.0 * scale).into(),
        spacing: 6.0.into(),
        ..markdown::Settings::with_text_size(message.size)
            .line_height(LineHeight::Relative(message.height))
    }
}

/// Draws the parts of a message.
struct Viewer<'a> {
    theme: Theme,
    /// Whether the message is only emoji, which are drawn large.
    is_large: bool,
    mentions: Vec<Mention>,
    /// The colors of code. `None` where the text can't have code blocks.
    palette: Option<Palette>,
    /// The highlighted blocks of Rust. `None` while the highlighter is loading.
    rust: Option<&'a rust::Blocks>,
    is_dim: bool,
}

/// Whether a message is a few emoji and nothing else.
fn is_only_emoji(content: &markdown::Content, settings: markdown::Settings) -> bool {
    const MAX: usize = 30;

    let [markdown::Item::Paragraph(text)] = content.items() else {
        return false;
    };
    let theme = iced::Theme::Dark;
    let plain = |_: Code, _: &iced::Theme| highlighter::Style::default();
    let spans = text.spans(settings, &theme, &plain);
    let mut found = 0;
    for span in spans.iter() {
        for run in emoji::runs(&span.text) {
            match run {
                Run::Words(words) if !words.trim().is_empty() => return false,
                Run::Words(_) => {}
                Run::Emoji(emoji, _) => found += emoji.chars().count(),
            }
        }
    }
    (1..=MAX).contains(&found)
}

/// Whether two spans are parts of one link that differ only in their text.
fn is_same_link(span: &Span<'_, Uri>, next: &Span<'_, Uri>) -> bool {
    span.link.is_some()
        && span.link == next.link
        && span.font == next.font
        && span.strikethrough == next.strikethrough
        && span.highlight.is_none()
        && next.highlight.is_none()
}

impl Viewer<'_> {
    /// Dim the colors of a span if the message `is_dim`.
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

    /// The mention that a span stands for, if it is one.
    fn mention(&self, span: &Span<'static, Uri>) -> Option<&Mention> {
        let position = span.link.as_ref()?.strip_prefix(MENTION)?;
        self.mentions.get(position.parse::<usize>().ok()?)
    }

    /// A text of this size with links and mentions that can be pressed.
    fn text<'a>(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
        size: f32,
        line: LineHeight,
    ) -> Element<'a, Uri> {
        let (spans, names) = self.spans(settings, text, line);
        let spacing = typography::current().message().spacing;
        let text = |spans| {
            rich_text(spans)
                .on_link_click(|url| url)
                .letter_spacing(spacing)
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
            spacing,
        };
        named.boxed()
    }

    /// The span to draw: the text and the style of a mention, or `span` itself.
    fn named(&self, span: Span<'static, Uri>) -> Span<'static, Uri> {
        match self.mention(&span) {
            None => span,
            Some(Mention::Unknown(words)) => Span {
                text: words.clone().into(),
                link: None,
                color: None,
                ..span
            },
            Some(Mention::Known {
                words,
                link,
                is_quiet,
            }) => {
                let (color, ground) = theme::mention::normal(&self.theme, *is_quiet);
                Span {
                    text: words.clone().into(),
                    link: link.clone(),
                    color: color.map(Into::into),
                    // A quiet mention has the same weight as the text around
                    // it.
                    font: span.font.map(|font| {
                        if *is_quiet || font.weight == Weight::Bold {
                            font
                        } else {
                            font.weight(typography::current().message().weight.stronger().iced())
                        }
                    }),
                    highlight: Some(Highlight {
                        background: iced::Color::from(ground).into(),
                        border: iced::border::rounded(ROUND),
                    }),
                    padding: padding::horizontal(2),
                    ..span
                }
            }
        }
    }

    /// The spans of a text, with emoji in the emoji font and at their own size.
    /// Emoji keep their own spacing. Inline code uses the code spacing and
    /// shares the paragraph baseline. Also returns the ranges of mentions.
    fn spans(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
        line: LineHeight,
    ) -> (Vec<Span<'static, Uri>>, Vec<Range<usize>>) {
        let size = self.emoji_size();
        let code = typography::current().code();
        // iced applies the paragraph weight even to inline code. Read with
        // a neutral weight so explicit bold stays distinguishable when the
        // message itself is bold but the code is lighter.
        let plain = markdown::Settings {
            font: settings.font.weight(Weight::Normal),
            ..settings
        };
        let spans = text.spans(plain, &self.theme, &common::mark);
        let mut parts = Vec::with_capacity(spans.len());
        let mut names = Vec::new();
        let mut spans = spans.iter().peekable();
        while let Some(span) = spans.next() {
            let start = parts.len();
            let is_name = matches!(self.mention(span), Some(Mention::Known { .. }));
            // Inline code has a background before we decorate mentions.
            // The code and interface families can be the same.
            let is_code = span.highlight.is_some();
            let mut span = span.clone();
            // The parser splits the text of a link at characters such as `_`,
            // but the whole link is underlined under the pointer.
            while let Some(next) = spans.next_if(|next| is_same_link(&span, next)) {
                span.text.to_mut().push_str(&next.text);
            }
            if let Some(font) = &mut span.font
                && font.weight != Weight::Bold
            {
                font.weight = if is_code {
                    settings.inline_code_font.weight
                } else {
                    settings.font.weight
                };
            }
            let mut span = self.named(span);
            let is_link = is_code && span.link.is_some();
            let color = is_link.then(|| theme::code_link(&self.theme).into());
            // A very large inline code font may need more room than the
            // surrounding paragraph, even at its tightest line height.
            if is_code {
                span.letter_spacing = Some(code.spacing.into());
                let minimum = settings.inline_code_size * 1.2;
                if minimum > line.to_absolute(settings.text_size) {
                    span.line_height = Some(LineHeight::Absolute(minimum));
                }
            }
            let span = self.shaded(Span {
                color: color.or(span.color),
                ..span
            });
            let runs = emoji::runs(&span.text);
            parts.extend(runs.into_iter().map(|run| match run {
                Run::Words(words) => Span {
                    text: words.to_owned().into(),
                    ..span.clone()
                },
                Run::Emoji(emoji, face) => Span {
                    text: emoji.to_owned().into(),
                    font: Some(face),
                    size: Some(size.into()),
                    line_height: Some(line),
                    letter_spacing: Some(LetterSpacing::ZERO),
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
        let line = LineHeight::Absolute(settings.text_size * theme::LEADING);
        for item in items {
            space(parts);
            match item {
                markdown::Item::Heading(_, text) | markdown::Item::Paragraph(text) => {
                    parts.extend(self.spans(settings, text, line).0);
                }
                markdown::Item::CodeBlock { lines, .. } => {
                    for text in lines {
                        let words = text.spans(settings, &self.theme, &common::mark);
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

    fn emoji_size(&self) -> f32 {
        if self.palette.is_none() {
            return theme::interface(emoji::Size::Text.pixels());
        }
        let size = if self.is_large {
            emoji::Size::Large
        } else {
            emoji::Size::Text
        };
        size.pixels() * (typography::current().message().size / theme::TEXT_BODY)
    }

    fn line(&self) -> LineHeight {
        let line = typography::current().message().line();
        LineHeight::Absolute(if self.is_large {
            (self.emoji_size() + 8.0).max(line).into()
        } else {
            line.into()
        })
    }
}

/// The default Markdown lists inherit the renderer's interface font. Keep
/// their markers on the same face and baseline as the message instead.
fn list<'a>(
    viewer: &Viewer<'a>,
    mut settings: markdown::Settings,
    start: Option<u64>,
    bullets: &'a [markdown::Bullet],
) -> Element<'a, Uri> {
    use markdown::Bullet;

    let size = settings.text_size;
    settings.spacing = settings.spacing / 2.0;
    let numbered = start.map(|start| {
        let digits = (start + bullets.len() as u64).max(1).ilog10() + 1;
        (start, size * ((digits as f32 / 2.0).ceil() + 1.0))
    });
    let rows = bullets.iter().enumerate().map(|(index, bullet)| {
        let marker = |label: String| {
            iced::widget::text(label)
                .font(settings.font)
                .size(size)
                .line_height(settings.line_height)
        };
        let marker: Element<'a, Uri> = match (numbered, bullet) {
            (Some((first, width)), _) => marker(format!("{}.", first + index as u64))
                .align_x(Right)
                .width(width)
                .boxed(),
            (None, Bullet::Point { .. }) => marker("•".to_owned()).boxed(),
            (None, Bullet::Task { done, .. }) => container(checkbox(*done).size(size))
                .center_y(settings.line_height.to_absolute(size))
                .boxed(),
        };
        let (Bullet::Point { items } | Bullet::Task { items, .. }) = bullet;
        row![marker, markdown::items(viewer, settings, items)].spacing(size / 2.0)
    });
    let left = if start.is_some() { 0.0 } else { size.0 };
    column(rows)
        .spacing(settings.spacing)
        .padding(padding::left(left))
        .boxed()
}

impl<'a> markdown::Viewer<'a, Uri, Theme, Renderer> for Viewer<'a> {
    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn highlighter(&self) -> &dyn Highlighter<Code, Theme> {
        &common::mark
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

    fn unordered_list(
        &self,
        settings: markdown::Settings,
        bullets: &'a [markdown::Bullet],
    ) -> impl Widget<Uri, Theme, Renderer> + 'a {
        list(self, settings, None, bullets)
    }

    fn ordered_list(
        &self,
        settings: markdown::Settings,
        start: u64,
        bullets: &'a [markdown::Bullet],
    ) -> impl Widget<Uri, Theme, Renderer> + 'a {
        list(self, settings, Some(start), bullets)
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

    /// A code block in a panel with a border. Long lines wrap.
    fn code_block(
        &self,
        settings: markdown::Settings,
        language: Option<&'a str>,
        code: &'a str,
        lines: &'a [markdown::Text],
    ) -> impl Widget<Uri, Theme, Renderer> + 'a {
        let font = settings.code_block_font;
        let marked = lines
            .iter()
            .map(|line| line.spans(settings, self.theme(), &common::mark));
        let lines: Vec<Vec<Span<'a, Uri>>> = match (&self.palette, self.rust) {
            (Some(palette), rust) => match rust.and_then(|it| it.get(language, code)) {
                Some(lines) => {
                    let draw = |line| rust::spans(code, line, palette, font);
                    lines.iter().map(draw).collect()
                }
                None => marked.map(|it| common::spans(&it, palette, font)).collect(),
            },
            (None, _) => marked
                .map(|it| it.iter().map(|it| Span::new(it.text.clone())).collect())
                .collect(),
        };
        let style = typography::current().code();
        let lines = column(lines.into_iter().map(|line| {
            let spans: Vec<_> = line.into_iter().map(|it| self.shaded(it)).collect();
            rich_text(spans)
                .on_link_click(Self::on_link_click)
                .font(settings.code_block_font)
                .size(settings.code_block_size)
                .letter_spacing(style.spacing)
                .line_height(LineHeight::Relative(style.height))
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

    /// The description of an image, as a link that opens it.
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
            .letter_spacing(typography::current().message().spacing)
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

/// Add a space between the text so far and the next part.
fn space(parts: &mut Vec<Span<'static, Uri>>) {
    if parts.last().is_some_and(|part| !part.text.ends_with(' ')) {
        parts.push(Span::new(" "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::typography::Field;
    use crate::{font, testing};

    /// The text of a message as it is drawn.
    fn words(source: &str) -> Vec<String> {
        let content = parse(source);
        let (theme, palette) = (testing::theme(), testing::palette());
        let mut ui = testing::view(
            view(&content, &theme, &palette, Vec::new(), false, |_| ()),
            (600.0, 800.0),
        );
        testing::words(&mut ui)
    }

    #[test]
    fn a_link_shows_its_text_and_address_as_they_were_written() {
        for (words, address) in [
            ("fearless_simd#391", "https://a.example/fearless_simd/391"),
            ("[a_b*c] *d* `e`", "https://a.example/?a=1&b=(2)&copy;"),
            ("a\\b <c> ~~d~~ &amp;", "https://a.example/[a]_*b*~c~"),
        ] {
            let mut link = String::new();
            super::link(words, address, &mut link);
            let parts = parts(&link, &testing::theme());
            let [part] = parts.as_slice() else {
                panic!("one span for {link}");
            };
            assert_eq!((&*part.text, part.link.as_deref()), (words, Some(address)));
        }
        // A bar would end the cell.
        let mut link = String::new();
        super::link("a|b", "https://a.example/a|b", &mut link);
        let table = format!("| a |\n|---|\n| {link} |");
        assert_eq!(words(&table), ["a", "a|b"]);
    }

    #[test]
    fn no_link_can_be_added_in_code_links_pictures_and_html() {
        for (source, expected) in [
            ("a `b` c", vec!["`b`"]),
            ("`a\nb` c", vec!["`a\nb`"]),
            ("a\n\n    b\n\nc", vec!["b\n"]),
            ("> ```\n> a\n> ```\n\nb", vec!["```\n> a\n> ```"]),
            ("[[a] b](c) d", vec!["[[a] b](c)"]),
            ("<https://a.example> a", vec!["<https://a.example>"]),
            ("![a](b) <i>c</i>", vec!["![a](b)", "<i>", "</i>"]),
            ("**a** *b* _c_ a < b > c <#d>", vec![]),
        ] {
            let closed: Vec<_> = closed(source).map(|it| &source[it]).collect();
            assert_eq!(closed, expected, "{source}");
        }
    }

    #[test]
    fn cached_text_uses_the_selected_families_even_when_both_are_the_same() {
        let content = parse("text `code` 🦆");
        let [markdown::Item::Paragraph(text)] = content.parsed.items() else {
            panic!("one paragraph");
        };
        let mut theme = testing::theme();
        for (interface, code) in [
            (font::UI_FAMILY, font::MONO_FAMILY),
            (font::MONO_FAMILY, font::UI_FAMILY),
            (font::MONO_FAMILY, font::MONO_FAMILY),
        ] {
            font::apply(
                &mut theme,
                Some(interface),
                Some(code),
                typography::Weight::Medium,
            );
            let viewer = Viewer {
                theme: theme::markdown(&theme),
                is_large: false,
                mentions: Vec::new(),
                palette: None,
                rust: None,
                is_dim: false,
            };
            let settings = settings(&theme);
            let spans = viewer.spans(settings, text, viewer.line()).0;
            assert_eq!(spans[0].font, Some(theme.font_sans.medium));
            assert_eq!(spans[0].letter_spacing, None);
            assert_eq!(spans[1].font.unwrap().family, iced::Font::new(code).family);
            assert_eq!(spans[1].font.unwrap().weight, Weight::Normal);
            assert_eq!(spans[1].letter_spacing, Some(LetterSpacing::ZERO));
            assert_eq!(settings.code_block_font, iced::Font::new(code));
            assert_eq!(spans.last().unwrap().font, Some(font::EMOJI));
        }
    }

    #[test]
    fn message_and_code_weights_are_independent_and_preserve_explicit_bold() {
        let content = parse("text **strong** `code` **`marked`** 🦆");
        let [markdown::Item::Paragraph(text)] = content.parsed.items() else {
            panic!("one paragraph");
        };
        let mut theme = testing::theme();
        let family = Some(font::MONO_FAMILY);
        font::apply(&mut theme, family, family, typography::Weight::Regular);
        let viewer = Viewer {
            theme: theme::markdown(&theme),
            is_large: false,
            mentions: Vec::new(),
            palette: Some(testing::palette()),
            rust: None,
            is_dim: false,
        };
        for (message, code) in [
            (typography::Weight::Bold, typography::Weight::Regular),
            (typography::Weight::Medium, typography::Weight::Semibold),
            (typography::Weight::Regular, typography::Weight::Bold),
        ] {
            let mut metrics = typography::Settings::default();
            metrics.set(Field::MessageWeight, message.value());
            metrics.set(Field::CodeWeight, code.value());
            metrics.with(|| {
                let settings = settings(&theme);
                let spans = viewer.spans(settings, text, viewer.line()).0;
                let face = |word| {
                    let span = spans.iter().find(|span| span.text.trim() == word).unwrap();
                    span.font.unwrap()
                };
                assert_eq!(face("text"), font::MONO.weight(message.iced()));
                assert_eq!(face("code"), font::MONO.weight(code.iced()));
                assert_eq!(settings.code_block_font, face("code"));
                assert_eq!(face("strong"), font::MONO.weight(Weight::Bold));
                assert_eq!(face("marked"), face("strong"));
                assert_eq!(face("🦆"), font::EMOJI);
            });
        }
    }

    #[test]
    fn ordered_unordered_and_task_lists_keep_their_markers() {
        let list = words("9. One\n10. Two\n\n- Three\n- [x] Done");
        assert_eq!(list, ["9.", "One", "10.", "Two", "•", "Three", "Done"]);
    }

    #[test]
    fn cached_messages_and_code_blocks_use_independent_typography() {
        let content = parse("A message\n\n```rust\nlet x = 1;\nlet y = 2;\n```");
        let (theme, palette) = (testing::theme(), testing::palette());
        let bounds = |metrics: typography::Settings| {
            let text = metrics.with(|| view(&content, &theme, &palette, Vec::new(), false, |_| ()));
            let mut ui = testing::view(text, (500.0, 300.0));
            ["A message", "let x = 1;", "let y = 2;"].map(|words| ui.find(words).unwrap().bounds())
        };
        let mut metrics = typography::Settings::default();
        let [before, code, next] = bounds(metrics);
        metrics.set(Field::MessageSize, 18.0);
        metrics.set(Field::MessageHeight, 1.6);
        metrics.set(Field::MessageSpacing, 0.1);
        let [larger, same_code, same_next] = bounds(metrics);
        assert!(larger.width > before.width && larger.height > before.height);
        assert_eq!(code.height, same_code.height);
        assert!(((same_next.y - same_code.y) - (next.y - code.y)).abs() < 1.0);
        metrics.set(Field::CodeSize, 16.0);
        metrics.set(Field::CodeHeight, 1.8);
        metrics.set(Field::CodeSpacing, 0.02);
        let [same_message, taller, following] = bounds(metrics);
        assert_eq!(larger, same_message);
        assert!((following.y - taller.y - metrics.code().line()).abs() < 1.0);
        assert_eq!(
            bounds(typography::Settings::default()),
            [before, code, next]
        );
    }

    #[test]
    fn inline_code_and_emoji_do_not_inherit_message_letter_spacing() {
        let content = parse("Read `gauge` 🦆");
        let [markdown::Item::Paragraph(text)] = content.parsed.items() else {
            panic!("one paragraph");
        };
        let viewer = Viewer {
            theme: theme::markdown(&testing::theme()),
            is_large: false,
            mentions: Vec::new(),
            palette: Some(testing::palette()),
            rust: None,
            is_dim: false,
        };
        let mut metrics = typography::Settings::default();
        metrics.set(Field::MessageSpacing, 0.1);
        metrics.set(Field::CodeSpacing, 0.03);
        metrics.set(Field::CodeSize, Field::CodeSize.max());
        metrics.set(Field::MessageSize, Field::MessageSize.min());
        let spans = metrics.with(|| viewer.spans(settings(&viewer.theme), text, viewer.line()).0);
        let code = spans.iter().find(|it| it.text == "gauge").unwrap();
        assert_eq!(code.size, Some(metrics.code().size.into()));
        assert_eq!(code.letter_spacing, Some(metrics.code().spacing.into()));
        let height = code.line_height.unwrap().to_absolute(code.size.unwrap());
        assert!(height.0 >= metrics.code().size);
        let duck = spans.last().unwrap();
        assert_eq!(duck.font, Some(font::EMOJI));
        assert_eq!(duck.letter_spacing, Some(LetterSpacing::ZERO));
        assert_eq!(
            duck.line_height,
            Some(LineHeight::Absolute(metrics.message().line().into()))
        );
    }

    #[test]
    fn emoji_in_a_link_keep_their_text_link_and_line_height() {
        let spans = parts("[❤️‍🔥🦆‍🚀🦆](https://a.example)", &testing::theme());
        let expected = [
            ("❤️‍🔥", font::EMOJI),
            ("🦆‍🚀", font::SYSTEM_EMOJI),
            ("🦆", font::EMOJI),
        ];
        let line = LineHeight::Absolute((theme::TEXT_BASE * theme::LEADING).into());
        assert_eq!(spans.len(), expected.len());
        for (span, (text, face)) in spans.iter().zip(expected) {
            assert_eq!(span.text, text);
            assert_eq!(span.font, Some(face));
            assert_eq!(span.link.as_deref(), Some("https://a.example"));
            assert_eq!(span.line_height, Some(line));
            assert_eq!(span.letter_spacing, Some(LetterSpacing::ZERO));
        }
    }

    #[test]
    fn a_line_ends_where_its_author_ended_it() {
        for (source, expected) in [
            ("one\ntwo\nthree", "one\ntwo\nthree"),
            ("one\r\ntwo", "one\ntwo"),
            ("one \ntwo", "one\ntwo"),
            // These are hard breaks already.
            ("one  \ntwo", "one\ntwo"),
            ("one\\\ntwo", "one\ntwo"),
            ("one\\\\\ntwo", "one\\\ntwo"),
            ("**one\ntwo**", "one\ntwo"),
            (
                "<https://a.example>\n<https://b.example>",
                "https://a.example\nhttps://b.example",
            ),
            // Inline code continues on the next line.
            ("`one\ntwo`", "one two"),
        ] {
            let drawn = words(source).concat().replace(" \n", "\n");
            assert_eq!(drawn, expected, "{source}");
        }
    }

    #[test]
    fn a_mention_is_a_link_and_an_unknown_one_is_not() {
        let content = parse(&format!("see {}\n\nor {}", mention(0), mention(1)));
        let known = Mention::Known {
            words: "#boats".into(),
            link: Some("there".into()),
            is_quiet: false,
        };
        let mentions = vec![known, Mention::Unknown("#secret".into())];
        let palette = testing::palette();
        let theme = testing::theme();
        let mut ui = testing::view(
            view(&content, &theme, &palette, mentions, false, |it| it),
            (600.0, 80.0),
        );
        let words = testing::words(&mut ui).concat();
        assert!(words.contains("see #boats") && words.contains("or #secret"));
        // On the mention in each of the two paragraphs.
        for y in [10.0, 45.0] {
            testing::click(&mut ui, 45.0, y);
        }
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["there"]);
    }

    #[test]
    fn the_hover_target_of_a_mention_follows_custom_spacing_and_line_height() {
        let content = parse(&format!("Hi\nPlease check with {}", mention(0)));
        let (theme, palette) = (testing::theme(), testing::palette());
        let mut metrics = typography::Settings::default();
        metrics.set(Field::MessageSize, 17.0);
        metrics.set(Field::MessageHeight, 1.8);
        metrics.set(Field::MessageSpacing, 0.2);
        let element = || {
            let who = Mention::Known {
                words: "@Noa".into(),
                link: None,
                is_quiet: true,
            };
            metrics.with(|| view(&content, &theme, &palette, vec![who], false, |uri| uri))
        };
        let size = (540.0, 140.0);
        let mut ui = testing::view(element(), size);
        let bounds = ui.find("Hi\nPlease check with @Noa").unwrap().bounds();
        let point = (
            bounds.x + bounds.width - 12.0,
            bounds.y + bounds.height - 8.0,
        );
        let interaction = testing::interaction(element(), size, point);
        assert_eq!(interaction, iced::mouse::Interaction::Pointer);
    }

    #[test]
    fn a_name_is_highlighted_under_the_pointer_with_or_without_a_link() {
        let content = parse(&format!("{} and more", mention(0)));
        let theme = testing::theme();
        let palette = testing::palette();
        const SIZE: (f32, f32) = (400.0, 40.0);
        for (link, is_quiet) in [(Some("there".into()), false), (None, false), (None, true)] {
            let words = "@night watch".to_owned();
            let name = Mention::Known {
                words,
                link,
                is_quiet,
            };
            let element = || {
                view(
                    &content,
                    &theme,
                    &palette,
                    vec![name.clone()],
                    false,
                    |it| it,
                )
            };
            let draw = |at| testing::picture(element(), SIZE, Some(at), &theme, 1.0).pixels;
            let (on, beside) = ((20.0, 10.0), (390.0, 35.0));
            assert_ne!(draw(on), draw(beside));
            let interaction = testing::interaction(element(), SIZE, on);
            assert_eq!(interaction, iced::mouse::Interaction::Pointer);
        }
    }

    #[test]
    fn code_has_the_colors_of_its_theme_and_can_be_dimmed() {
        let content = parse("`plain` and [`link`](https://a.example)\n\n```\nwords\n```");
        let default = testing::theme();
        for published in &theme::code::PUBLISHED {
            let scheme = theme::scheme::DARK.clone();
            let theme = Theme::from(&scheme.with_code(published.into()));
            let colors = |is_dim| {
                let viewer = Viewer {
                    theme: theme::markdown(&theme),
                    is_large: false,
                    mentions: Vec::new(),
                    palette: None,
                    rust: None,
                    is_dim,
                };
                let [markdown::Item::Paragraph(text), _] = content.parsed.items() else {
                    panic!("a paragraph above a block");
                };
                let (spans, _) = viewer.spans(settings(&theme), text, viewer.line());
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
            assert_ne!(theme.code.base, default.code.base, "{name}");
            let [plain, link, block] = colors(false);
            assert_eq!([plain, block], [code; 2], "{name}");
            for (dim, full) in colors(true).into_iter().zip([plain, link, block]) {
                assert!((dim.a - full.a * theme::DIM).abs() < 0.01, "{name}");
                assert_eq!((dim.r, dim.g, dim.b), (full.r, full.g, full.b), "{name}");
            }
        }
    }

    /// The words of the first block of a text, with their colors.
    fn colored(source: &str, palette: &Palette) -> Vec<(String, Option<iced::Color>)> {
        testing::load_highlighter();
        let content = parse(source);
        let markdown::Item::CodeBlock {
            language,
            code,
            lines,
        } = &content.parsed.items()[0]
        else {
            panic!("a block");
        };
        let rust = content.rust().unwrap();
        let drawn: Vec<Vec<Span<'_, Uri>>> = match rust.get(language.as_deref(), code) {
            Some(found) => found
                .iter()
                .map(|line| rust::spans(code, line, palette, font::MONO))
                .collect(),
            None => lines
                .iter()
                .map(|line| {
                    line.spans(
                        settings(&testing::theme()),
                        &testing::theme(),
                        &common::mark,
                    )
                })
                .map(|line| common::spans(&line, palette, font::MONO))
                .collect(),
        };
        let words = drawn.into_iter().flatten();
        words
            .map(|it| (it.text.trim().to_owned(), it.color))
            .collect()
    }

    /// At least one word of every kind that Rust code can have.
    const EVERY_KIND: &str = "```rust\n// comment\n#![allow(dead)]\n#[derive(Debug)]\npub struct Duck<'pond, T> { field: &'pond str, list: Vec<T> }\nconst MAX: u8 = 0;\nuse inner::Bill;\nimpl Pond {\n    fn name(&mut self, argument: Self) -> bool {\n        let local = \"string\\n\";\n        if local > 12 || true { log!(Mood::Sad(3), Mood::Happy, self.access, None) }\n        self.map(|it| it)\n    }\n}\n```";

    #[test]
    fn code_has_the_colors_that_the_makers_of_a_theme_gave_it() {
        use theme::code::Kind::*;

        let words = [
            ("// comment", Comment),
            ("#", Hash),
            ("[", Frame),
            ("allow", Attribute),
            ("derive", Attribute),
            ("Debug", Derived),
            ("pub", Pub),
            ("struct", Storage),
            ("Duck", Declared),
            ("<", Angle),
            ("'", Tick),
            ("pond", Lifetime),
            ("{", Punctuation),
            ("field", Field),
            (":", Colon),
            ("&", Borrow),
            ("str", Primitive),
            (",", Separator),
            ("Vec", Library),
            ("const", Const),
            ("MAX", Constant),
            ("=", Operator),
            ("use", Import),
            ("inner", Namespace),
            ("::", Path),
            ("impl", Keyword),
            ("Pond", Type),
            ("fn", Fn),
            ("name", Function),
            ("mut", Mut),
            ("self", Receiver),
            ("argument", Parameter),
            ("Self", SelfType),
            ("->", Arrow),
            ("let", Storage),
            ("local", Variable),
            ("\"", Quote),
            ("string", String),
            ("\\", Backslash),
            ("n", Escape),
            ("if", Control),
            ("||", Comparison),
            ("12", Number),
            ("true", Boolean),
            ("log!", Macro),
            ("Sad", Filled),
            ("Happy", Variant),
            ("access", Access),
            ("None", Prelude),
            ("|", Bar),
        ];
        for kind in theme::code::Kind::ALL {
            let is_there = words.iter().any(|it| it.1 == kind);
            // Kinds that Rust code never has.
            let is_elsewhere = matches!(kind, Plain | This | Radix | Invalid);
            assert_ne!(is_there, is_elsewhere, "{kind:?}");
        }
        let canard = theme::scheme::find("canard").unwrap();
        let built_in = theme::scheme::Family::ALL
            .into_iter()
            .flat_map(theme::scheme::Family::schemes)
            .filter_map(|scheme| Some((scheme.published()?, scheme.clone())));
        let separate = theme::code::PUBLISHED
            .iter()
            .map(|it| (it, canard.clone().with_code(it.into())));
        let mut count = 0;
        for (published, scheme) in built_in.chain(separate) {
            count += 1;
            let palette = Palette::from(&scheme);
            let drawn = colored(EVERY_KIND, &palette);
            for (word, kind) in words {
                let color = drawn.iter().find(|it| it.0 == word).expect(word).1;
                let color = color.unwrap().into_rgba8();
                let expected = iced::Color::from_packed_rgb8(published.color(kind).unwrap());
                assert_eq!(color, expected.into_rgba8(), "{word} in {}", scheme.id);
            }
        }
        assert_eq!(count, 23 + theme::code::PUBLISHED.len());
    }

    /// Published themes are checked against their source. The colors of
    /// Canard's own themes are only listed here. A `+` after the id means with
    /// a gradient.
    #[test]
    fn themes_without_makers_keep_the_colors_they_had() {
        type Row = (&'static [&'static str], [u32; 7], Option<u32>);
        /// The ids of the themes, the colors of keywords, functions, types,
        /// strings, values, comments and macros, and the color of `self`.
        const ROWS: &[Row] = &[
            (
                &["canard"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0x96979f, 0xd6aaff,
                ],
                None,
            ),
            (
                &["canard+"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xa1a2a9, 0xd6aaff,
                ],
                None,
            ),
            (
                &["ash"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xa8a8af, 0xd6aaff,
                ],
                None,
            ),
            (
                &["ash+"],
                [
                    0xff837f, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xc9cace, 0xd6aaff,
                ],
                None,
            ),
            (
                &["dark", "midnight", "midnight+"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0x8e8e97, 0xd6aaff,
                ],
                None,
            ),
            (
                &["dark+"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xa3a4ab, 0xd6aaff,
                ],
                None,
            ),
            (
                &["paper-dark", "paper-dark+"],
                [
                    0xb07396, 0x79a7ad, 0xd6a132, 0xa3b35f, 0xe0593f, 0x9a917c, 0x79a7ad,
                ],
                Some(0xe0593f),
            ),
            (
                &[
                    "icedcn-dark",
                    "icedcn-dark+",
                    "icedcn-darker",
                    "icedcn-darker+",
                ],
                [
                    0xb8bfc6, 0x9ecbff, 0xffffff, 0x85e89d, 0xffab70, 0xa1a1a1, 0x9ecbff,
                ],
                Some(0xf97583),
            ),
            (
                &["night-ferry", "juniper"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xa6a6ad, 0xd6aaff,
                ],
                None,
            ),
            (
                &["night-ferry+"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xc3c3c8, 0xd6aaff,
                ],
                None,
            ),
            (
                &["juniper+"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xbababf, 0xd6aaff,
                ],
                None,
            ),
            (
                &["embers", "cocoa"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0x9f9fa7, 0xd6aaff,
                ],
                None,
            ),
            (
                &["embers+"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xb5b5bb, 0xd6aaff,
                ],
                None,
            ),
            (
                &["cocoa+", "damson+"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xaeafb5, 0xd6aaff,
                ],
                None,
            ),
            (
                &["damson"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0x9d9da5, 0xd6aaff,
                ],
                None,
            ),
            (
                &["comet"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xaaaab1, 0xd6aaff,
                ],
                None,
            ),
            (
                &["comet+"],
                [
                    0xfe7674, 0xd6aaff, 0xfaaf5f, 0xa4d8ff, 0x7ebffe, 0xb3b3b9, 0xd6aaff,
                ],
                None,
            ),
            (
                &["light", "light+"],
                [
                    0xc2152c, 0x773ac1, 0x9b4805, 0x006c73, 0x1659b5, 0x62626c, 0x773ac1,
                ],
                None,
            ),
            (
                &["paper-light", "paper-light+"],
                [
                    0x5a5751, 0x1e5fa8, 0x2b2620, 0x216609, 0xa55000, 0x6a6760, 0x5c21a5,
                ],
                Some(0xbc3824),
            ),
            (
                &["icedcn-light"],
                [
                    0x6a6f75, 0x49709e, 0x000000, 0x027334, 0xa15c27, 0x707070, 0x49709e,
                ],
                Some(0xaf505a),
            ),
            (
                &["icedcn-light+"],
                [
                    0x676c72, 0x476d9a, 0x000000, 0x027334, 0x9c5926, 0x6d6d6d, 0x476d9a,
                ],
                Some(0xa94d57),
            ),
            (
                &["apricot", "shortbread+", "lagoon", "lilac", "lilac+"],
                [
                    0xc2152c, 0x773ac1, 0x9b4805, 0x006c73, 0x1659b5, 0x575760, 0x773ac1,
                ],
                None,
            ),
            (
                &["apricot+", "first-light+"],
                [
                    0xc2152c, 0x773ac1, 0x9b4805, 0x006c73, 0x1659b5, 0x54545d, 0x773ac1,
                ],
                None,
            ),
            (
                &["shortbread", "meadow"],
                [
                    0xc2152c, 0x773ac1, 0x9b4805, 0x006c73, 0x1659b5, 0x5c5d66, 0x773ac1,
                ],
                None,
            ),
            (
                &["meadow+", "first-light"],
                [
                    0xc2152c, 0x773ac1, 0x9b4805, 0x006c73, 0x1659b5, 0x595a63, 0x773ac1,
                ],
                None,
            ),
            (
                &["lagoon+"],
                [
                    0xc2152c, 0x773ac1, 0x9b4805, 0x006c73, 0x1659b5, 0x4f4f57, 0x773ac1,
                ],
                None,
            ),
        ];
        const RUST: &str = "```rust\n/*a*/ #[derive(Debug)] #[serde(b)] pub struct Duck<'c, T> { d: &'c str, e: Vec<T> }\nconst MAX: u8 = 1;\nimpl Duck { fn f(&mut self, g: Self) -> bool { let h = \"i\\n\"; if h != 'j' { k::l!(true) } Mood::Sad(self.m?).o(None) } }\n```";
        const PYTHON: &str = "```python\n# a\nclass Duck(Bird):\n    async def f(self, g: bool = True) -> str:\n        return f\"i\\n\" + print(MAX, 3.5, self.m) and 2\n```";
        let mut seen = Vec::new();
        for (names, parts, receiver) in ROWS {
            for name in *names {
                let id = name.trim_end_matches('+');
                let scheme = theme::scheme::find(id).unwrap();
                seen.push(id);
                let palette = Palette::from(&scheme.with_gradient(name.ends_with('+')));
                let [rust, python] = [RUST, PYTHON].map(|it| colored(it, &palette));
                let check = |words: &[(String, Option<iced::Color>)], listed: &str, expected| {
                    let expected: Option<u32> = expected;
                    for word in listed.split(' ') {
                        let color = words.iter().find(|it| it.0 == word).expect(word).1;
                        let is_near = match (color.map(iced::Color::into_rgba8), expected) {
                            (Some(color), Some(expected)) => expected.to_be_bytes()[1..]
                                .iter()
                                .zip(color)
                                .all(|(wanted, found)| wanted.abs_diff(found) <= 1),
                            (color, expected) => color.is_none() && expected.is_none(),
                        };
                        assert!(is_near, "{word} in {name}: {color:?}");
                    }
                };
                let [
                    keywords,
                    functions,
                    types,
                    strings,
                    values,
                    comments,
                    macros,
                ] = parts.map(Some);
                check(
                    &rust,
                    "pub struct & ' c str const u8 = impl fn mut Self bool let if != ?",
                    keywords,
                );
                check(&rust, "Vec f o", functions);
                check(&rust, "Debug Duck T k Mood Sad None", types);
                check(&rust, "\" i j", strings);
                check(&rust, "MAX 1 \\ n true", values);
                check(&rust, "/*a*/", comments);
                check(&rust, "derive serde l!", macros);
                check(&rust, "self", *receiver);
                check(&rust, "# { d : , ; g -> h :: . m )", None);
                check(&python, "class async def = return + and", keywords);
                check(&python, "f bool str print", functions);
                check(&python, "Duck Bird", types);
                check(&python, "\" i", strings);
                check(&python, "True \\ n 3 5 2", values);
                check(&python, "# a", comments);
                check(&python, "( self , g : -> MAX . m", None);
            }
        }
        for scheme in theme::scheme::Family::ALL
            .into_iter()
            .flat_map(theme::scheme::Family::schemes)
            .filter(|it| it.published().is_none() && !it.id.starts_with("classic-"))
        {
            let times = seen.iter().filter(|it| **it == scheme.id).count();
            assert_eq!(times, 2, "{}", scheme.id);
        }
    }

    #[test]
    fn code_in_other_languages_is_left_to_iced() {
        testing::load_highlighter();
        for source in [
            "```python\n# a\ndef b(c):\n    print(len(c), 'd', 1)\n```",
            "```js\nconst a = `b`; console.log(a)\n```",
            "```\nfn a() {}\n```",
        ] {
            assert_eq!(prepared(source), source);
            let content = parse(source);
            let markdown::Item::CodeBlock { language, code, .. } = &content.parsed.items()[0]
            else {
                panic!("a block");
            };
            let rust = content.rust().unwrap();
            assert!(rust.get(language.as_deref(), code).is_none());
        }
    }

    #[test]
    fn a_block_of_rust_keeps_its_height_when_the_highlighter_has_loaded() {
        const SIZE: (f32, f32) = (300.0, 200.0);
        const LONG: &str = "    let words = \"a line that is too long for the block and wraps\";";

        fn block<'a>(
            content: &'a Content,
            rust: Option<&'a rust::Blocks>,
            palette: &Palette,
        ) -> Element<'a, Uri> {
            let viewer = Viewer {
                theme: theme::markdown(&testing::theme()),
                is_large: false,
                mentions: Vec::new(),
                palette: Some(palette.clone()),
                rust,
                is_dim: false,
            };
            markdown::view_with(content.parsed.items(), settings(&viewer.theme), &viewer).boxed()
        }

        let content = parse(&format!("```rust\nfn a() {{\n\n{LONG}\n}}\n```"));
        let palette = testing::palette();
        let highlighted = content.rust();
        assert!(highlighted.is_some());
        let [loading, loaded] = [None, highlighted].map(|rust| {
            let mut ui = testing::view(block(&content, rust, &palette), SIZE);
            ["fn a() {", LONG, "}"].map(|line| ui.find(line).unwrap().bounds())
        });
        assert_eq!(loading, loaded);
        let [_, long, last] = loaded;
        assert!(long.height > last.height, "the long line wraps");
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
        // Quotes and list items also keep their line breaks.
        assert_eq!(prepared("> one\n> two"), "> one\\\n> two");
        assert_eq!(prepared("- one\n  two\n- three"), "- one\\\n  two\n- three");
    }
}
