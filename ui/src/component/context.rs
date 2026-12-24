//! Context menus, which open at the pointer on a right press.

use iced::advanced::shell::Bus;
use iced::advanced::widget::operation::{self, Outcome};
use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::mouse::{self, Button, Interaction};
use iced::{Event, Length, Point, Rectangle, Size, Vector};

use super::anchor::Reach;
use super::menu::{self, Item};
use crate::{Element, Renderer, Theme};

type Refine<'a, Message> = Box<dyn Fn(Message) -> Option<Message> + 'a>;

/// Content that has a context menu.
pub struct Target<'a, Message> {
    content: Element<'a, Message>,
    on_open: Message,
    over: Option<Refine<'a, Message>>,
    selected: Option<Box<dyn Fn(String) -> Message + 'a>>,
}

/// Publish `on_open` for a right press on `content`, unless something nested in
/// it has a context menu of its own there.
pub fn target<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    on_open: Message,
) -> Target<'a, Message> {
    Target {
        content: content.into(),
        on_open,
        over: None,
        selected: None,
    }
}

impl<'a, Message> Target<'a, Message> {
    /// Use a different menu for links and buttons in the content. `refine` gets
    /// the message that a left press there would publish, and returns the one
    /// to publish instead of `on_open`.
    pub fn over(mut self, refine: impl Fn(Message) -> Option<Message> + 'a) -> Self {
        self.over = Some(Box::new(refine));
        self
    }

    /// Use a different menu while text in the content is selected. `on_open`
    /// gets the selected text.
    pub fn selected(mut self, on_open: impl Fn(String) -> Message + 'a) -> Self {
        self.selected = Some(Box::new(on_open));
        self
    }

    /// The text that is selected in the content.
    fn selection(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
    ) -> Option<String> {
        let mut copy = operation::text::copy();
        self.content.operate(
            tree,
            layout,
            viewport,
            renderer,
            &mut operation::black_box(&mut copy),
        );
        match copy.finish() {
            Outcome::Some(text) if !text.is_empty() => Some(text),
            _ => None,
        }
    }

    /// The first message that a left press and its release would publish here.
    /// The events are simulated, and their messages are not published.
    fn pressed(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> Option<Message> {
        let content = &mut self.content;
        let mut bus = Bus::new();
        for event in [
            mouse::Event::ButtonPressed(Button::Left),
            mouse::Event::ButtonReleased(Button::Left),
        ] {
            let mut local = shell.local(&mut bus);
            let event = Event::Mouse(event);
            content.update(tree, &event, layout, cursor, renderer, &mut local, viewport);
            shell.invalidate(local.invalidation());
        }
        shell.request_redraw();
        let first = bus.drain().next();
        first.map(|(message, _)| message)
    }
}

impl<Message> Meta for Target<'_, Message> {
    fn is_void(&self) -> bool {
        self.content.is_void()
    }
}

/// Wraps its content without a node of its own in the widget tree.
impl<Message: Clone> Widget<Message, Theme, Renderer> for Target<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn tag(&self) -> tree::Tag {
        self.content.tag()
    }

    fn state(&self) -> tree::State {
        self.content.state()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.diff(tree);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.content.layout(tree, renderer, limits);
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
        self.content
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .operate(tree, layout, viewport, renderer, operation);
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
        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
        let is_over = cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
        if !is_right_press(event) || !is_over || shell.is_event_captured() {
            return;
        }
        let selected = self
            .selected
            .is_some()
            .then(|| self.selection(tree, layout, renderer, viewport))
            .flatten();
        let message = match (&self.selected, selected) {
            (Some(on_open), Some(text)) => Some(on_open(text)),
            _ => {
                let pressed = self
                    .over
                    .is_some()
                    .then(|| self.pressed(tree, layout, cursor, renderer, shell, viewport))
                    .flatten();
                let refined = self.over.as_ref().zip(pressed);
                refined.and_then(|(refine, pressed)| refine(pressed))
            }
        };
        shell.publish(message.unwrap_or_else(|| self.on_open.clone()));
        shell.capture_event();
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> Interaction {
        self.content
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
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
        self.content
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}

impl<'a, Message: Clone + 'a> From<Target<'a, Message>> for Element<'a, Message> {
    fn from(target: Target<'a, Message>) -> Self {
        crate::Widget::boxed(target)
    }
}

fn is_right_press(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonPressed(Button::Right))
    )
}

/// The content of the window, which remembers where the button was last pressed
/// and shows an overlay there.
pub(super) struct Area<'a, Message> {
    /// The content of the window, and what opens at the pressed point.
    children: [Element<'a, Message>; 2],
    button: Button,
    /// The size of what was pressed, as distances from the pointer.
    reach: Reach,
}

impl<'a, Message> Area<'a, Message> {
    /// Show what `opens` where `button` was last pressed on `content`. The
    /// `reach` moves it to the top left corner of what was pressed.
    pub(super) fn new(
        content: Element<'a, Message>,
        opens: Element<'a, Message>,
        button: Button,
        reach: Reach,
    ) -> Self {
        Self {
            children: [content, opens],
            button,
            reach,
        }
    }
}

/// Show a context menu with these `groups`, if there are any, where `content`
/// was last right-pressed. `on_close` is published when the menu is dismissed,
/// and also after an item is chosen.
pub fn area<'a, Message: Clone + 'static>(
    content: Element<'a, Message>,
    groups: Option<Vec<Vec<Item<'a, Message>>>>,
    on_close: Message,
) -> Element<'a, Message> {
    let menu = match groups {
        Some(groups) => menu::floating(groups, on_close),
        None => crate::Widget::boxed(crate::layout::space()),
    };
    crate::Widget::boxed(Area::new(content, menu, Button::Right, Reach::default()))
}

/// Where the button was last pressed.
#[derive(Default)]
struct State {
    point: Point,
}

impl<Message> Meta for Area<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Area<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.children[0].size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut self.children);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let State { point } = *tree.state.downcast_ref();
        for (child, tree) in self.children.iter_mut().zip(&mut tree.children) {
            child.layout(tree, renderer, limits);
        }
        tree.size = tree.children[0].size;
        tree.children[1].translation =
            Vector::new(point.x - self.reach.left, point.y - self.reach.above);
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
        if let Some((layout, tree)) = layout.iter(&tree.children).next() {
            self.children[0].draw(tree, renderer, theme, style, layout, cursor, viewport);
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
        let places = layout.iter_mut(&mut tree.children);
        for (child, (layout, tree)) in self.children.iter_mut().zip(places) {
            child.operate(tree, layout, viewport, renderer, operation);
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
        let is_press = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(button)) if *button == self.button
        );
        if is_press && let Some(at) = cursor.position_in(layout.bounds()) {
            tree.state.downcast_mut::<State>().point = at;
        }
        let places = layout.iter_mut(&mut tree.children);
        // The menu is on top, so it gets events first.
        for (child, (layout, tree)) in self.children.iter_mut().zip(places).rev() {
            child.update(tree, event, layout, cursor, renderer, shell, viewport);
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
        let content = layout.iter(&tree.children).next();
        content.map_or(Interaction::None, |(layout, tree)| {
            self.children[0].mouse_interaction(tree, layout, cursor, viewport, renderer)
        })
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
        let places = layout.iter_mut(&mut tree.children);
        self.children
            .iter_mut()
            .zip(places)
            .flat_map(|(child, (layout, tree))| {
                child.overlay(tree, layout, renderer, viewport, translation, window)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::{button, column, text};
    use crate::icon;
    use crate::testing::{self, View};
    use iced::keyboard::key::Named;

    const SIZE: (f32, f32) = (600.0, 400.0);

    #[derive(Debug, Clone, PartialEq)]
    enum Message {
        Open(&'static str),
        Press(&'static str),
        Rename,
        Close,
    }

    fn view(is_open: bool) -> View<'static, Message> {
        let inner = target(text::body("inner"), Message::Open("inner"));
        let press = |name| button::secondary(name).on_press(Message::Press(name));
        let content = column![
            text::body("outer"),
            Element::from(inner),
            press("link"),
            press("plain"),
        ];
        let content: Element<'static, Message> = content.into();
        let content = target(content, Message::Open("outer")).over(|pressed| match pressed {
            Message::Press("link") => Some(Message::Open("link")),
            _ => None,
        });
        let content = crate::component::container(Element::from(content));
        let content = content.width(crate::Fill).height(crate::Fill);
        let groups = is_open.then(|| {
            vec![vec![
                menu::item(icon::copy, "Rename", Message::Rename),
                menu::item(icon::x, "Sink", Message::Rename).danger(),
            ]]
        });
        testing::view(area(content.into(), groups, Message::Close), SIZE)
    }

    fn messages(ui: View<'static, Message>) -> Vec<Message> {
        ui.into_messages().collect()
    }

    #[test]
    fn the_innermost_menu_opens_and_nothing_is_pressed() {
        for (words, expected) in [
            ("outer", "outer"),
            ("inner", "inner"),
            ("link", "link"),
            ("plain", "outer"),
        ] {
            let mut ui = view(false);
            testing::click_right(&mut ui, words);
            assert_eq!(messages(ui), [Message::Open(expected)]);
        }
    }

    #[test]
    fn the_menu_is_where_the_pointer_was_and_inside_the_window() {
        for (x, y) in [(120.0, 90.0), (595.0, 395.0)] {
            let mut frames = testing::Frames::new(SIZE);
            let open = |is_open: bool| -> Element<'static, Message> {
                let content = crate::component::container(crate::layout::space())
                    .width(crate::Fill)
                    .height(crate::Fill);
                let groups =
                    is_open.then(|| vec![vec![menu::item(icon::x, "Sink", Message::Close)]]);
                let content: Element<'static, Message> = content.into();
                let content = target(content, Message::Open(""));
                area(content.into(), groups, Message::Close)
            };
            frames.right_press(open(false), (x, y));
            let bounds = frames.find(open(true), "Sink").unwrap();
            assert!(bounds.y >= 0.0 && bounds.y + bounds.height <= SIZE.1);
            assert!(bounds.x >= 0.0 && bounds.x + bounds.width <= SIZE.0);
            if x < 200.0 {
                assert!((x..x + 60.0).contains(&bounds.x), "{bounds:?}");
                assert!((y..y + 40.0).contains(&bounds.y), "{bounds:?}");
            }
        }
    }

    #[test]
    fn a_choice_escape_a_press_outside_scrolling_and_the_focus_close_the_menu() {
        let mut ui = view(true);
        ui.click("Rename").unwrap();
        assert_eq!(messages(ui), [Message::Rename, Message::Close]);

        let mut ui = view(true);
        let _ = ui.tap_key(Named::End);
        let _ = ui.tap_key(Named::Enter);
        assert_eq!(messages(ui), [Message::Rename, Message::Close]);

        let mut ui = view(true);
        let _ = ui.tap_key(Named::Escape);
        assert_eq!(messages(ui), [Message::Close]);

        let mut ui = view(true);
        testing::click(&mut ui, 500.0, 300.0);
        assert_eq!(messages(ui), [Message::Close]);

        let mut ui = view(true);
        testing::hover(&mut ui, 500.0, 300.0);
        testing::scroll(&mut ui, 1.0);
        assert_eq!(messages(ui), [Message::Close]);

        let mut ui = view(true);
        ui.simulate([Event::Window(iced::window::Event::Unfocused)]);
        assert_eq!(messages(ui), [Message::Close]);
    }
}
