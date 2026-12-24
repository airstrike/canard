//! Content that can be pressed, and the card that opens beside it, such as the
//! profile card beside a person's name.

use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, layout, overlay, renderer};
use iced::mouse::{self, Button, Interaction};
use iced::widget::Anchored;
use iced::widget::anchored::{Align, Side};
use iced::{Event, Length, Rectangle, Size, Vector, border, window};

use super::context::Area;
use super::layer::top;
use super::listener::{Outcome, is_escape, is_focus_change, listener};
use crate::{Element, Renderer, Theme, theme};

/// The distances from the pointer to each edge of the content that was pressed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Edges {
    pub left: f32,
    pub right: f32,
    pub above: f32,
    pub below: f32,
}

impl Edges {
    /// Roughly the size of a word. For links in a text, where only the position
    /// of the pointer is known.
    pub const WORD: Self = Self {
        left: 8.0,
        right: 8.0,
        above: 12.0,
        below: 12.0,
    };
}

/// Content that can be pressed anywhere.
pub struct Pressable<'a, Message> {
    content: Element<'a, Message>,
    on_press: Box<dyn Fn(Edges) -> Message + 'a>,
    is_row: bool,
}

/// Publish `on_press` for a left press on `content`. The Tab key skips it,
/// since a list can have hundreds of these.
pub fn pressable<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    on_press: impl Fn(Edges) -> Message + 'a,
) -> Pressable<'a, Message> {
    Pressable {
        content: content.into(),
        on_press: Box::new(on_press),
        is_row: false,
    }
}

impl<Message> Pressable<'_, Message> {
    /// Highlight it on hover, like a row of a list.
    pub fn row(mut self) -> Self {
        self.is_row = true;
        self
    }
}

/// Whether the pointer was over it in the last frame that was drawn.
#[derive(Default)]
struct State {
    is_hovered: bool,
}

impl<Message> Meta for Pressable<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Pressable<'_, Message> {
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
        if self.is_row && tree.state.downcast_ref::<State>().is_hovered {
            let bounds = layout.bounds();
            let row = Rectangle {
                x: bounds.x + theme::MARGIN,
                width: bounds.width - 2.0 * theme::MARGIN,
                ..bounds
            };
            let quad = renderer::Quad {
                bounds: row,
                border: border::rounded(theme::RADIUS),
                ..renderer::Quad::default()
            };
            renderer.fill_quad(quad, iced::Color::from(theme::hover(theme)));
        }
        for (layout, tree) in layout.iter(&tree.children) {
            self.content
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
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
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        for (layout, tree) in layout.iter_mut(&mut tree.children) {
            self.content
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        }
        let bounds = layout.bounds();
        let is_over = cursor.is_over(bounds) && cursor.is_over(*viewport);
        let state = tree.state.downcast_mut::<State>();
        let is_drawn = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if is_drawn {
            state.is_hovered = is_over;
        } else if state.is_hovered != is_over {
            shell.request_redraw();
        }
        let is_press = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left))
        );
        if let Some(at) = cursor.position_in(bounds)
            && is_press
            && is_over
            && !shell.is_event_captured()
        {
            shell.publish((self.on_press)(Edges {
                left: at.x,
                right: bounds.width - at.x,
                above: at.y,
                below: bounds.height - at.y,
            }));
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> Interaction {
        if cursor.is_over(layout.bounds()) && cursor.is_over(*viewport) {
            Interaction::Pointer
        } else {
            Interaction::None
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        let place = layout.iter_mut(&mut tree.children).next();
        place.map_or_else(Vec::new, |(layout, tree)| {
            self.content
                .overlay(tree, layout, renderer, viewport, translation, window)
        })
    }
}

impl<'a, Message: 'a> From<Pressable<'a, Message>> for Element<'a, Message> {
    fn from(pressable: Pressable<'a, Message>) -> Self {
        crate::Widget::boxed(pressable)
    }
}

fn is_press(event: &Event) -> bool {
    matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)))
}

/// Show a `card` over `content`, if there is one, next to what was last pressed
/// there. The card opens on the right, or on the left where the right has no
/// room.
///
/// `on_close` is published for a press outside the card, which still reaches
/// what is pressed, and when the window gains or loses focus. `on_escape` is
/// published for the Escape key.
pub fn beside<'a, Message: Clone + 'static>(
    content: Element<'a, Message>,
    card: Option<(Edges, Element<'a, Message>)>,
    on_close: Message,
    on_escape: Message,
) -> Element<'a, Message> {
    /// The gap between the card and what was pressed, and the least distance to
    /// the edges of the window.
    const GAP: f32 = 8.0;

    let (edges, card) = card.map_or((Edges::default(), None), |(edges, it)| (edges, Some(it)));
    let card = match card {
        None => crate::Widget::boxed(crate::layout::space()),
        Some(card) => {
            // Events that an open menu of the card captures don't get here.
            // Escape does get here from the text field on the card, although
            // the field captures it.
            let card = listener(card, move |event, outcome| {
                let is_outside = outcome == Outcome::Outside && is_press(event);
                if is_escape(event) {
                    Some(on_escape.clone())
                } else {
                    (is_outside || is_focus_change(event)).then(|| on_close.clone())
                }
            })
            .release(is_press);
            let pressed = crate::layout::space()
                .width(edges.left + edges.right)
                .height(edges.above + edges.below);
            let card = Anchored::new(pressed, crate::Widget::boxed(card))
                .open(true)
                .side(Side::Right)
                .align(Align::Start)
                .offset(GAP)
                .padding(GAP);
            crate::Widget::boxed(top(crate::Widget::boxed(card)))
        }
    };
    crate::Widget::boxed(Area::new(content, card, Button::Left, edges))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::{button, container, menu, row, text};
    use crate::icon;
    use crate::testing::{Frames, press_named};
    use crate::{Fill, layout::space};
    use iced::Point;
    use iced::keyboard::key::Named;

    const SIZE: (f32, f32) = (700.0, 400.0);

    #[derive(Debug, Clone, PartialEq)]
    enum Message {
        Open(Edges),
        Close,
        Escape,
        Chosen,
    }

    /// Two names at opposite sides of the window, and a card.
    fn view(edges: Option<Edges>) -> Element<'static, Message> {
        let person = |name: &'static str| {
            let name = container(text::body(name)).width(100).height(40);
            Element::from(pressable(Element::from(name), Message::Open))
        };
        let content = row![person("Ada"), space().width(Fill), person("Bo")].width(Fill);
        let content = container(content).width(Fill).height(Fill);
        let card = edges.map(|edges| {
            let trigger = |_| button::secondary("Menu");
            let item = menu::item(icon::x, "Item", Message::Chosen);
            let menu = menu::menu(trigger, vec![vec![item]]);
            let card = row![text::body("Card"), space().width(Fill), menu];
            let card = card.align_y(crate::Alignment::Start);
            let card = container(card).width(300).height(200);
            (edges, Element::from(card))
        });
        beside(content.into(), card, Message::Close, Message::Escape)
    }

    fn press(frames: &mut Frames, is_open: bool, x: f32, y: f32) -> Vec<Message> {
        let event = Event::Mouse(mouse::Event::ButtonPressed(Button::Left));
        let edges = is_open.then_some(Edges::WORD);
        frames.send_at(view(edges), [event], Point::new(x, y))
    }

    #[test]
    fn a_card_is_at_the_side_with_room_and_lines_up_with_what_was_pressed() {
        for (x, left) in [(30.0, 108.0), (650.0, 292.0)] {
            let mut frames = Frames::new(SIZE);
            let messages = press(&mut frames, false, x, 25.0);
            let [Message::Open(edges)] = messages[..] else {
                panic!("{messages:?}");
            };
            assert_eq!((edges.above, edges.below), (25.0, 15.0));
            let card = frames.find(view(Some(edges)), "Card").unwrap();
            // It keeps its distance from the edge of the window.
            assert_eq!((card.x, card.y), (left, 8.0));
        }
    }

    #[test]
    fn escape_and_a_press_elsewhere_close_the_card() {
        let mut frames = Frames::new(SIZE);
        press(&mut frames, false, 30.0, 25.0);
        let escape = press_named(iced::keyboard::Modifiers::empty(), Named::Escape);
        let closed = frames.send(view(Some(Edges::WORD)), [escape]);
        assert_eq!(closed, [Message::Escape]);
        assert!(press(&mut frames, true, 300.0, 390.0).contains(&Message::Close));
        // On the card itself nothing closes.
        press(&mut frames, false, 30.0, 25.0);
        assert_eq!(press(&mut frames, true, 150.0, 60.0), []);
        // Pressing another name closes the card and opens the other one at
        // once.
        let other = press(&mut frames, true, 650.0, 25.0);
        assert!(matches!(other[..], [Message::Close, Message::Open(_)]));
    }

    #[test]
    fn a_menu_of_the_card_is_used_and_dismissed_without_closing_the_card() {
        let card = || view(Some(Edges::WORD));
        let click = |frames: &mut Frames, words: &str| {
            let at = frames.find(card(), words).unwrap().center();
            let events = iced_test::simulator::click();
            (at, frames.send_at(card(), events, at))
        };
        let mut frames = Frames::new(SIZE);
        press(&mut frames, false, 30.0, 25.0);
        assert_eq!(click(&mut frames, "Menu").1, []);
        let escape = press_named(iced::keyboard::Modifiers::empty(), Named::Escape);
        assert_eq!(frames.send(card(), [escape]), []);
        let mut frames = Frames::new(SIZE);
        press(&mut frames, false, 30.0, 25.0);
        click(&mut frames, "Menu");
        let (_, chosen) = click(&mut frames, "Item");
        assert_eq!(chosen, [Message::Chosen]);
    }
}
