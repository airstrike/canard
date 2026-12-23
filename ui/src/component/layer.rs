//! What lies above everything else in the window, and hides what floats there.
//!
//! What floats is drawn in the order of the widgets it belongs to. A dialog of
//! the sidebar would lie below the tooltip of a message without this.

use std::slice;

use iced::advanced::shell::Bus;
use iced::advanced::widget::operation::TextInput;
use iced::advanced::widget::operation::focusable::{self, Focusable};
use iced::advanced::widget::{Id, Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};
use iced::{Event, Length, Rectangle, Size, Vector, mouse};

use super::listener::is_escape;
use crate::{Element, Renderer, Theme};

/// The index of what lies above everything else. The usual one is 1.
const TOP: f32 = 100.0;

/// Content whose overlays are not like others.
pub(super) struct Floating<'a, Message> {
    content: Element<'a, Message>,
    kind: Kind,
}

/// What is different about an overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// It lies above all others.
    Top,
    /// It comes and goes with the pointer, and leaves Escape to the window.
    Passing,
}

/// Have what `content` opens lie above everything else in the window.
pub(super) fn above<'a, Message>(
    content: impl Into<Element<'a, Message>>,
) -> Floating<'a, Message> {
    Floating {
        content: content.into(),
        kind: Kind::Top,
    }
}

/// Have what `content` shows under the pointer leave Escape to the window. It
/// goes away with that key, but nobody presses it for a hint, which would take
/// it even while it fades out.
pub(super) fn passing<'a, Message>(
    content: impl Into<Element<'a, Message>>,
) -> Floating<'a, Message> {
    Floating {
        content: content.into(),
        kind: Kind::Passing,
    }
}

/// The content of the window.
pub(super) struct Floor<'a, Message> {
    content: Element<'a, Message>,
}

/// While something in `content` is [`above`] everything else, show nothing
/// else that floats there, such as tooltips, and let go of the pointer and of
/// the focus. That comes back afterwards, unless it went elsewhere by then.
pub(super) fn floor<'a, Message>(content: impl Into<Element<'a, Message>>) -> Floor<'a, Message> {
    Floor {
        content: content.into(),
    }
}

#[derive(Default)]
struct State {
    is_covered: bool,
    /// Whether the content still has to hear that the pointer is gone.
    is_leaving: bool,
    /// Whether what lies above takes the keys. It does not while it fades out.
    is_blocked: bool,
    focus: Focus,
}

/// What becomes of the focus of the content.
#[derive(Default)]
enum Focus {
    /// It is where the person put it.
    #[default]
    Free,
    /// It is to be taken away.
    Leaving,
    /// It was here.
    Held(Focused),
    /// It is to come back here.
    Returning(Focused),
}

/// What has the focus among some widgets.
#[derive(Default)]
struct Focused {
    /// Its position, if anything has it.
    index: Option<usize>,
    /// Its name, if it is a field that has one.
    field: Option<Id>,
    /// How many could have it.
    count: usize,
}

/// Finds out what has the focus.
#[derive(Default)]
struct Find {
    focused: Focused,
    id: Option<Id>,
    fields: Vec<Id>,
}

impl Find {
    fn finish(self) -> Focused {
        Focused {
            field: self.id.filter(|id| self.fields.contains(id)),
            ..self.focused
        }
    }
}

impl Operation for Find {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            self.focused.index = Some(self.focused.count);
            self.id = id.cloned();
        }
        self.focused.count += 1;
    }

    fn text_input(&mut self, id: Option<&Id>, _bounds: Rectangle, _state: &mut dyn TextInput) {
        self.fields.extend(id.cloned());
    }
}

/// Finds out whether there is anything to operate on.
#[derive(Default)]
struct Probe(bool);

impl Operation for Probe {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {
        self.0 = true;
    }

    fn container(&mut self, _id: Option<&Id>, _bounds: Rectangle, _viewport: &Rectangle) {
        self.0 = true;
    }
}

/// Gives the focus to one widget and takes it from all others.
struct Give {
    to: Option<usize>,
    index: usize,
}

impl Give {
    fn to(to: Option<usize>) -> Self {
        Self { to, index: 0 }
    }
}

impl Operation for Give {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if self.to == Some(self.index) {
            state.focus();
        } else {
            state.unfocus();
        }
        self.index += 1;
    }
}

impl<Message> Meta for Floating<'_, Message> {
    fn is_void(&self) -> bool {
        self.content.is_void()
    }
}

/// It takes the place of its content in the tree, with nothing of its own.
impl<Message> Widget<Message, Theme, Renderer> for Floating<'_, Message> {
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
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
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
            .into_iter()
            .map(|content| {
                let kind = self.kind;
                overlay::Element::new(Box::new(Layer { content, kind }))
            })
            .collect()
    }
}

/// An overlay of [`Floating`] content.
struct Layer<'a, Message> {
    content: overlay::Element<'a, Message, Theme, Renderer>,
    kind: Kind,
}

impl<Message> overlay::Overlay<Message, Theme, Renderer> for Layer<'_, Message> {
    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        cursor: mouse::Cursor,
    ) {
        self.content
            .as_overlay()
            .draw(renderer, theme, style, cursor);
    }

    fn operate(&mut self, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_overlay_mut().operate(renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
    ) {
        let content = self.content.as_overlay_mut();
        if self.kind != Kind::Passing || !is_escape(event) {
            content.update(event, cursor, renderer, shell);
            return;
        }
        // All that it does counts, except that it takes the key.
        let mut bus = Bus::new();
        let mut local = shell.local(&mut bus);
        content.update(event, cursor, renderer, &mut local);
        shell.invalidate(local.invalidation());
        shell.request_redraw_at(local.redraw_request());
        for (message, receipt) in bus.drain() {
            shell.forward(message, receipt);
        }
    }

    fn mouse_interaction(&self, cursor: mouse::Cursor, renderer: &Renderer) -> mouse::Interaction {
        self.content
            .as_overlay()
            .mouse_interaction(cursor, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        renderer: &Renderer,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_overlay_mut().overlay(renderer)
    }

    fn index(&self) -> f32 {
        match self.kind {
            Kind::Top => TOP,
            Kind::Passing => self.content.as_overlay().index(),
        }
    }
}

impl<Message> Meta for Floor<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Floor<'_, Message> {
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
        tree.diff_children(slice::from_mut(&mut self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let content = &mut tree.children[0];
        self.content.layout(content, renderer, limits);
        tree.size = content.size;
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
        let state = tree.state.downcast_mut::<State>();
        let is_leaving = std::mem::take(&mut state.is_leaving);
        for (layout, tree) in layout.iter_mut(&mut tree.children) {
            if is_leaving {
                let left = Event::Mouse(mouse::Event::CursorLeft);
                let gone = mouse::Cursor::Unavailable;
                self.content
                    .update(tree, &left, layout, gone, renderer, shell, viewport);
            }
            let mut operate = |operation: &mut dyn Operation| {
                self.content
                    .operate(tree, layout, viewport, renderer, operation);
            };
            let mut find = Find::default();
            state.focus = match std::mem::take(&mut state.focus) {
                Focus::Leaving => {
                    operate(&mut find);
                    operate(&mut Give::to(None));
                    Focus::Held(find.finish())
                }
                Focus::Returning(old) => {
                    operate(&mut find);
                    let now = find.finish();
                    match (old.field, old.index) {
                        // A dialog gives it back to its button, but only the
                        // app gives it to a field.
                        _ if now.field.is_some() => {}
                        (Some(name), _) => operate(&mut focusable::focus(name)),
                        // Without a name, its position tells only while the
                        // others are the same.
                        (None, Some(index)) if old.count == now.count => {
                            operate(&mut Give::to(Some(index)));
                        }
                        _ => {}
                    }
                    Focus::Free
                }
                unchanged @ (Focus::Free | Focus::Held(_)) => unchanged,
            };
            self.content
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let mut children = layout.iter(&tree.children);
        children
            .next()
            .map_or_else(Default::default, |(layout, tree)| {
                self.content
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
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
        let state = tree.state.downcast_mut::<State>();
        let mut children = layout.iter_mut(&mut tree.children);
        let mut overlays = children.next().map_or_else(Vec::new, |(layout, tree)| {
            self.content
                .overlay(tree, layout, renderer, viewport, translation, window)
        });
        let is_top =
            |it: &overlay::Element<'b, Message, Theme, Renderer>| it.as_overlay().index() == TOP;
        let is_covered = overlays.iter().any(is_top);
        if is_covered {
            overlays.retain(is_top);
        }
        state.is_leaving |= is_covered && !state.is_covered;
        state.is_covered = is_covered;
        let is_blocked = overlays.iter_mut().filter(|it| is_top(it)).any(|it| {
            let mut probe = Probe::default();
            it.as_overlay_mut().operate(renderer, &mut probe);
            probe.0
        });
        if is_blocked != state.is_blocked {
            state.is_blocked = is_blocked;
            state.focus = match std::mem::take(&mut state.focus) {
                // The content did not hear of the change before this one.
                Focus::Leaving => Focus::Free,
                Focus::Returning(focused) => Focus::Held(focused),
                Focus::Held(focused) => Focus::Returning(focused),
                Focus::Free => Focus::Leaving,
            };
        }
        overlays
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        View, button, column, container, entry, message, modal, text, toolbar, tooltip,
    };
    use super::*;
    use crate::{Fill, Widget as _, icon, testing, theme};
    use iced::keyboard;

    const SIZE: (f32, f32) = (600.0, 300.0);
    /// On the message, and on the dialog once that is open.
    const POINTER: (f32, f32) = (300.0, 170.0);

    /// A dialog that comes before a message with a toolbar and a tooltip, as
    /// the settings do in the window.
    fn window<'a>(is_open: bool) -> Element<'a, ()> {
        let dialog = modal::floating(modal::Size::Small, is_open, (), || {
            let words = container(text::body("Settings"));
            words.width(Fill).height(200).into()
        });
        let words = container(text::body("Hello")).width(Fill).height(60);
        let named = button::bare(View::from(words)).width(Fill).on_press(());
        let named = tooltip::tooltip(named, tooltip::Side::Top, "The name");
        let actions = toolbar().action(icon::reply(), "Reply", ());
        let post = Element::from(message::post(named).actions(actions));
        let above = container(crate::layout::space()).height(140);
        let content = column![dialog, above, post].width(Fill).height(Fill);
        floor(Element::from(content)).boxed()
    }

    /// Two fields and a button, below a dialog with a field in it.
    fn fields<'a>(is_open: bool) -> Element<'a, String> {
        let field = |name: &'static str| {
            let field = entry::field("").id(name).value("");
            field.on_input(move |typed| format!("{name}: {typed}"))
        };
        let dialog = modal::floating(modal::Size::Small, is_open, String::new(), move || {
            field("asked").into()
        });
        let button = button::bare(text::body("Press")).on_press("pressed".to_owned());
        let content = column![dialog, field("first"), field("second"), button];
        floor(Element::from(content.width(Fill).height(Fill))).boxed()
    }

    #[test]
    fn a_dialog_takes_the_focus_and_gives_it_back() {
        let mut frames = testing::Frames::new(SIZE);
        let typed = || testing::press(keyboard::Modifiers::empty(), 'a');
        frames.focus(fields(false), 1);
        assert!(frames.is_focused(fields(false), "second"));
        assert_eq!(frames.send(fields(false), [typed()]), ["second: a"]);
        // A command of the menu bar goes to the dialog alone as well.
        frames.send(fields(true), []);
        assert!(!frames.is_focused(fields(true), "second"));
        assert_eq!(frames.send(fields(true), [typed()]), ["asked: a"]);
        frames.send(fields(false), []);
        assert_eq!(frames.send(fields(false), [typed()]), ["second: a"]);
    }

    #[test]
    fn a_focus_that_went_on_meanwhile_stays() {
        let mut frames = testing::Frames::new(SIZE);
        frames.focus(fields(false), 1);
        frames.send(fields(true), []);
        frames.focus(fields(false), 0);
        assert!(frames.is_focused(fields(false), "first"));
        // One without a name gets it back too.
        frames.focus(fields(false), 2);
        frames.send(fields(true), []);
        frames.send(fields(false), []);
        let enter = testing::press_named(keyboard::Modifiers::empty(), keyboard::key::Named::Enter);
        assert_eq!(frames.send(fields(false), [enter]), ["pressed"]);
    }

    /// Whether two pictures differ in these columns.
    fn differ(
        one: &testing::Picture,
        other: &testing::Picture,
        columns: std::ops::Range<usize>,
    ) -> bool {
        let width = one.width as usize * 4;
        let columns = columns.start * 4..columns.end * 4;
        let mut rows = one.pixels.chunks(width).zip(other.pixels.chunks(width));
        rows.any(|(one, other)| one[columns.clone()] != other[columns.clone()])
    }

    #[test]
    fn nothing_that_floats_reaches_an_open_dialog() {
        for name in ["dark", "light", "canard"] {
            let scheme = theme::scheme::find(name).unwrap();
            let theme = Theme::from(&scheme);
            let shut = |pointer| testing::picture(window(false), SIZE, pointer, &theme, 1.0);
            let (hovered, idle) = (shut(Some(POINTER)), shut(None));
            assert!(differ(&hovered, &idle, 200..400), "there is a tooltip");
            assert!(differ(&hovered, &idle, 500..600), "there is a toolbar");

            let opened = |pointer| {
                let views = [(window(false), pointer), (window(true), pointer)];
                testing::picture_in_turn(views, SIZE, &theme)
            };
            let (hovered, idle) = (opened(Some(POINTER)), opened(None));
            assert!(!differ(&hovered, &idle, 0..600), "{name}");
        }
    }

    #[test]
    fn what_floats_does_not_come_back_without_the_pointer() {
        let theme = testing::theme();
        let views = [
            (window(false), Some(POINTER)),
            (window(true), Some((10.0, 10.0))),
            // Escape closes it, so the message hears nothing of a pointer.
            (window(false), None),
        ];
        let closed = testing::picture_in_turn(views, SIZE, &theme);
        let idle = testing::picture(window(false), SIZE, None, &theme, 1.0);
        assert!(!differ(&closed, &idle, 0..600));
    }
}
