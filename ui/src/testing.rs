//! Rendering without a window, for tests.

mod loan;
mod view;

use std::time::{Duration, Instant};

use iced::advanced::graphics::text::font_system;
use iced::advanced::renderer::{self, Headless as _};
use iced::advanced::widget::Id;
use iced::advanced::widget::operation::{self, Operation, Outcome};
use iced::theme::Base as _;
use iced::{Event, Font, Point, Rectangle, Size, Task, edit, keyboard, mouse, window};
use iced_test::futures::futures::StreamExt;
use iced_test::runtime::task;
use iced_test::runtime::user_interface::{Cache, State, UserInterface};
use iced_test::{Selector, core};

use crate::component::window::HAS_TITLE_BAR;
use crate::{Element, Renderer, Theme, font, icon, theme};

use loan::Loan;
pub use view::View;

/// The height of the strip that only some systems have along the top, for tests
/// that click at a place below it.
pub const TITLE_BAR: f32 = if HAS_TITLE_BAR { theme::TITLE_BAR } else { 0.0 };

/// Lay out `element` in a window of this size, with the app's fonts and
/// icons.
pub fn view<'a, Message: 'a>(element: Element<'a, Message>, size: (f32, f32)) -> View<'a, Message> {
    load_fonts();
    View::new(element, size.into(), font::BODY)
}

/// The same with the font that iced has by itself, for the parts that get no
/// font from the app.
#[cfg(test)]
pub(crate) fn plain<'a, Message: 'a>(
    element: impl Into<Element<'a, Message>>,
    size: (f32, f32),
) -> View<'a, Message> {
    View::new(element.into(), size.into(), Font::DEFAULT)
}

/// Load the app's fonts and icons, unless they are there. All renderers share
/// them.
fn load_fonts() {
    let mut system = font_system().write().expect("the fonts are not poisoned");
    for file in font::FILES {
        system.load_font(file.into());
    }
}

/// The theme that tests draw with where it does not matter.
pub fn theme() -> Theme {
    Theme::from(&theme::scheme::DARK)
}

/// The colors of code that go with [`theme`].
pub fn inks() -> theme::code::Inks {
    (&theme::scheme::DARK).into()
}

/// The text of a named icon, to find it in a view.
pub fn symbol(name: &str) -> &'static str {
    icon::ALL_ICONS
        .iter()
        .find_map(|&(icon, symbol)| (icon == name).then_some(symbol))
        .expect("the icon is listed in icons.toml")
}

/// A picture of one pixel, as if it was copied.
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

/// Turn the wheel where the pointer is, by a number of lines.
pub fn scroll<'a, Message: 'a>(view: &mut View<'a, Message>, lines: f32) {
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y: lines };
    let _ = view.simulate([Event::Mouse(mouse::Event::WheelScrolled { delta })]);
}

/// Paste, as the menu bar asks for it.
pub fn paste<'a, Message: 'a>(view: &mut View<'a, Message>) {
    let _ = view.simulate([Event::Edit(edit::Command::Paste)]);
}

/// Someone presses the key with this character, as it is on the keyboard of
/// the United States.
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

/// Someone presses a key that has a name.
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

/// Draw a frame, which is when a view notices what scrolled into sight.
pub fn redraw<'a, Message: 'a>(view: &mut View<'a, Message>) {
    let now = Instant::now();
    let _ = view.simulate([Event::Window(window::Event::RedrawRequested(now))]);
}

/// The text in a view, in the order it is laid out.
pub fn words<'a, Message: 'a>(view: &mut View<'a, Message>) -> Vec<String> {
    texts(view).into_iter().map(|(words, _)| words).collect()
}

/// Click the last text with these words, such as the button of a dialog that
/// has the same title.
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

/// Give what opens and closes the time it takes.
pub fn settle<'a, Message: 'a>(view: &mut View<'a, Message>) {
    let start = Instant::now();
    for after in [0, 1, 2] {
        let frame = window::Event::RedrawRequested(start + Duration::from_secs(after));
        let _ = view.simulate([Event::Window(frame)]);
    }
}

/// How long the pointer rests before what waits for that opens.
const REST: Duration = Duration::from_millis(300);

/// Move the pointer to a point of the view, and let it rest there. That goes by
/// the clock.
pub fn rest<'a, Message: 'a>(view: &mut View<'a, Message>, x: f32, y: f32) {
    hover(view, x, y);
    std::thread::sleep(REST);
    settle(view);
}

/// Click a point of the view.
pub fn click<'a, Message: 'a>(view: &mut View<'a, Message>, x: f32, y: f32) {
    hover(view, x, y);
    let _ = view.simulate(iced_test::simulator::click());
}

/// What a click is made of, for [`Frames::send_at`].
pub fn left_click() -> impl IntoIterator<Item = Event> {
    iced_test::simulator::click()
}

/// Press the right button on the last text in sight with these words.
pub fn click_right<'a, Message: 'a>(view: &mut View<'a, Message>, words: &str) {
    let mut find = Selector::find_all(words);
    view.operate(&mut operation::black_box(&mut find));
    let Outcome::Some(found) = Operation::finish(&find) else {
        panic!("the words are in the view");
    };
    let last = found.iter().rev().find_map(|it| it.visible_bounds());
    let center = last.expect("the words are in sight").center();
    hover(view, center.x, center.y);
    let _ = view.simulate([right_press()]);
}

fn right_press() -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
}

/// Press at the first of these points, and let go at the last.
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

/// One window through several states of the app, as when it runs: what widgets
/// remember goes on from each view to the next.
pub struct Frames {
    renderer: Loan,
    cache: Cache,
    size: Size,
}

impl Frames {
    /// Start with an empty window of this size.
    pub fn new(size: (f32, f32)) -> Self {
        Self {
            renderer: Loan::new(Font::DEFAULT),
            cache: Cache::default(),
            size: size.into(),
        }
    }

    /// Show a view, and scroll it up by some lines of 30 pixels in its middle.
    /// Returns how far down the last of these words are, if they are in sight.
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

    /// Show a view, and press the right button at a point of it.
    pub fn right_press<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        (x, y): (f32, f32),
    ) {
        self.frame(view, Some(right_press()), Point::new(x, y), "");
    }

    /// Show a view, and move the pointer to its middle, where [`Self::show`]
    /// has it too.
    pub fn point_at_middle<Message: 'static>(&mut self, view: Element<'_, Message>) {
        let position = Point::new(self.size.width / 2.0, self.size.height / 2.0);
        let moved = Event::Mouse(mouse::Event::CursorMoved { position });
        self.frame(view, Some(moved), position, "");
    }

    /// Show a view, and return where the last of these words are.
    pub fn find<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        words: &str,
    ) -> Option<Rectangle> {
        self.frame(view, None, Point::ORIGIN, words)
    }

    /// Show a view and have it hear of these events. Returns what it publishes.
    pub fn send<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        events: impl IntoIterator<Item = Event>,
    ) -> Vec<Message> {
        self.look(view, events, Point::ORIGIN, |_, _| ()).0
    }

    /// The same with the pointer at a point of the view.
    pub fn send_at<Message: 'static>(
        &mut self,
        view: Element<'_, Message>,
        events: impl IntoIterator<Item = Event>,
        pointer: Point,
    ) -> Vec<Message> {
        self.look(view, events, pointer, |_, _| ()).0
    }

    /// Show a view, and move the focus to the widget at this position among
    /// those that can have it.
    pub fn focus<Message: 'static>(&mut self, view: Element<'_, Message>, position: usize) {
        let focus = |ui: &mut UserInterface<'_, Message, Theme, Renderer>, renderer: &Renderer| {
            ui.operate(renderer, &mut operation::focusable::unfocus());
            for _ in 0..=position {
                advance(|operation| ui.operate(renderer, operation));
            }
        };
        self.look(view, [], Point::ORIGIN, focus);
    }

    /// Show a view, and do what a task asks of its widgets. Returns what it
    /// publishes.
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
            match action {
                iced_test::runtime::Action::Output(message) => messages.push(message),
                // The task waits for each of them.
                iced_test::runtime::Action::Widget(operation) => {
                    self.look(view(), [], Point::ORIGIN, |ui, renderer| {
                        chain(operation, |operation| ui.operate(renderer, operation));
                    });
                }
                _ => {}
            }
        }
        messages
    }

    /// Show a view, and return whether the widget with this name has the focus.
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
        self.look(view, [], Point::ORIGIN, find).1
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
        let (_, found) = self.look(view, event, pointer, find);
        found.last()?.visible_bounds()
    }

    /// Show a view, have it hear of these events, and look for something in it.
    fn look<Message: 'static, T>(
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

/// Do an operation, and all that follow from it.
fn chain(first: Box<dyn Operation>, mut operate: impl FnMut(&mut dyn Operation)) {
    let mut next = Some(first);
    while let Some(mut operation) = next.take() {
        operate(operation.as_mut());
        if let Outcome::Chain(chained) = operation.finish() {
            next = Some(chained);
        }
    }
}

/// Run a task to its end and collect the messages it published. What it asks
/// of widgets or of the window is dropped.
pub async fn finish<Message: 'static>(task: Task<Message>) -> Vec<Message> {
    let Some(mut actions) = task::into_stream(task) else {
        return Vec::new();
    };
    let mut messages = Vec::new();
    while let Some(action) = actions.next().await {
        if let iced_test::runtime::Action::Output(message) = action {
            messages.push(message);
        }
    }
    messages
}

/// Run a task up to the first message it publishes.
pub async fn first<Message: 'static>(task: Task<Message>) -> Option<Message> {
    let mut actions = task::into_stream(task)?;
    while let Some(action) = actions.next().await {
        if let iced_test::runtime::Action::Output(message) = action {
            return Some(message);
        }
    }
    None
}

/// A drawn view, as rows of red, green, blue and opacity.
pub struct Picture {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    /// Where the bars are at the edge of messages that are answered, in a
    /// picture with a scale of 1: how far from the left, and from where to
    /// where.
    pub fn answered(&self, theme: &Theme) -> Vec<(u32, std::ops::Range<u32>)> {
        const LEAST: u32 = 20;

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
                        if y - first >= LEAST {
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

/// Draw a view with the pointer at a point of it, as a display of this
/// `scale` shows it. Borders, icons and emoji can look different at each.
pub fn picture<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    pointer: Option<(f32, f32)>,
    theme: &Theme,
    scale: f32,
) -> Picture {
    let stage = Stage::new(element, size, pointer, SETTLED);
    stage.draw(size, theme, scale)
}

/// The same once the pointer has rested there for as long as in [`rest`].
pub fn picture_rested<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    pointer: (f32, f32),
    theme: &Theme,
    scale: f32,
) -> Picture {
    let mut stage = Stage::new(element, size, Some(pointer), SETTLED);
    std::thread::sleep(REST);
    for after in [Duration::ZERO, SETTLED] {
        let time = Instant::now() + after;
        stage.update(&[Event::Window(window::Event::RedrawRequested(time))]);
    }
    stage.draw(size, theme, scale)
}

/// The picture of a view that follows on a right press at a point of the view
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

/// The same for a left press.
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
    let before = Stage::new(before, size, Some(point), Duration::ZERO);
    let pressed = before.after(&[press]);
    let stage = Stage::with_cache(after, size, None, SETTLED, pressed);
    stage.draw(size, theme, scale)
}

/// The picture of a view after a click at each of these points. The pointer
/// stays at the last.
pub fn picture_clicked<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    points: &[(f32, f32)],
    theme: &Theme,
) -> Picture {
    let mut stage = Stage::new(element, size, None, SETTLED);
    let start = Instant::now();
    for (after, point) in (1..).zip(points) {
        let position = Point::from(*point);
        stage.cursor = mouse::Cursor::Available(position);
        stage.update(&[Event::Mouse(mouse::Event::CursorMoved { position })]);
        stage.update(&iced_test::simulator::click().collect::<Vec<_>>());
        for half in [0, 500] {
            let time = start + SETTLED * after + Duration::from_millis(half);
            stage.update(&[Event::Window(window::Event::RedrawRequested(time))]);
        }
    }
    stage.draw(size, theme, 1.0)
}

/// A view, and where the pointer is meanwhile.
pub type Turn<'a, Message> = (Element<'a, Message>, Option<(f32, f32)>);

/// The picture of the last of some views that take each other's place.
pub fn picture_in_turn<'a, Message: 'a, const N: usize>(
    views: [Turn<'a, Message>; N],
    size: (f32, f32),
    theme: &Theme,
) -> Picture {
    let mut views = views.into_iter();
    let (first, pointer) = views.next().expect("there is a view");
    let mut stage = Stage::new(first, size, pointer, SETTLED);
    for (view, pointer) in views {
        stage = Stage::with_cache(view, size, pointer, SETTLED, stage.after(&[]));
        for _ in 0..2 {
            // What fades out goes by the clock.
            std::thread::sleep(Duration::from_millis(200));
            let now = Event::Window(window::Event::RedrawRequested(Instant::now()));
            stage.update(&[now]);
        }
    }
    stage.draw(size, theme, 1.0)
}

/// The picture of a view after a click at a point of it, as when the text there
/// gets the focus. The cursor there blinks, and this is before it goes away.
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
    let mut stage = Stage::new(element, size, Some(point), SETTLED);
    stage.update(&click);
    let now = Event::Window(window::Event::RedrawRequested(Instant::now()));
    stage.update(&[now]);
    stage.cursor = mouse::Cursor::Unavailable;
    stage.draw(size, theme, 1.0)
}

/// Draw a view this long `after` the pointer came to a point of it.
pub fn moment<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    pointer: Option<(f32, f32)>,
    theme: &Theme,
    after: Duration,
) -> Picture {
    Stage::new(element, size, pointer, after).draw(size, theme, 1.0)
}

/// Long enough for what fades in to be there.
const SETTLED: Duration = Duration::from_secs(2);

/// What the pointer looks like at a point of a view.
pub fn interaction<'a, Message: 'a>(
    element: Element<'a, Message>,
    size: (f32, f32),
    pointer: (f32, f32),
) -> mouse::Interaction {
    match Stage::new(element, size, Some(pointer), SETTLED).state {
        State::Updated {
            mouse_interaction, ..
        } => mouse_interaction,
        State::Outdated => panic!("the view does not settle"),
    }
}

/// A view that had some time to change, with its renderer.
struct Stage<'a, Message> {
    interface: UserInterface<'a, Message, Theme, Renderer>,
    renderer: Loan,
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
        // Images are uploaded beside the first frame, and show in a later one.
        interface.draw(renderer, theme, &style, *cursor);
        let _ = renderer.screenshot(physical, scale, base.background_color);
        std::thread::sleep(Duration::from_millis(50));
        interface.draw(renderer, theme, &style, *cursor);
        Picture {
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
    ) -> Self {
        Self::with_cache(element, size, pointer, time, Cache::default())
    }

    /// What the widgets remember after these events.
    fn after(mut self, events: &[Event]) -> Cache {
        self.update(events);
        self.interface.into_cache()
    }

    fn update(&mut self, events: &[Event]) {
        let _ = self.interface.update(
            &core::window::Headless,
            &core::shell::Waker::noop(),
            events,
            self.cursor,
            &mut self.renderer,
            &mut core::shell::Bus::new(),
        );
    }

    fn with_cache(
        element: Element<'a, Message>,
        size: (f32, f32),
        pointer: Option<(f32, f32)>,
        time: Duration,
        cache: Cache,
    ) -> Self {
        load_fonts();
        let mut renderer = Loan::new(font::BODY);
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
