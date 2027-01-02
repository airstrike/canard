//! A grid of emoji in sections. Only the visible ones are drawn.

use std::ops::Range;
use std::rc::Rc;

use iced::advanced::text::{self, Text};
use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, image, layout, renderer};
use iced::alignment;
use iced::{Color, Event, Font, Length, Pixels, Point, Rectangle, Vector, border, mouse, window};

use super::picker::{Choice, Section};
use super::{Size, Symbol};
use crate::component::Tone;
use crate::{Renderer, Theme, theme};

/// The width and height of the cell around an emoji.
const CELL: f32 = 31.0;
const COLUMNS: usize = 10;
/// The space for the scrollbar.
const BAR: f32 = 10.0;
/// The height of a heading.
const TITLE: f32 = 28.0;

pub(super) const WIDTH: f32 = COLUMNS as f32 * CELL + BAR;

pub(super) struct Grid<'a, Message> {
    pub sections: Rc<[Section<'a>]>,
    pub title_size: f32,
    pub title_weight: iced::font::Weight,
    pub hovered: Option<usize>,
    pub on_hover: Rc<dyn Fn(Option<usize>) -> Message + 'a>,
    pub on_select: Rc<dyn Fn(usize) -> Message + 'a>,
}

/// A section of the grid, and its position.
struct Part<'a> {
    title: &'a str,
    choices: &'a [Choice<'a>],
    /// The index of its first emoji among those of all sections.
    first: usize,
    top: f32,
    /// The top of its first row of emoji, below the heading.
    start: f32,
}

impl Part<'_> {
    fn bottom(&self) -> f32 {
        self.start + self.choices.len().div_ceil(COLUMNS) as f32 * CELL
    }

    /// The indices of its emoji that are at least partly between two heights.
    fn between(&self, top: f32, bottom: f32) -> Range<usize> {
        let row = |y: f32| ((y - self.start) / CELL).max(0.0);
        let first = row(top).floor() as usize * COLUMNS;
        let end = row(bottom).ceil() as usize * COLUMNS;
        first.min(self.choices.len())..end.min(self.choices.len())
    }

    /// The cell of the emoji at this index.
    fn cell(&self, index: usize) -> Rectangle {
        let (row, column) = (index / COLUMNS, index % COLUMNS);
        Rectangle {
            x: column as f32 * CELL,
            y: self.start + row as f32 * CELL,
            width: CELL,
            height: CELL,
        }
    }

    /// The index of the emoji at a point.
    fn at(&self, point: Point) -> Option<usize> {
        let column = (point.x / CELL).floor();
        let row = ((point.y - self.start) / CELL).floor();
        if row < 0.0 || !(0.0..COLUMNS as f32).contains(&column) {
            return None;
        }
        let index = row as usize * COLUMNS + column as usize;
        (index < self.choices.len()).then_some(index)
    }
}

impl<Message> Grid<'_, Message> {
    fn parts(&self) -> impl Iterator<Item = Part<'_>> {
        let sections = self.sections.iter();
        sections.scan((0, 0.0), |(first, top), section| {
            let title = if section.title.is_empty() { 0.0 } else { TITLE };
            let part = Part {
                title: section.title,
                choices: &section.choices,
                first: *first,
                top: *top,
                start: *top + title,
            };
            *first += section.choices.len();
            *top = part.bottom();
            Some(part)
        })
    }

    /// The visible sections, each with the indices of its visible emoji.
    fn seen(
        &self,
        bounds: Rectangle,
        viewport: &Rectangle,
    ) -> impl Iterator<Item = (Part<'_>, Range<usize>)> {
        let seen = bounds.intersection(viewport).unwrap_or_default();
        let (top, bottom) = (seen.y - bounds.y, seen.y + seen.height - bounds.y);
        self.parts()
            .skip_while(move |part| part.bottom() < top)
            .take_while(move |part| part.top < bottom)
            .map(move |part| {
                let range = part.between(top, bottom);
                (part, range)
            })
    }

    fn at(&self, point: Point) -> Option<usize> {
        self.parts()
            .find_map(|part| Some(part.first + part.at(point)?))
    }
}

/// The index of the emoji that the mouse button was pressed on.
#[derive(Default)]
struct State {
    pressed: Option<usize>,
}

impl<Message> Meta for Grid<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Grid<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> iced::Size<Length> {
        iced::Size::new(WIDTH.into(), Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        let height = self.parts().last().map_or(0.0, |part| part.bottom());
        tree.size = layout::atomic(limits, WIDTH, height);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let seen = layout.bounds().intersection(viewport).unwrap_or_default();
        let over = cursor
            .position_over(seen)
            .and_then(|_| cursor.position_in(layout.bounds()))
            .and_then(|point| self.at(point));
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)
            | Event::Window(window::Event::RedrawRequested(_)) => {
                if over != self.hovered {
                    // Set it here too, so that the change is published only
                    // once, even if another event comes before the view is
                    // rebuilt.
                    self.hovered = over;
                    shell.publish((self.on_hover)(over));
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.pressed = over;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let pressed = state.pressed.take();
                if let Some(index) = over.filter(|_| pressed == over) {
                    let choices = self.sections.iter().flat_map(|section| &section.choices);
                    if let Some(choice) = choices.clone().nth(index) {
                        shell.publish((self.on_select)(choice.id));
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        match cursor.position_in(layout.bounds()) {
            Some(point) if self.at(point).is_some() => mouse::Interaction::Pointer,
            _ => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let offset = bounds.position() - Point::ORIGIN;
        for (part, range) in self.seen(bounds, viewport) {
            if !part.title.is_empty() {
                let middle = Point::new(2.0, part.top + TITLE / 2.0);
                let tone = Tone::Muted.color(theme).map_or(Color::WHITE, Color::from);
                let title = Text {
                    align_x: text::Alignment::Left,
                    ..words(
                        part.title,
                        self.title_size,
                        theme.font_sans.regular.weight(self.title_weight),
                    )
                };
                text::Renderer::fill_text(renderer, title, middle + offset, tone, *viewport);
            }
            for index in range {
                let cell = part.cell(index) + offset;
                if self.hovered == Some(part.first + index) {
                    let fill = theme.neutral.foreground.alpha(0.1);
                    let quad = renderer::Quad {
                        bounds: cell,
                        border: border::rounded(6),
                        ..renderer::Quad::default()
                    };
                    renderer.fill_quad(quad, Color::from(fill));
                }
                draw(renderer, &part.choices[index].symbol, cell, viewport);
            }
        }
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let bounds = layout.bounds();
        let offset = bounds.position() - Point::ORIGIN;
        for (part, range) in self.seen(bounds, viewport) {
            let title = Rectangle {
                y: part.top,
                height: part.start - part.top,
                ..Rectangle::with_size(bounds.size())
            };
            operation.text(None, title + offset, &mut part.title.to_owned());
            for index in range {
                if let Symbol::Characters(characters) = &part.choices[index].symbol {
                    let mut characters = characters.clone().into_owned();
                    operation.text(None, part.cell(index) + offset, &mut characters);
                }
            }
        }
    }
}

fn draw(renderer: &mut Renderer, symbol: &Symbol<'_>, cell: Rectangle, viewport: &Rectangle) {
    let size = Size::Choice.pixels();
    match symbol {
        Symbol::Characters(characters) => {
            let glyph = words(characters, size, super::face(characters));
            text::Renderer::fill_text(renderer, glyph, cell.center(), Color::WHITE, *viewport);
        }
        // An emoji without a picture has an empty cell. Its name shows at the
        // bottom of the picker on hover.
        Symbol::Name(_) => {}
        Symbol::Picture(handle) => {
            let Some(full) = image::Renderer::measure_image(renderer, handle) else {
                // Measuring also starts loading the picture, so that it is
                // there in the next frame.
                return;
            };
            let (width, height) = (full.width as f32, full.height as f32);
            let scale = size / width.max(height).max(1.0);
            let shown = iced::Size::new(width * scale, height * scale);
            let corner = cell.center() - Vector::new(shown.width / 2.0, shown.height / 2.0);
            let picture = image::Image::new(handle.clone());
            let place = Rectangle::new(corner, shown);
            image::Renderer::draw_image(renderer, picture, place, *viewport);
        }
    }
}

/// Text that is positioned around a point.
pub(super) fn words(content: &str, size: f32, font: Font) -> Text {
    let line = size * theme::LEADING;
    Text {
        content: content.to_owned(),
        bounds: iced::Size::new(f32::INFINITY, line),
        size: Pixels(size),
        line_height: text::LineHeight::Absolute(Pixels(line)),
        font,
        align_x: text::Alignment::Center,
        align_y: alignment::Vertical::Center,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
        ellipsis: text::Ellipsis::None,
        letter_spacing: iced::LetterSpacing::ZERO,
        font_features: Vec::new(),
        font_variations: Vec::new(),
        weight: None,
        hint_factor: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Element, testing};

    fn grid(counts: &[usize]) -> Grid<'static, Option<usize>> {
        let choice = Choice {
            name: "duck",
            id: 0,
            symbol: Symbol::Characters("\u{1F986}".into()),
        };
        let sections = counts.iter().map(|count| Section {
            title: "Birds",
            choices: vec![choice.clone(); *count],
        });
        let mut sections: Vec<_> = sections.collect();
        let choices = sections.iter_mut().flat_map(|it| &mut it.choices);
        for (id, choice) in choices.enumerate() {
            choice.id = id;
        }
        Grid {
            sections: sections.into(),
            title_size: theme::TEXT_SMALL,
            title_weight: iced::font::Weight::Semibold,
            hovered: None,
            on_hover: Rc::new(|index| index.map(|index| index + 1000)),
            on_select: Rc::new(Some),
        }
    }

    #[test]
    fn the_emoji_under_the_pointer_is_reported_and_chosen() {
        let press = |x, y| {
            let view: Element<'_, Option<usize>> = crate::Widget::boxed(grid(&[12, 3]));
            let mut ui = testing::view(view, (400.0, 400.0));
            testing::click(&mut ui, x, y);
            let chosen = ui.into_messages().flatten();
            chosen.collect::<Vec<_>>()
        };
        let second_row = TITLE + CELL * 1.5;
        assert_eq!(press(CELL * 1.5, second_row), [1011, 11]);
        // The empty cells at the end of a row and the headings do nothing.
        assert_eq!(press(CELL * 2.5, second_row), [0; 0]);
        assert_eq!(press(CELL * 0.5, TITLE + CELL * 2.0 + 5.0), [0; 0]);
        let next = TITLE * 2.0 + CELL * 2.5;
        assert_eq!(press(CELL * 2.5, next), [1014, 14]);
    }

    #[test]
    fn only_the_rows_in_sight_are_drawn() {
        let grid = grid(&[1900, 40]);
        let bounds = Rectangle::with_size(iced::Size::new(WIDTH, 7000.0));
        let window = Rectangle::new(Point::new(0.0, 3000.0), iced::Size::new(WIDTH, 300.0));
        let seen = grid.seen(bounds, &window);
        let count: usize = seen.map(|(_, range)| range.len()).sum();
        assert!((90..=110).contains(&count), "{count}");
    }
}
