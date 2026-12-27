//! A view under test.

use std::sync::Arc;
use std::time::Instant;

use iced::advanced::renderer::{self, Headless as _};
use iced::advanced::widget::operation::{self, Operation, Outcome};
use iced::event::Status;
use iced::theme::Base as _;
use iced::{Event, Font, Point, Size, keyboard, mouse, window};
use iced_test::core::shell;
use iced_test::runtime::user_interface::{Cache, UserInterface};
use iced_test::selector::Bounded;
use iced_test::{Error, Selector, simulator};

use super::{Picture, Shared};
use crate::{Element, Renderer, Theme};

/// A view under test.
///
/// It works like `iced_test::Simulator`, but that one always creates its own
/// renderer, and this one can reuse one.
pub struct View<'a, Message> {
    interface: UserInterface<'a, Message, Theme, Renderer>,
    renderer: Shared,
    size: Size,
    cursor: mouse::Cursor,
    messages: shell::Bus<Message>,
}

impl<'a, Message: 'a> View<'a, Message> {
    pub(super) fn new(element: Element<'a, Message>, size: Size, font: Font) -> Self {
        let mut renderer = Shared::new(font);
        Self {
            interface: UserInterface::build(element, size, Cache::default(), &mut renderer),
            renderer,
            size,
            cursor: mouse::Cursor::Unavailable,
            messages: shell::Bus::new(),
        }
    }

    /// Find the element that matches this selector.
    pub fn find<S>(&mut self, selector: S) -> Result<S::Output, Error>
    where
        S: Selector + Send,
        S::Output: Clone + Send,
    {
        let description = selector.description();
        let mut find = selector.find();
        self.operate(&mut operation::black_box(&mut find));
        match find.finish() {
            Outcome::Some(Some(found)) => Ok(found),
            _ => Err(Error::SelectorNotFound {
                selector: description,
            }),
        }
    }

    /// Set the position of the pointer, without sending an event.
    pub fn point_at(&mut self, position: impl Into<Point>) {
        self.cursor = mouse::Cursor::Available(position.into());
    }

    /// Run an operation on the widgets.
    pub fn operate(&mut self, operation: &mut dyn Operation) {
        self.interface.operate(&self.renderer, operation);
    }

    /// Click the center of the element that matches this selector.
    pub fn click<S>(&mut self, selector: S) -> Result<S::Output, Error>
    where
        S: Selector + Send,
        S::Output: Bounded + Clone + Send + Sync + 'static,
    {
        let target = self.find(selector)?;
        let Some(bounds) = target.visible_bounds() else {
            return Err(Error::TargetNotVisible {
                target: Arc::new(target),
            });
        };
        self.point_at(bounds.center());
        self.simulate(simulator::click());
        Ok(target)
    }

    /// Press and release a key.
    pub fn tap_key(&mut self, key: impl Into<keyboard::Key>) -> Status {
        let statuses = self.simulate(simulator::tap_key(key, None));
        statuses.first().copied().unwrap_or(Status::Ignored)
    }

    /// Type a text on the keyboard.
    pub fn typewrite(&mut self, text: &str) -> Status {
        let statuses = self.simulate(simulator::typewrite(text));
        statuses.into_iter().fold(Status::Ignored, Status::merge)
    }

    /// Send these events to the view.
    pub fn simulate(&mut self, events: impl IntoIterator<Item = Event>) -> Vec<Status> {
        let events: Vec<Event> = events.into_iter().collect();
        let (_, statuses) = self.interface.update(
            &iced_test::core::window::Headless,
            &shell::Waker::noop(),
            &events,
            self.cursor,
            &mut self.renderer,
            &mut self.messages,
        );
        statuses
    }

    /// Draw the view in its current state.
    pub fn draw(&mut self, theme: &Theme) {
        let now = window::Event::RedrawRequested(Instant::now());
        self.simulate([Event::Window(now)]);
        let style = renderer::Style {
            text_color: theme.base().text_color,
        };
        let renderer = self.renderer.draw();
        self.interface.draw(renderer, theme, &style, self.cursor);
    }

    /// Draw the view at a scale of 2.
    pub fn snapshot(&mut self, theme: &Theme) -> Picture {
        self.draw(theme);
        let scale = 2.0;
        let size = Size::new(
            (self.size.width * scale).round() as u32,
            (self.size.height * scale).round() as u32,
        );
        let background = theme.base().background_color;
        Picture {
            #[cfg(test)]
            software: self.renderer.name() == "vello_cpu",
            pixels: self.renderer.draw().screenshot(size, scale, background),
            width: size.width,
            height: size.height,
        }
    }

    /// Take the messages that the view has published so far.
    pub fn drain(&mut self) -> impl Iterator<Item = Message> {
        self.messages.drain().map(|(message, _)| message)
    }

    /// The messages that the view has published.
    pub fn into_messages(self) -> impl Iterator<Item = Message> + use<Message> {
        self.messages.into_iter()
    }
}
