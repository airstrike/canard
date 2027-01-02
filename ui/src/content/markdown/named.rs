//! A paragraph with mentions that are highlighted on hover.

use std::ops::Range;

use iced::advanced::text::{
    self, Decoration, Ellipsis, LineHeight, Paragraph as _, Shaping, Span, Wrapping,
};
use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, layout, renderer};
use iced::mouse::{self, Interaction};
use iced::widget::markdown::Uri;
use iced::{Em, Event, Length, Rectangle, Size, Vector, alignment, border, window};

use crate::{Element, Renderer, Theme, theme};

type Paragraph = <Renderer as text::Renderer>::Paragraph;

/// A text with mentions that fill with the accent color on hover. A laid out
/// text keeps its colors, so the hovered mention is drawn again on top of it.
/// That way nothing moves, and the text selection stays.
pub(super) struct Named<'a> {
    pub(super) content: Element<'a, Uri>,
    /// The spans of `content`, and the ranges of those that are mentions.
    pub(super) spans: Vec<Span<'static, Uri>>,
    pub(super) names: Vec<Range<usize>>,
    pub(super) size: f32,
    pub(super) line: LineHeight,
    pub(super) spacing: Em,
}

#[derive(Default)]
struct State {
    /// The size that was available for the text in the last layout.
    bounds: Size,
    /// The same text without colors, laid out when a mention is first hovered.
    paragraph: Option<Paragraph>,
    /// The index of the hovered mention.
    hovered: Option<usize>,
}

impl Named<'_> {
    fn paragraph(&self, bounds: Size, renderer: &Renderer) -> Paragraph {
        use text::Renderer as _;

        let spans = self.spans.iter().cloned();
        let spans: Vec<_> = spans
            .map(|span| Span {
                color: None,
                ..span
            })
            .collect();
        Paragraph::with_spans(text::Text {
            content: spans.as_slice(),
            bounds,
            size: self.size.into(),
            line_height: self.line,
            font: renderer.font(),
            align_x: text::Alignment::Default,
            align_y: alignment::Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::default(),
            ellipsis: Ellipsis::default(),
            letter_spacing: self.spacing.into(),
            font_features: Vec::new(),
            font_variations: Vec::new(),
            weight: None,
            hint_factor: renderer.hint_factor(),
        })
    }
}

impl Meta for Named<'_> {}

impl Widget<Uri, Theme, Renderer> for Named<'_> {
    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.content.layout(&mut tree.children[0], renderer, limits);
        tree.size = tree.children[0].size;
        let state = tree.state.downcast_mut::<State>();
        state.bounds = limits.bounds();
        // The text may have changed.
        state.paragraph = state
            .hovered
            .map(|_| self.paragraph(state.bounds, renderer));
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use text::Renderer as _;

        for (layout, tree) in layout.iter(&tree.children) {
            self.content
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
        let state = tree.state.downcast_ref::<State>();
        let name = state.hovered.and_then(|it| self.names.get(it));
        let (Some(paragraph), Some(name)) = (&state.paragraph, name) else {
            return;
        };
        let (fill, color) = theme::mention::hovered(theme);
        let (fill, color) = (iced::Color::from(fill), iced::Color::from(color));
        let at = layout.position();
        let offset = Vector::new(at.x, at.y);
        for index in name.clone() {
            let Some(span) = self.spans.get(index) else {
                continue;
            };
            let regions = paragraph.span_bounds(index);
            for (line, region) in regions.iter().enumerate() {
                let (starts, ends) = (line == 0, line + 1 == regions.len());
                let left = if starts { span.padding.left } else { 0.0 };
                let right = if ends { span.padding.right } else { 0.0 };
                let pill = Rectangle {
                    x: region.x - left,
                    width: region.width + left + right,
                    ..*region
                } + offset;
                let Some(seen) = pill.intersection(viewport) else {
                    continue;
                };
                let round = |is_end: bool| if is_end { super::ROUND } else { 0.0 };
                let radius = border::Radius {
                    top_left: round(starts),
                    bottom_left: round(starts),
                    top_right: round(ends),
                    bottom_right: round(ends),
                };
                // In a layer of its own, so that it covers the text below.
                renderer.with_layer(seen, |renderer| {
                    let quad = renderer::Quad {
                        bounds: pill,
                        border: border::rounded(radius),
                        ..renderer::Quad::default()
                    };
                    renderer.fill_quad(quad, fill);
                    renderer.fill_paragraph(paragraph, at, color, seen);
                    for line in paragraph.decoration_bounds(index, Decoration::Underline) {
                        let quad = renderer::Quad {
                            bounds: line + offset,
                            ..renderer::Quad::default()
                        };
                        renderer.fill_quad(quad, color);
                    }
                });
            }
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for (layout, tree) in layout.iter_mut(&mut tree.children) {
            self.content
                .operate(tree, layout, viewport, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Uri>,
        viewport: &Rectangle,
    ) {
        for (layout, tree) in layout.iter_mut(&mut tree.children) {
            self.content
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        }
        let is_drawn = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if !is_drawn && !matches!(event, Event::Mouse(_)) {
            return;
        }
        let at = cursor.position_in(layout.bounds());
        let at = at.filter(|_| cursor.is_over(*viewport));
        let state = tree.state.downcast_mut::<State>();
        let hovered = at.and_then(|at| {
            let bounds = state.bounds;
            let paragraph = state
                .paragraph
                .get_or_insert_with(|| self.paragraph(bounds, renderer));
            let span = paragraph.hit_span(at)?;
            self.names.iter().position(|name| name.contains(&span))
        });
        if state.hovered != hovered {
            state.hovered = hovered;
            if !is_drawn {
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> Interaction {
        if tree.state.downcast_ref::<State>().hovered.is_some() {
            return Interaction::Pointer;
        }
        let places = layout.iter(&tree.children);
        places
            .map(|(layout, tree)| {
                self.content
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }
}
