//! Rendering without a window, for tests.

mod shared;
mod view;

use std::sync::Once;
use std::time::{Duration, Instant};

use iced::advanced::graphics::text::font_system;
use iced::advanced::renderer::{self, Headless as _};
use iced::advanced::widget::Id;
use iced::advanced::widget::operation::{self, Operation, Outcome};
use iced::theme::Base as _;
use iced::{Event, Font, Point, Rectangle, Size, Task, edit, keyboard, mouse, window};
use iced_test::futures::futures::{StreamExt, executor, stream};
use iced_test::runtime::user_interface::{Cache, State, UserInterface};
use iced_test::runtime::{self, Action, task};
use iced_test::{Selector, core};

use crate::component::window::HAS_TITLE_BAR;
use crate::content::markdown;
use crate::{Element, Renderer, Theme, font, icon, theme};

use shared::Shared;
pub use view::View;

/// The height of the title bar that only macOS has, for tests that click at a
/// position below it.
pub const TITLE_BAR: f32 = if HAS_TITLE_BAR { theme::TITLE_BAR } else { 0.0 };

/// Lay out `element` in a window of this size, with the app's fonts and
/// icons.
pub fn view<'a, Message: 'a>(element: Element<'a, Message>, size: (f32, f32)) -> View<'a, Message> {
    load_fonts();
    View::new(element, size.into(), font::BODY)
}

/// Like [`view`], but with iced's own default font, for components that don't
/// use the app's default font.
#[cfg(test)]
pub(crate) fn plain<'a, Message: 'a>(
    element: impl Into<Element<'a, Message>>,
    size: (f32, f32),
) -> View<'a, Message> {
    View::new(element.into(), size.into(), Font::DEFAULT)
}

/// Load the app's fonts and icons, unless they are loaded already. All
/// renderers share them.
fn load_fonts() {
    let mut system = font_system().write().expect("the fonts are not poisoned");
    for file in font::FILES {
        system.load_font(file.into());
    }
}

/// The theme for tests in which the theme doesn't matter.
pub fn theme() -> Theme {
    Theme::from(&theme::scheme::DARK)
}

/// The colors of code that go with [`theme`]. Views with code need them, so this
/// also loads the highlighter for Rust.
pub fn palette() -> theme::code::Palette {
    load_highlighter();
    (&theme::scheme::DARK).into()
}

/// Load the highlighter for Rust, and wait for it. Views that are created after
/// that show code in its colors, as the app does most of the time.
pub fn load_highlighter() {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| {
        executor::block_on(finish(markdown::load()));
    });
}

/// The text of an icon, to find it in a view by its name.
pub fn symbol(name: &str) -> &'static str {
    icon::ALL_ICONS
        .iter()
        .find_map(|&(icon, symbol)| (icon == name).then_some(symbol))
        .expect("the icon is listed in icons.toml")
}

/// An image of one pixel, like one from the clipboard.
pub fn bitmap() -> iced::clipboard::Image {
    iced::clipboard::Image {
        rgba: vec![0; 4].into(),
        size: iced::Size::new(1, 1),
    }
}

/// Move the pointer to a point of the view.
pub fn hover<'a, Message: 'a>(view: &mut View<'a, Message>, x: f32, y: f32) {
    let position = Point::new(x, y);
    view.point_at(position);
    let _ = view.simulate([Event::Mouse(mouse::Event::CursorMoved { position })]);
}

/// Scroll by a number of lines at the position of the pointer.
pub fn scroll<'a, Message: 'a>(view: &mut View<'a, Message>, lines: f32) {
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y: lines };
    let _ = view.simulate([Event::Mouse(mouse::Event::WheelScrolled { delta })]);
}

/// Paste, with the event that the menu bar sends.
pub fn paste<'a, Message: 'a>(view: &mut View<'a, Message>) {
    let _ = view.simulate([Event::Edit(edit::Command::Paste)]);
}

/// A key press of the key with this character on a US keyboard.
pub fn press(modifiers: keyboard::Modifiers, character: char) -> Event {
    use keyboard::key::{Code, Physical};

    let physical_key = match character {
        '1' => Physical::Code(Code::Digit1),
        '2' => Physical::Code(Code::Digit2),
        '9' => Physical::Code(Code::Digit9),
        '0' => Physical::Code(Code::Digit0),
        _ => Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
    };
    let text = character.to_string();
    let key = keyboard::Key::Character(text.as_str().into());
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key,
        location: keyboard::Location::Standard,
        modifiers,
        repeat: false,
        text: Some(text.into()),
    })
}

/// A key press of a named key, such as Enter.
pub fn press_named(modifiers: keyboard::Modifiers, name: keyboard::key::Named) -> Event {
    let key = keyboard::Key::Named(name);
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        repeat: false,
        text: None,
    })
}

/// Draw a frame. Only then does a view notice what has become visible by
/// scrolling.
pub fn redraw<'a, Message: 'a>(view: &mut View<'a, Message>) {
    let now = Instant::now();
    let _ = view.simulate([Event::Window(window::Event::RedrawRequested(now))]);
}

/// All texts in a view, in layout order.
pub fn words<'a, Message: 'a>(view: &mut View<'a, Message>) -> Vec<String> {
    texts(view).into_iter().map(|(words, _)| words).collect()
}

/// Click the last text with these words, such as the button of a dialog whose
/// title has the same words.
pub fn click_last<'a, Message: 'a>(view: &mut View<'a, Message>, words: &str) {
    let texts = texts(view);
    let last = texts.iter().rfind(|(text, _)| text == words);
    let (_, bounds) = last.expect("the words are in the view");
    let center = bounds.center();
    click(view, center.x, center.y);
}

fn texts<'a, Message: 'a>(view: &mut View<'a, Message>) -> Vec<(String, Rectangle)> {
    let mut words = Words(Vec::new());
    view.operate(&mut words);
    words.0
}

struct Words(Vec<(String, Rectangle)>);

impl Operation for Words {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &mut dyn operation::Text) {
        self.0.push((text.text().into_owned(), bounds));
    }
}

/// Let the animations of opening and closing finish.
pub fn wait<'a, Message: 'a>(view: &mut View<'a, Message>) {
    let start = Instant::now();
    for after in [0, 1, 2] {
        let frame = window::Event::RedrawRequested(start + Duration::from_secs(after));
        let _ = view.simulate([Event::Window(frame)]);
    }
}

/// Longer than the delay of anything that opens on hover, such as a tooltip.
const REST: Duration = Duration::from_millis(600);

/// Move the pointer to a point of the view and wait until everything that opens
/// on hover is open. This takes real time.
pub fn rest<'a, Message: 'a>(view: &mut View<'a, Message>, x: f32, y: f32) {
    hover(view, x, y);
    std::thread::sleep(REST);
    wait(view);
}

/// Click a point of the view.
pub fn click<'a, Message: 'a>(view: &mut View<'a, Message>, x: f32, y: f32) {
    hover(view, x, y);
    let _ = view.simulate(iced_test::simulator::click());
}

/// The events of a click, for [`Frames::send_at`].
pub fn left_click() -> impl IntoIterator<Item = Event> {
    iced_test::simulator::click()
}

/// Right-click the last visible text with these words.
pub fn click_right<'a, Message: 'a>(view: &mut View<'a, Message>, words: &str) {
    let mut find = Selector::find_all(words);
    view.operate(&mut operation::black_box(&mut find));
    let Outcome::Some(found) = Operation::finish(&find) else {
        panic!("the words are in the view");
    };
    let last = found.iter().rev().find_map(|it| it.visible_bounds());
    let center = last.expect("the words are in sight").center();
    click_right_at(view, center.x, center.y);
}

/// Right-click a point, including empty space that has no text to find.
pub fn click_right_at<'a, Message: 'a>(view: &mut View<'a, Message>, x: f32, y: f32) {
    hover(view, x, y);
    let _ = view.simulate([right_press()]);
}

fn right_press() -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
}

/// Press at the first of these points, and release at the last.
pub fn drag<'a, Message: 'a, const N: usize>(
    view: &mut View<'a, Message>,
    points: [(f32, f32); N],
) {
    let button =
        |event: fn(mouse::Button) -> mouse::Event| Event::Mouse(event(mouse::Button::Left));
    for (index, (x, y)) in points.into_iter().enumerate() {
        hover(view, x, y);
        if index == 0 {
            let _ = view.simulate([button(mouse::Event::ButtonPressed)]);
        }
    }
    let _ = view.simulate([button(mouse::Event::ButtonReleased)]);
}

/// One window that shows several states of the app in a row. As in the app,
/// widgets keep their state from one view to the next.
pub struct Frames {
    renderer: Shared,
    cache: Cache,
    size: Size,
}

impl Frames {
    /// Start with an empty window of this size.
    pub fn new(size: (f32, f32)) -> Self {
        Self {
            renderer: Shared::new(Font::DEFAULT),
            cache: Cache::default(),
            size: size.into(),
        }
    }

    /// Show a view, and scroll it up by a number of lines of 30 pixels, with
    /// the pointer in its middle. Returns the y position of the last text with
    /// these words, if it is visible.
    pub fn show<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        lines: f32,
        words: &str,
    ) -> Option<f32> {
        let delta = mouse::ScrollDelta::Pixels {
            x: 0.0,
            y: lines * 30.0,
        };
        let wheel = Event::Mouse(mouse::Event::WheelScrolled { delta });
        let wheel = (lines != 0.0).then_some(wheel);
        let middle = Point::new(self.size.width / 2.0, self.size.height / 2.0);
        self.frame(view, wheel, middle, words)
            .map(|bounds| bounds.y)
    }

    /// Show a view, and right-click at a point of it.
    pub fn right_press<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        (x, y): (f32, f32),
    ) {
        self.frame(view, Some(right_press()), Point::new(x, y), "");
    }

    /// Show a view, and move the pointer to its middle, where [`Self::show`]
    /// has it as well.
    pub fn point_at_middle<Message: 'static>(&mut self, view: Element<'_, Message>) {
        let position = Point::new(self.size.width / 2.0, self.size.height / 2.0);
        let moved = Event::Mouse(mouse::Event::CursorMoved { position });
        self.frame(view, Some(moved), position, "");
    }

    /// Show a view, and return the bounds of the last text with these words.
    pub fn find<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        words: &str,
    ) -> Option<Rectangle> {
        self.frame(view, None, Point::ORIGIN, words)
    }

    /// Show a view and send it these events. Returns the messages it publishes.
    pub fn send<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        events: impl IntoIterator<Item = Event>,
    ) -> Vec<Message> {
        self.update(view, events, Point::ORIGIN, |_, _| ()).0
    }

    /// Like [`Self::send`], with the pointer at a point of the view.
    pub fn send_at<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        events: impl IntoIterator<Item = Event>,
        pointer: Point,
    ) -> Vec<Message> {
        self.update(view, events, pointer, |_, _| ()).0
    }

    /// Show a view, and focus one of its widgets. `position` counts only the
    /// widgets that can have the focus.
    pub fn focus<Message: 'static>(&mut self, view: Element<'_, Message>, position: usize) {
        let focus = |ui: &mut UserInterface<'_, Message, Theme, Renderer>, renderer: &Renderer| {
            ui.operate(renderer, &mut operation::focusable::unfocus());
            for _ in 0..=position {
                advance(|operation| ui.operate(renderer, operation));
            }
        };
        self.update(view, [], Point::ORIGIN, focus);
    }

    /// Run a task to its end, and apply its operations to the widgets of a
    /// view. Returns the messages it publishes.
    pub async fn run<'a, Message: 'static>(
        &mut self,
        view: impl Fn() -> Element<'a, Message>,
        task: Task<Message>,
    ) -> Vec<Message> {
        let mut messages = Vec::new();
        let Some(mut actions) = task::into_stream(task) else {
            return messages;
        };
        while let Some(action) = actions.next().await {
            // The task waits for the result of each operation.
            if let Action::Widget(operation) = action {
                self.update(view(), [], Point::ORIGIN, |ui, renderer| {
                    chain(operation, |operation| ui.operate(renderer, operation));
                });
            } else if let Some(message) = output(action) {
                messages.push(message);
            }
        }
        messages
    }

    /// Show a view, and return whether the widget with this id has the focus.
    pub fn is_focused<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        name: &'static str,
    ) -> bool {
        let find = |ui: &mut UserInterface<'_, Message, Theme, Renderer>, renderer: &Renderer| {
            let mut find = operation::focusable::is_focused(Id::new(name));
            ui.operate(renderer, &mut operation::black_box(&mut find));
            matches!(find.finish(), Outcome::Some(true))
        };
        self.update(view, [], Point::ORIGIN, find).1
    }

    fn frame<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        event: Option<Event>,
        pointer: Point,
        words: &str,
    ) -> Option<Rectangle> {
        let find = |ui: &mut UserInterface<'_, Message, Theme, Renderer>, renderer: &Renderer| {
            let mut find = Selector::find_all(words);
            ui.operate(renderer, &mut operation::black_box(&mut find));
            match Operation::finish(&find) {
                Outcome::Some(found) => found,
                _ => Vec::new(),
            }
        };
        let (_, found) = self.update(view, event, pointer, find);
        found.last()?.visible_bounds()
    }

    /// Show a view, send it these events, and then run `find` on it.
    fn update<Message: 'static, T>(
        &mut self,
        view: Element<'_, Message>,
        events: impl IntoIterator<Item = Event>,
        pointer: Point,
        find: impl FnOnce(&mut UserInterface<'_, Message, Theme, Renderer>, &Renderer) -> T,
    ) -> (Vec<Message>, T) {
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(view, self.size, cache, &mut self.renderer);
        let frame = window::Event::RedrawRequested(Instant::now());
        let events: Vec<Event> = [Event::Window(frame)].into_iter().chain(events).collect();
        let mut bus = core::shell::Bus::new();
        let _ = ui.update(
            &core::window::Headless,
            &core::shell::Waker::noop(),
            &events,
            mouse::Cursor::Available(pointer),
            &mut self.renderer,
            &mut bus,
        );
        let found = find(&mut ui, &self.renderer);
        self.cache = ui.into_cache();
        (bus.drain().map(|(message, _)| message).collect(), found)
    }
}

/// Move the focus to the next field, as the Tab key does in the app.
pub fn focus_next<'a, Message: 'a>(view: &mut View<'a, Message>) {
    advance(|operation| view.operate(operation));
}

fn advance(operate: impl FnMut(&mut dyn Operation)) {
    chain(Box::new(operation::focusable::focus_next::<()>()), operate);
}

/// Run an operation, and all operations that it chains.
fn chain(first: Box<dyn Operation>, mut operate: impl FnMut(&mut dyn Operation)) {
    let mut next = Some(first);
    while let Some(mut operation) = next.take() {
        operate(operation.as_mut());
        if let Outcome::Chain(chained) = operation.finish() {
            next = Some(chained);
        }
    }
}

/// The message that this action publishes, if it is not one for the runtime.
fn output<Message>(action: Action<Message>) -> Option<Message> {
    match action {
        Action::Output(message) => Some(message),
        _ => None,
    }
}

/// Run a task to its end and collect the messages it publishes. Its operations
/// on widgets and on the window are ignored.
pub async fn finish<Message: 'static>(task: Task<Message>) -> Vec<Message> {
    let Some(mut actions) = task::into_stream(task) else {
        return Vec::new();
    };
    let mut messages = Vec::new();
    while let Some(action) = actions.next().await {
        if let Some(message) = output(action) {
            messages.push(message);
        }
    }
    messages
}

/// Run a task to its end. Returns whether it quits the app.
pub async fn quits<Message: 'static>(task: Task<Message>) -> bool {
    let Some(mut actions) = task::into_stream(task) else {
        return false;
    };
    let mut has_quit = false;
    while let Some(action) = actions.next().await {
        has_quit |= matches!(action, Action::Exit);
        let _ = output(action);
    }
    has_quit
}

/// What a task asks the system to do with a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Bring it to the front.
    Present(window::Id),
    Close(window::Id),
}

/// Run a task to its end and collect what it asks for.
pub async fn requests<Message: 'static>(task: Task<Message>) -> Vec<Request> {
    let request = async |action| match action {
        Action::Window(
            runtime::window::Action::GainFocus(id)
            | runtime::window::Action::RequestUserAttention(id, Some(_)),
        ) => Some(Request::Present(id)),
        Action::Window(runtime::window::Action::Close(id)) => Some(Request::Close(id)),
        _ => None,
    };
    let actions = stream::iter(task::into_stream(task)).flatten();
    actions.filter_map(request).collect().await
}

/// Run a task and return the first message it publishes.
pub async fn first<Message: 'static>(task: Task<Message>) -> Option<Message> {
    let mut actions = task::into_stream(task)?;
    while let Some(action) = actions.next().await {
        if let Some(message) = output(action) {
            return Some(message);
        }
    }
    None
}

/// A drawn view, as rows of pixels with red, green, blue and alpha.
pub struct Picture {
    /// Whether this picture was rasterized by Vello CPU.
    #[cfg(test)]
    pub(crate) software: bool,
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    /// Find the bars at the left edge of messages that are being replied to, in
    /// a picture with a scale of 1. Returns the x position and the vertical
    /// range of each.
    pub fn replies(&self, theme: &Theme) -> Vec<(u32, std::ops::Range<u32>)> {
        const MIN: u32 = 20;

        let accent = iced::Color::from(theme::mark(theme)).into_rgba8();
        let is_accent = |x: u32, y: u32| {
            let start = (y * self.width + x) as usize * 4;
            let mut parts = self.pixels[start..start + 3].iter().zip(accent);
            parts.all(|(found, wanted)| found.abs_diff(wanted) <= 2)
        };
        let is_edge = |x: u32, y: u32| {
            let columns = [x - 1, x, x + 1, x + 2].map(|x| is_accent(x, y));
            columns == [false, true, true, false]
        };
        let mut bars = Vec::new();
        for x in 1..self.width.saturating_sub(2) {
            let mut start = None;
            for y in 0..=self.height {
                match start {
                    None if y < self.height && is_edge(x, y) => start = Some(y),
                    Some(first) if y == self.height || !is_edge(x, y) => {
                        if y - first >= MIN {
                            bars.push((x, first..y));
                        }
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        bars
    }
}

/// Draw a view with the pointer at a point of it, at the `scale` of a display.
/// Borders, icons and emoji can look different at each scale.
pub fn picture<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    pointer: Option<(f32, f32)>,
    theme: &Theme,
    scale: f32,
) -> Picture {
    let stage = Stage::new(element, size, pointer, WAIT, theme.font_sans.medium);
    stage.draw(size, theme, scale)
}

/// Like [`picture`], after the pointer has stayed there for as long as in
/// [`rest`].
pub fn picture_rested<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    pointer: (f32, f32),
    theme: &Theme,
    scale: f32,
) -> Picture {
    let mut stage = Stage::new(element, size, Some(pointer), WAIT, theme.font_sans.medium);
    std::thread::sleep(REST);
    for after in [Duration::ZERO, WAIT] {
        let time = Instant::now() + after;
        stage.update(&[Event::Window(window::Event::RedrawRequested(time))]);
    }
    stage.draw(size, theme, scale)
}

/// The picture of `after`, once the user has right-clicked at a point of
/// `before`.
pub fn picture_after<'a, Message: 'a>(
    before: Element<'a, Message>,
    after: Element<'a, Message>,
    size: (f32, f32),
    point: (f32, f32),
    theme: &Theme,
    scale: f32,
) -> Picture {
    after_press(right_press(), [before, after], size, point, theme, scale)
}

/// Like [`picture_after`], with a left click.
pub fn picture_opened<'a, Message: 'a>(
    before: Element<'a, Message>,
    after: Element<'a, Message>,
    size: (f32, f32),
    point: (f32, f32),
    theme: &Theme,
    scale: f32,
) -> Picture {
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    after_press(press, [before, after], size, point, theme, scale)
}

fn after_press<'a, Message: 'a>(
    press: Event,
    [before, after]: [Element<'a, Message>; 2],
    size: (f32, f32),
    point: (f32, f32),
    theme: &Theme,
    scale: f32,
) -> Picture {
    let before = Stage::new(
        before,
        size,
        Some(point),
        Duration::ZERO,
        theme.font_sans.medium,
    );
    let pressed = before.after(&[press]);
    let stage = Stage::with_cache(after, size, None, WAIT, theme.font_sans.medium, pressed);
    stage.draw(size, theme, scale)
}

/// The picture of a view after a click at each of these points. The pointer
/// stays at the last one.
pub fn picture_clicked<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    points: &[(f32, f32)],
    theme: &Theme,
) -> Picture {
    let mut stage = Stage::new(element, size, None, WAIT, theme.font_sans.medium);
    let start = Instant::now();
    for (after, point) in (1..).zip(points) {
        let position = Point::from(*point);
        stage.cursor = mouse::Cursor::Available(position);
        stage.update(&[Event::Mouse(mouse::Event::CursorMoved { position })]);
        stage.update(&iced_test::simulator::click().collect::<Vec<_>>());
        for half in [0, 500] {
            let time = start + WAIT * after + Duration::from_millis(half);
            stage.update(&[Event::Window(window::Event::RedrawRequested(time))]);
        }
    }
    stage.draw(size, theme, 1.0)
}

/// A view, and the position of the pointer over it.
pub type Turn<'a, Message> = (Element<'a, Message>, Option<(f32, f32)>);

/// Show some views one after the other, and return the picture of the last one.
pub fn picture_in_turn<'a, Message: 'a, const N: usize>(
    views: [Turn<'a, Message>; N],
    size: (f32, f32),
    theme: &Theme,
) -> Picture {
    let mut views = views.into_iter();
    let (first, pointer) = views.next().expect("there is a view");
    let mut stage = Stage::new(first, size, pointer, WAIT, theme.font_sans.medium);
    for (view, pointer) in views {
        stage = Stage::with_cache(
            view,
            size,
            pointer,
            WAIT,
            theme.font_sans.medium,
            stage.after(&[]),
        );
        for _ in 0..2 {
            // Fade-out animations take real time.
            std::thread::sleep(Duration::from_millis(200));
            let now = Event::Window(window::Event::RedrawRequested(Instant::now()));
            stage.update(&[now]);
        }
    }
    stage.draw(size, theme, 1.0)
}

/// The picture of a view after a click at a point of it, for example to focus a
/// text field. The text cursor blinks, and the picture is taken while it is
/// visible.
pub fn picture_focused<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    point: (f32, f32),
    theme: &Theme,
) -> Picture {
    let button =
        |event: fn(mouse::Button) -> mouse::Event| Event::Mouse(event(mouse::Button::Left));
    let click = [
        button(mouse::Event::ButtonPressed),
        button(mouse::Event::ButtonReleased),
    ];
    let mut stage = Stage::new(element, size, Some(point), WAIT, theme.font_sans.medium);
    stage.update(&click);
    let now = Event::Window(window::Event::RedrawRequested(Instant::now()));
    stage.update(&[now]);
    stage.cursor = mouse::Cursor::Unavailable;
    stage.draw(size, theme, 1.0)
}

/// Draw a view when the pointer has been at a point of it for the time `after`.
pub fn snapshot<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    pointer: Option<(f32, f32)>,
    theme: &Theme,
    after: Duration,
) -> Picture {
    Stage::new(element, size, pointer, after, theme.font_sans.medium).draw(size, theme, 1.0)
}

/// Long enough for all fade-in animations to finish.
const WAIT: Duration = Duration::from_secs(2);

/// The mouse cursor at a point of a view.
pub fn interaction<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    pointer: (f32, f32),
) -> mouse::Interaction {
    match Stage::new(element, size, Some(pointer), WAIT, font::BODY).state {
        State::Updated {
            mouse_interaction, ..
        } => mouse_interaction,
        State::Outdated => panic!("the view does not settle"),
    }
}

/// Whether a view is drawn again when the pointer moves between two points.
pub fn redraws<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    from: (f32, f32),
    to: (f32, f32),
) -> bool {
    let mut stage = Stage::new(element, size, Some(from), WAIT, font::BODY);
    let position = Point::from(to);
    stage.cursor = mouse::Cursor::Available(position);
    match stage.update(&[Event::Mouse(mouse::Event::CursorMoved { position })]) {
        State::Updated { redraw_request, .. } => redraw_request != window::RedrawRequest::Wait,
        State::Outdated => true,
    }
}

/// A view after some time has passed, with its renderer.
struct Stage<'a, Message> {
    interface: UserInterface<'a, Message, Theme, Renderer>,
    renderer: Shared,
    cursor: mouse::Cursor,
    state: State,
}

impl<'a, Message: 'a> Stage<'a, Message> {
    fn draw(mut self, size: (f32, f32), theme: &Theme, scale: f32) -> Picture {
        let base = theme.base();
        let style = renderer::Style {
            text_color: base.text_color,
        };
        let Stage {
            interface,
            renderer,
            cursor,
            ..
        } = &mut self;
        let renderer = renderer.draw();
        let physical = Size::new(
            (size.0 * scale).round() as u32,
            (size.1 * scale).round() as u32,
        );
        // Images are uploaded during the first frame, and only visible in a
        // later one.
        interface.draw(renderer, theme, &style, *cursor);
        let _ = renderer.screenshot(physical, scale, base.background_color);
        std::thread::sleep(Duration::from_millis(50));
        interface.draw(renderer, theme, &style, *cursor);
        Picture {
            #[cfg(test)]
            software: renderer.name() == "vello_cpu",
            pixels: renderer.screenshot(physical, scale, base.background_color),
            width: physical.width,
            height: physical.height,
        }
    }

    fn new(
        element: Element<'a, Message>,
        size: (f32, f32),
        pointer: Option<(f32, f32)>,
        time: Duration,
        font: Font,
    ) -> Self {
        Self::with_cache(element, size, pointer, time, font, Cache::default())
    }

    /// The state of the widgets after these events.
    fn after(mut self, events: &[Event]) -> Cache {
        let _ = self.update(events);
        self.interface.into_cache()
    }

    fn update(&mut self, events: &[Event]) -> State {
        self.interface
            .update(
                &core::window::Headless,
                &core::shell::Waker::noop(),
                events,
                self.cursor,
                &mut self.renderer,
                &mut core::shell::Bus::new(),
            )
            .0
    }

    fn with_cache(
        element: Element<'a, Message>,
        size: (f32, f32),
        pointer: Option<(f32, f32)>,
        time: Duration,
        font: Font,
        cache: Cache,
    ) -> Self {
        load_fonts();
        let mut renderer = Shared::new(font);
        let mut interface = UserInterface::build(element, Size::from(size), cache, &mut renderer);
        let position = pointer.map(Point::from);
        let cursor = position.map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available);
        let moved = position.map(|position| Event::Mouse(mouse::Event::CursorMoved { position }));
        let mut update = |event: Event| {
            interface
                .update(
                    &core::window::Headless,
                    &core::shell::Waker::noop(),
                    &[event],
                    cursor,
                    &mut renderer,
                    &mut core::shell::Bus::new(),
                )
                .0
        };
        let start = Instant::now();
        if let Some(moved) = moved {
            let _ = update(moved);
        }
        let frame = |after| Event::Window(window::Event::RedrawRequested(start + after));
        let _ = update(frame(Duration::ZERO));
        let state = update(frame(time));
        Self {
            interface,
            renderer,
            cursor,
            state,
        }
    }
}
