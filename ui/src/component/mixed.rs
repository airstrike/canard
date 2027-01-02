//! A single line of text that can contain emoji and Markdown.

use std::borrow::Cow;

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{self, Decoration, LineHeight, Paragraph as _, Span};
use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Text, Widget, layout, renderer};
use iced::{Color, Event, Fill, Font, Length, Pixels, Point, Rectangle, Shrink, Size, Vector};
use iced::{alignment, mouse};
use icedcn::Weight;

use super::emoji::{self, Run};
use super::text::own;
use super::{Tone, View};
use crate::Element;
use crate::content::markdown::Uri;
use crate::{Renderer, Theme, font, theme};

const ELLIPSIS: &str = "\u{2026}";

/// A single line of text that a user wrote, which can contain emoji or
/// Markdown. It has the height and the baseline of plain text, whatever it
/// contains, and ends in an ellipsis if it doesn't fit.
///
/// Rich text in iced drops the ellipsis and moves its baseline with the tallest
/// font of a line, so this widget does its own layout.
pub(super) struct Mixed<'a, Message> {
    parts: Vec<Span<'static, Uri>>,
    size: f32,
    font: Font,
    tone: Tone,
    /// Whether it is only as wide as its text.
    is_snug: bool,
    on_link: Option<Box<dyn Fn(Uri) -> Message + 'a>>,
}

/// Show `content` on one line across the available width.
pub(super) fn mixed<'a, Message: 'a>(
    content: Cow<'a, str>,
    size: f32,
    weight: Weight,
    tone: Tone,
) -> View<'a, Message> {
    words(&content, size, weight, tone).into()
}

/// [`mixed`], but only as wide as its text.
pub(super) fn phrase<'a, Message: 'a>(
    content: Cow<'a, str>,
    size: f32,
    weight: Weight,
    tone: Tone,
) -> View<'a, Message> {
    let mut words = words(&content, size, weight, tone);
    words.is_snug = true;
    words.into()
}

fn words<'a, Message>(content: &str, size: f32, weight: Weight, tone: Tone) -> Mixed<'a, Message> {
    Mixed::new(spans(content, size), size, weight, tone)
}

/// The spans of a text at this size, with the emoji in their own font.
pub(super) fn spans(content: &str, size: f32) -> Vec<Span<'static, Uri>> {
    let line = LineHeight::Absolute(Pixels(theme::interface(size) * theme::LEADING));
    emoji::runs(content)
        .into_iter()
        .map(|run| match run {
            Run::Words(words) => Span::new(words.to_owned()),
            Run::Emoji(emoji, face) => Span::new(emoji.to_owned())
                .font(face)
                .letter_spacing(0)
                .size(emoji::Size::Text.pixels())
                .line_height(line),
        })
        .collect()
}

impl<'a, Message> Mixed<'a, Message> {
    pub(super) fn new(
        mut parts: Vec<Span<'static, Uri>>,
        size: f32,
        weight: Weight,
        tone: Tone,
    ) -> Self {
        for part in &mut parts {
            // Replace line breaks, since each would start a new line.
            if part.text.contains(['\n', '\r']) {
                part.text = part.text.replace(['\n', '\r'], " ").into();
            }
        }
        Self {
            parts,
            size: theme::interface(size),
            font: Font {
                weight: super::text::weight(weight).into(),
                ..font::UI
            },
            tone,
            is_snug: false,
            on_link: None,
        }
    }

    /// Publish the message of `on_link` when a link is pressed. A press on a
    /// line that is cut off is captured as well, so that the widget around it
    /// can show the full text.
    pub(super) fn on_link(mut self, on_link: impl Fn(Uri) -> Message + 'a) -> Self {
        self.on_link = Some(Box::new(on_link));
        self
    }
}

/// A finished layout of the line, and the input it was made from.
struct Line {
    parts: Vec<Span<'static, Uri>>,
    width: f32,
    /// The spans that are visible after the line was cut.
    shown: Vec<Span<'static, Uri>>,
    is_cut: bool,
    paragraph: Paragraph,
    /// How far to move the text down, so that its baseline is the same as in a
    /// line without emoji.
    drop: f32,
}

impl Line {
    /// The link at a point of the line.
    fn link(&self, point: Point) -> Option<&Uri> {
        let index = self
            .paragraph
            .hit_span(point - Vector::new(0.0, self.drop))?;
        self.shown.get(index)?.link.as_ref()
    }
}

#[derive(Default)]
struct State {
    line: Option<Line>,
    /// The link that the mouse button was pressed on.
    pressed: Option<Uri>,
}

impl<Message> Mixed<'_, Message> {
    fn height(&self) -> f32 {
        self.size * theme::LEADING
    }

    fn format<Content>(&self, content: Content, hint_factor: Option<f32>) -> Text<Content> {
        Text {
            content,
            bounds: Size::new(f32::INFINITY, self.height()),
            size: Pixels(self.size),
            line_height: LineHeight::Absolute(Pixels(self.height())),
            font: self.font,
            align_x: text::Alignment::Default,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
            ellipsis: text::Ellipsis::None,
            letter_spacing: theme::TRACKING.into(),
            font_features: Vec::new(),
            font_variations: Vec::new(),
            weight: None,
            hint_factor,
        }
    }

    fn shape(&self, parts: &[Span<'static, Uri>], hint_factor: Option<f32>) -> Paragraph {
        Paragraph::with_spans(self.format(parts, hint_factor))
    }

    /// Lay the line out, and cut it if it is wider than `width`.
    fn line(&self, width: f32, hint_factor: Option<f32>) -> Line {
        let whole = self.shape(&self.parts, hint_factor);
        let is_cut = whole.min_bounds().width > width;
        let (shown, paragraph) = if is_cut {
            let ellipsis = self.shape(&[Span::new(ELLIPSIS)], hint_factor);
            let room = width - ellipsis.min_bounds().width;
            let shown = cut(&self.parts, &whole, room);
            let paragraph = self.shape(&shown, hint_factor);
            (shown, paragraph)
        } else {
            (self.parts.clone(), whole)
        };
        let words = Paragraph::with_text(self.format("x", hint_factor));
        Line {
            drop: baseline(&words) - baseline(&paragraph),
            parts: self.parts.clone(),
            width,
            shown,
            is_cut,
            paragraph,
        }
    }
}

/// The spans of a `line` that fit into `room`, and an ellipsis. Inline code is
/// either shown completely or left out. It is only cut if nothing is before it.
fn cut(parts: &[Span<'static, Uri>], line: &Paragraph, room: f32) -> Vec<Span<'static, Uri>> {
    let mut left = end_within(line, room);
    let mut shown: Vec<Span<'static, Uri>> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let is_code = part.highlight.is_some();
        // The background of code extends past its last letter.
        let end = line
            .span_bounds(index)
            .last()
            .map_or(0.0, |bounds| bounds.x + bounds.width + part.padding.right);
        if left >= part.text.len() && (!is_code || end <= room) {
            left -= part.text.len();
            shown.push(part.clone());
            continue;
        }
        let is_first = shown.iter().all(|part| part.text.trim().is_empty());
        let mut words = part.text[..left.min(part.text.len())].trim_end().to_owned();
        if is_code && is_first && !words.is_empty() {
            words.push_str(ELLIPSIS);
            shown.push(Span {
                text: words.into(),
                ..part.clone()
            });
            return shown;
        }
        if !is_code && !words.is_empty() {
            shown.push(Span {
                text: words.into(),
                ..part.clone()
            });
        }
        break;
    }
    // Remove spaces before the ellipsis.
    while let Some(last) = shown.last_mut() {
        if last.text.trim().is_empty() {
            shown.pop();
        } else {
            if last.highlight.is_none() {
                last.text = last.text.trim_end().to_owned().into();
            }
            break;
        }
    }
    shown.push(Span::new(ELLIPSIS));
    shown
}

/// Whether two texts look the same. Their links can differ.
fn looks_like(one: &[Span<'static, Uri>], other: &[Span<'static, Uri>]) -> bool {
    one.len() == other.len()
        && one
            .iter()
            .zip(other)
            .all(|(one, other)| one == other && one.highlight == other.highlight)
}

/// The distance from the top of a line to its baseline.
fn baseline(line: &Paragraph) -> f32 {
    let scale = line.hint_factor().unwrap_or(1.0);
    line.buffer()
        .layout_runs()
        .next()
        .map_or(0.0, |run| run.line_y / scale)
}

/// The byte index at which to cut the text to fit into `room`.
fn end_within(line: &Paragraph, room: f32) -> usize {
    let scale = line.hint_factor().unwrap_or(1.0);
    let Some(run) = line.buffer().layout_runs().next() else {
        return 0;
    };
    // An emoji without a glyph of its own consists of several glyphs with the
    // same byte range in the text. Keep or cut them together.
    run.glyphs
        .chunk_by(|one, next| one.start == next.start)
        .take_while(|glyphs| {
            glyphs
                .iter()
                .all(|glyph| (glyph.x + glyph.w) / scale <= room)
        })
        .last()
        .and_then(|glyphs| glyphs.last())
        .map_or(0, |glyph| glyph.end)
}

impl<'a, Message: 'a> From<Mixed<'a, Message>> for View<'a, Message> {
    fn from(line: Mixed<'a, Message>) -> Self {
        let line: Element<'a, Message> = crate::Widget::boxed(line);
        line.into()
    }
}

impl<Message> Meta for Mixed<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Mixed<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        let width = if self.is_snug { own() } else { Fill };
        Size::new(width, Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.font.family = text::Renderer::font(renderer).family;
        let line = &mut tree.state.downcast_mut::<State>().line;
        let height = self.height();
        let width = if self.is_snug { own() } else { Fill };
        tree.size = layout::sized(limits, width, Shrink, |limits| {
            let width = limits.bounds().width;
            let hint_factor = renderer.hint_factor();
            let is_current = line.as_ref().is_some_and(|line| {
                let format = self.format((), hint_factor);
                looks_like(&line.parts, &self.parts)
                    && line.width == width
                    && line.paragraph.compare(format) == text::Difference::None
            });
            if !is_current {
                *line = Some(self.line(width, hint_factor));
            }
            let words = line.as_ref().filter(|_| self.is_snug);
            let width = words.map_or(0.0, |line| line.paragraph.min_bounds().width.ceil());
            Size::new(width, height)
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let Some(on_link) = &self.on_link else {
            return;
        };
        let State { line, pressed } = tree.state.downcast_mut::<State>();
        let Some(line) = line else {
            return;
        };
        let point = cursor.position_in(layout.bounds());
        let link = point.and_then(|point| line.link(point));
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                *pressed = link.cloned();
                if point.is_some() && link.is_none() && line.is_cut {
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let pressed = pressed.take();
                if let Some(link) = link.filter(|link| pressed.as_ref() == Some(*link)) {
                    shell.publish(on_link(link.clone()));
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let line = tree.state.downcast_ref::<State>().line.as_ref();
        let leads_on = |line: &Line, point| line.is_cut || line.link(point).is_some();
        match (line, cursor.position_in(layout.bounds())) {
            (Some(line), Some(point)) if self.on_link.is_some() && leads_on(line, point) => {
                mouse::Interaction::Pointer
            }
            _ => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(line) = &tree.state.downcast_ref::<State>().line else {
            return;
        };
        let color = self
            .tone
            .color(theme)
            .map_or(defaults.text_color, Color::from);
        let position: Point = layout.position() + Vector::new(0.0, line.drop);
        let offset = position - Point::ORIGIN;
        for (index, part) in line.shown.iter().enumerate() {
            let Some(highlight) = &part.highlight else {
                continue;
            };
            for bounds in line.paragraph.span_bounds(index) {
                let quad = renderer::Quad {
                    bounds: bounds.expand(part.padding) + offset,
                    border: highlight.border,
                    ..renderer::Quad::default()
                };
                renderer.fill_quad(quad, highlight.background.clone());
            }
        }
        text::Renderer::fill_paragraph(renderer, &line.paragraph, position, color, *viewport);
        for (index, part) in line.shown.iter().enumerate() {
            if !part.strikethrough {
                continue;
            }
            let marks = line
                .paragraph
                .decoration_bounds(index, Decoration::Strikethrough);
            for bounds in marks {
                let quad = renderer::Quad {
                    bounds: bounds + offset,
                    ..renderer::Quad::default()
                };
                renderer.fill_quad(quad, part.color.unwrap_or(color));
            }
        }
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout,
        _viewport: &Rectangle,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let mut words: String = self.parts.iter().map(|part| part.text.as_ref()).collect();
        operation.text(None, layout.bounds(), &mut words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "Support copying HTML and plain text together, and pictures as well";

    fn title(content: &str) -> Mixed<'_, ()> {
        // Renderers share their fonts, which are loaded once a view is built.
        drop(crate::testing::view::<()>(
            crate::Widget::boxed(crate::layout::space()),
            (1.0, 1.0),
        ));
        words(content, theme::TEXT_POST, Weight::Semibold, Tone::Body)
    }

    /// A line at each size in use: for replies, topic names and previews, rows,
    /// headers and titles.
    fn lines(content: &str) -> impl Iterator<Item = Mixed<'_, ()>> {
        [
            theme::TEXT_LABEL,
            theme::TEXT_BASE,
            theme::TEXT_BODY,
            theme::TEXT_LARGE,
            theme::TEXT_POST,
        ]
        .into_iter()
        .map(move |size| words(content, size, Weight::Semibold, Tone::Body))
    }

    fn shown(line: &Line) -> String {
        let runs = line.paragraph.buffer().layout_runs();
        let lines: Vec<&str> = runs.map(|run| run.text).collect();
        assert_eq!(lines.len(), 1, "a line does not wrap");
        lines[0].to_owned()
    }

    #[test]
    fn changing_the_interface_weight_leaves_emoji_in_their_own_font() {
        use crate::font::typography::{Field, Settings};

        let mut settings = Settings::default();
        settings.set(Field::InterfaceWeight, 700.0);
        let label =
            settings.with(|| words::<()>("Hello 🦆", theme::TEXT_BODY, Weight::Medium, Tone::Body));
        assert_eq!(label.font.weight, iced::font::Weight::Bold);
        assert_eq!(label.parts[0].font, None);
        assert_eq!(label.parts[1].font, Some(font::EMOJI));
    }

    #[test]
    fn adjacent_keycaps_flags_and_hands_use_the_same_font_as_hearts() {
        let content = "❤❤️1️⃣🇵🇹👍🏽";
        let line = title(content).line(200.0, None);
        assert_eq!(shown(&line), content);
        let run = line.paragraph.buffer().layout_runs().next().unwrap();
        let [heart, colored, keycap, flag, hand] = run.glyphs else {
            panic!("one glyph for each of the five emoji: {:?}", run.glyphs);
        };
        assert_eq!(heart.font_id, colored.font_id);
        assert_eq!(heart.glyph_id, colored.glyph_id);
        for glyph in [keycap, flag, hand] {
            assert_eq!(heart.font_id, glyph.font_id);
            assert_ne!(glyph.glyph_id, 0);
        }
    }

    #[test]
    fn a_line_with_an_emoji_ends_in_an_ellipsis_within_its_width() {
        for content in [
            format!("\u{1F980} {LONG}"),
            format!("Ho \u{2764}\u{FE0F} {LONG}"),
            format!("{LONG} \u{1F389}"),
            format!("{}\n{LONG}", "\u{1F1F5}\u{1F1F9}".repeat(30)),
        ] {
            for text in lines(&content) {
                for width in [40.0, 200.0, 333.3] {
                    let line = text.line(width, None);
                    let used = line.paragraph.min_bounds().width;
                    let shown = shown(&line);
                    let size = text.size;
                    assert!(used <= width, "{used} of {width} at {size}: {shown}");
                    let start = shown.strip_suffix(ELLIPSIS).expect("it is cut");
                    assert!(content.starts_with(start), "{shown}");
                }
            }
        }
    }

    /// A grapheme must stay together whether it shapes as one glyph or several.
    #[test]
    fn an_emoji_of_several_characters_is_cut_as_a_whole() {
        for emoji in [
            "\u{1F1FD}\u{1F1FD}",
            "\u{1F986}\u{200D}\u{1F680}",
            "\u{1F1F5}\u{1F1F9}",
            "1️⃣",
            "🫱🏽‍🫲🏿",
            "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}",
        ] {
            let content = emoji.repeat(30);
            for text in lines(&content) {
                for width in (30..240).step_by(7) {
                    let width = width as f32;
                    let line = text.line(width, None);
                    let used = line.paragraph.min_bounds().width;
                    let shown = shown(&line);
                    let size = text.size;
                    assert!(used <= width, "{used} of {width} at {size}: {shown}");
                    let start = shown.strip_suffix(ELLIPSIS).expect("it is cut");
                    assert!(start.replace(emoji, "").is_empty(), "{width}: {shown}");
                }
            }
        }
    }

    #[test]
    fn a_line_that_fits_is_whole() {
        let line = title("Ferry \u{1F6A2} times").line(400.0, None);
        assert_eq!(shown(&line), "Ferry \u{1F6A2} times");
    }

    #[test]
    fn words_stand_on_the_same_line_with_and_without_an_emoji() {
        for text in lines("Ferry \u{1F6A2} times") {
            let plain = Paragraph::with_text(text.format("Ferry times", None));
            let line = text.line(400.0, None);
            let stands = baseline(&line.paragraph) + line.drop;
            assert!((stands - baseline(&plain)).abs() < 0.01);
        }
    }

    fn description(source: &str) -> Mixed<'static, ()> {
        drop(title(""));
        let parts = crate::content::markdown::parts(source, &crate::testing::theme());
        Mixed::new(parts, theme::TEXT_BASE, Weight::Normal, Tone::Muted)
    }

    /// The inline code that is visible in a description, for each width of the
    /// line.
    fn cuts(source: &str) -> Vec<(String, Vec<String>)> {
        let text = description(source);
        let widths = (20..400).step_by(3);
        let cuts = widths.map(|width| {
            let line = text.line(width as f32, None);
            for (index, part) in line.shown.iter().enumerate() {
                for bounds in line.paragraph.span_bounds(index) {
                    let end = bounds.x + bounds.width + part.padding.right;
                    assert!(end <= width as f32 + 0.01, "{width}: {}", part.text);
                }
            }
            let code = line.shown.iter().filter(|part| part.highlight.is_some());
            let code = code.map(|part| part.text.to_string()).collect();
            (shown(&line), code)
        });
        cuts.collect()
    }

    #[test]
    fn code_is_shown_whole_or_not_at_all() {
        let cuts = cuts("Quick chats about `iced widgets` with others");
        assert!(
            cuts.iter()
                .any(|(words, _)| words == "Quick chats about\u{2026}")
        );
        for (words, code) in &cuts {
            let is_whole = words.contains("iced widgets");
            assert_eq!(is_whole, code == &["iced widgets"], "{words}");
            assert_eq!(!is_whole, code.is_empty(), "{words}");
        }
    }

    #[test]
    fn code_that_starts_a_line_is_shortened() {
        let cuts = cuts("`cargo update --precise` moves one crate");
        assert!(
            cuts.iter()
                .any(|(_, code)| code == &["cargo update\u{2026}"])
        );
        assert!(cuts.iter().all(|(_, code)| code != &["\u{2026}"]));
    }

    #[test]
    fn a_description_loses_its_blocks_and_keeps_what_is_not_markdown() {
        for (source, words) in [
            (
                "# Boats\nand *more*\n\n- one\n- `two`",
                "Boats and more one two",
            ),
            ("An `unclosed tick", "An `unclosed tick"),
            (
                "~~Old~~ [new](https://a.example) \u{1F6A2}",
                "Old new \u{1F6A2}",
            ),
        ] {
            let line = description(source).line(900.0, None);
            assert_eq!(shown(&line), words);
        }
    }

    #[test]
    fn code_stands_on_the_line_of_the_words() {
        let mixed = description("about `iced` here").line(400.0, None);
        let plain = description("about iced here").line(400.0, None);
        assert!(
            (baseline(&mixed.paragraph) + mixed.drop - baseline(&plain.paragraph)).abs() < 0.01
        );
    }
}
