//! The round badge with the number of unread messages.

use std::sync::LazyLock;

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::svg::{self, Handle, Svg};
use iced::advanced::text::{self, LineHeight, Paragraph as _};
use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Text, Widget, layout, renderer};
use iced::{Color, Font, Length, Point, Rectangle, Size, alignment, mouse};
use icedcn::Weight;
use icedcn::theme::container::Style;

use crate::component::text::weight;
use crate::{Renderer, Theme, font, theme};

/// The width and the height of the circle.
const SIZE: f32 = 16.0;
/// The largest number that is shown. Above it, there is an infinity symbol.
const MAX: usize = 99;

/// The infinity symbol. It is as large as the circle, and as heavy as the
/// numbers. Not every font has one.
static INFINITY: LazyLock<Handle> = LazyLock::new(|| {
    Handle::from_memory(include_bytes!("../../../assets/unread/infinity.svg").as_slice())
});

/// A circle that has the same size for every number. The number is drawn over
/// it and has no effect on the layout.
pub(super) struct Badge {
    count: usize,
    style: fn(&Theme) -> Style,
}

impl Badge {
    pub(super) fn new(count: usize, style: fn(&Theme) -> Style) -> Self {
        Self { count, style }
    }

    /// The number in the interface font, with text small enough for its corners
    /// to stay inside the circle.
    fn number(&self, renderer: &Renderer) -> Paragraph {
        /// The widest that a number can be.
        const ROOM: f32 = 12.5;

        let font = Font {
            family: text::Renderer::font(renderer).family,
            weight: weight(Weight::Bold).into(),
            ..font::UI
        };
        let words = self.count.to_string();
        let shape = |size: f32| {
            Paragraph::with_text(Text {
                content: words.as_str(),
                bounds: Size::INFINITE,
                size: size.into(),
                line_height: LineHeight::Relative(1.0),
                font,
                align_x: text::Alignment::Default,
                align_y: alignment::Vertical::Top,
                shaping: text::Shaping::Basic,
                wrapping: text::Wrapping::None,
                ellipsis: text::Ellipsis::None,
                letter_spacing: theme::TRACKING.into(),
                font_features: Vec::new(),
                font_variations: Vec::new(),
                weight: None,
                hint_factor: None,
            })
        };
        let number = shape(theme::TEXT_TINY);
        let width = number.min_bounds().width;
        if width > ROOM {
            shape(theme::TEXT_TINY * ROOM / width)
        } else {
            number
        }
    }
}

impl Meta for Badge {}

impl<Message> Widget<Message, Theme, Renderer> for Badge {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Option<Paragraph>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(None::<Paragraph>)
    }

    fn size(&self) -> Size<Length> {
        Size::new(SIZE.into(), SIZE.into())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let number = (self.count <= MAX).then(|| self.number(renderer));
        *tree.state.downcast_mut::<Option<Paragraph>>() = number;
        tree.size = layout::atomic(limits, SIZE, SIZE);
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
        /// The height of a digit, as a part of the text size. It is about the
        /// same in every font, unlike the space above and below.
        const DIGIT: f32 = 0.7;

        // On a fraction of a pixel, the circle would be blurred and look oval.
        let scale = renderer.scale().map_or(1.0, renderer::Scale::total);
        let whole = |place: f32| (place * scale).round() / scale;
        let corner = layout.position();
        let bounds = Rectangle {
            x: whole(corner.x),
            y: whole(corner.y),
            width: SIZE,
            height: SIZE,
        };

        let style = (self.style)(theme);
        let color: Color = style.text_color.map_or(defaults.text_color, Into::into);
        if let Some(fill) = style.background {
            let quad = renderer::Quad {
                bounds,
                border: style.border.into(),
                ..renderer::Quad::default()
            };
            renderer.fill_quad(quad, fill);
        }
        let Some(number) = tree.state.downcast_ref::<Option<Paragraph>>() else {
            let symbol = Svg::new(INFINITY.clone()).color(color).opacity(color.a);
            svg::Renderer::draw_svg(renderer, symbol, bounds, *viewport);
            return;
        };
        let mut lines = number.buffer().layout_runs();
        let baseline = lines.next().map_or(0.0, |line| line.line_y);
        let bottom = bounds.y + (SIZE + DIGIT * number.size().0) / 2.0;
        let start = Point::new(
            bounds.x + (SIZE - number.min_bounds().width) / 2.0,
            // The renderer rounds both, so round them here in the same way.
            whole(bottom) - whole(baseline),
        );
        text::Renderer::fill_paragraph(renderer, number, start, color, *viewport);
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout,
        _viewport: &Rectangle,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let mut words = if self.count > MAX {
            "\u{221e}".to_owned()
        } else {
            self.count.to_string()
        };
        operation.text(None, layout.bounds(), &mut words);
    }
}
