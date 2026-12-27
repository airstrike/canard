//! One message of a conversation: its author and time, the message it replies
//! to, its text, and its actions.

mod stage;

use std::borrow::Cow;
use std::iter;
use std::rc::Rc;

use iced::{Length, mouse};
use icedcn::theme::container::Style;
use icedcn::widget::popover::{Align, Side};
use icedcn::widget::text::Wrapping;
use icedcn::widget::{popover, reveal};
use icedcn::{Right, Top, Weight};

use super::anchor::{self, Edges};
use super::layer::{hover, top};
use super::listener::{is_escape, is_focus_change, listener};
use super::tooltip;
use super::{
    Tone, Toolbar, View, column, connector, container, context, emoji, reply, row, tag, text,
};
use crate::interaction::mouse_area;
use crate::{Alignment, Center, Element, Fill, Theme, Widget, font, layout, padding, theme};

pub use stage::{Failure, Stage};

/// The author and time of a message or group of messages.
pub struct Author<'a, Message> {
    name: Cow<'a, str>,
    avatar: Option<Element<'a, Message>>,
    time: Cow<'a, str>,
    tone: Tone,
    is_app: bool,
    on_menu: Option<Message>,
    on_press: Option<Rc<dyn Fn(Edges) -> Message + 'a>>,
}

/// The heading of a group of messages, with the author's name and avatar and
/// the `time` of the first message.
pub fn author<'a, Message>(
    name: impl Into<Cow<'a, str>>,
    avatar: Element<'a, Message>,
    time: impl Into<Cow<'a, str>>,
) -> Author<'a, Message> {
    Author {
        avatar: Some(avatar),
        ..compact(name, time)
    }
}

/// Show the time and name beside the message, without an avatar or heading.
pub fn compact<'a, Message>(
    name: impl Into<Cow<'a, str>>,
    time: impl Into<Cow<'a, str>>,
) -> Author<'a, Message> {
    Author {
        name: name.into(),
        avatar: None,
        time: time.into(),
        tone: Tone::Body,
        is_app: false,
        on_menu: None,
        on_press: None,
    }
}

impl<'a, Message: Clone + 'static> Author<'a, Message> {
    /// Set the color of the name.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Whether the author is a bot, which shows an "APP" tag.
    pub fn app(mut self, is_app: bool) -> Self {
        self.is_app = is_app;
        self
    }

    /// Set the message published for a press on the name or the avatar.
    pub fn on_press(mut self, on_press: impl Fn(Edges) -> Message + 'a) -> Self {
        self.on_press = Some(Rc::new(on_press));
        self
    }

    /// Set the message published for a right press on the name or the avatar.
    pub fn on_menu(mut self, on_menu: Message) -> Self {
        self.on_menu = Some(on_menu);
        self
    }

    /// The gutter beside the message and the optional heading above it.
    fn parts(self) -> (View<'a, Message>, Option<View<'a, Message>>) {
        let (on_menu, on_press) = (self.on_menu, self.on_press);
        let with_menu = |part: Element<'a, Message>| {
            let part = match &on_press {
                Some(on_press) => {
                    let on_press = Rc::clone(on_press);
                    anchor::pressable(part, move |edges| on_press(edges)).into()
                }
                None => part,
            };
            match &on_menu {
                Some(on_menu) => context::target(part, on_menu.clone()).into(),
                None => part,
            }
        };
        let Some(avatar) = self.avatar else {
            let time = text::caption(self.time)
                .font(font::MONO)
                .letter_spacing(0)
                .wrapping(Wrapping::None);
            let name = text::body(self.name.clone())
                .weight(Weight::Semibold)
                .style(self.tone);
            let name = with_menu(text::snug(name).into());
            let name = tooltip::tooltip(name, tooltip::Side::Top, self.name);
            let tag = self.is_app.then(tag::app);
            let label = row(iter::once(View::from(name)).chain(tag))
                .width(text::own())
                .spacing(4)
                .align_y(Center);
            let label = container(label).align_x(Right).width(Fill);
            let gutter = row![time, label]
                .width(compact_gutter())
                .padding(padding::left(theme::GUTTER_INSET).right(12))
                .spacing(theme::MARGIN)
                .align_y(Center);
            return (gutter.into(), None);
        };
        let gutter = container(with_menu(avatar))
            .width(theme::GUTTER)
            .padding(padding::left(theme::GUTTER_INSET).top(2));
        let name = text::snug(
            text::name(self.name)
                .weight(Weight::Semibold)
                .style(self.tone),
        );
        let tag = self
            .is_app
            .then(|| View::from(container(tag::app()).padding(padding::bottom(1.5))));
        let time = container(text::caption(self.time).wrapping(Wrapping::None))
            .padding(padding::bottom(1.5));
        let heading = row(iter::once(View::from(with_menu(name.into())))
            .chain(tag)
            .chain([time.into()]))
        .spacing(theme::MARGIN)
        .align_y(Alignment::End)
        .width(Fill);
        (gutter.into(), Some(heading.into()))
    }
}

/// Reserve at least three fifths of a narrow conversation for the text.
/// On wider panes, only the text column grows after the gutter reaches its cap.
fn compact_gutter() -> Length {
    Length::FillPortion(2).max(204)
}

const BODY: Length = Length::FillPortion(3);

/// A message, the first of a group or a later one.
pub struct Post<'a, Message> {
    body: Element<'a, Message>,
    pictures: Option<Element<'a, Message>>,
    links: Option<Element<'a, Message>>,
    author: Option<Author<'a, Message>>,
    reply: Option<(reply::Quote<'a>, Option<Message>)>,
    reactions: Vec<Element<'a, Message>>,
    actions: Option<Toolbar<'a, Message>>,
    picker: Option<(emoji::Picker<'a, Message>, Message)>,
    mention: bool,
    is_replying: bool,
    is_target: bool,
    stage: Stage<'a, Message>,
}

/// A message with this `body`, which continues the group of the message before
/// it.
pub fn post<'a, Message>(body: Element<'a, Message>) -> Post<'a, Message> {
    Post {
        body,
        pictures: None,
        links: None,
        author: None,
        reply: None,
        reactions: Vec::new(),
        actions: None,
        picker: None,
        mention: false,
        is_replying: false,
        is_target: false,
        stage: Stage::Arrived,
    }
}

impl<'a, Message> Post<'a, Message> {
    /// Show the author beside the message or above a new group.
    pub fn author(mut self, author: Author<'a, Message>) -> Self {
        self.author = Some(author);
        self
    }

    /// Show a quote of the message that this one replies to, above it. Pressing
    /// the quote publishes `on_press`, to go to the original message. It is
    /// `None` if that isn't possible.
    pub fn reply(mut self, quote: reply::Quote<'a>, on_press: Option<Message>) -> Self {
        self.reply = Some((quote, on_press));
        self
    }

    /// Show the pictures of the message below its text.
    pub fn pictures(mut self, pictures: Option<Element<'a, Message>>) -> Self {
        self.pictures = pictures;
        self
    }

    /// Show the link previews of the message below its pictures.
    pub fn links(mut self, links: Option<Element<'a, Message>>) -> Self {
        self.links = links;
        self
    }

    /// Show the reactions below everything else.
    pub fn reactions(mut self, reactions: Vec<Element<'a, Message>>) -> Self {
        self.reactions = reactions;
        self
    }

    /// Show this toolbar over the message on hover.
    pub fn actions(mut self, actions: Toolbar<'a, Message>) -> Self {
        self.actions = Some(actions);
        self
    }

    /// Show the emoji picker over the message. It stays open until `on_close`
    /// is handled, which is published when the picker is dismissed.
    pub fn picker(mut self, picker: emoji::Picker<'a, Message>, on_close: Message) -> Self {
        self.picker = Some((picker, on_close));
        self
    }

    /// Highlight the message, since the user just jumped to it.
    pub fn target(mut self, is_target: bool) -> Self {
        self.is_target = is_target;
        self
    }

    /// Highlight the message, since the user is writing a reply to it.
    pub fn replying(mut self, is_replying: bool) -> Self {
        self.is_replying = is_replying;
        self
    }

    /// Set whether the message was sent, is being sent or failed. The default is
    /// that it was sent.
    pub fn stage(mut self, stage: Stage<'a, Message>) -> Self {
        self.stage = stage;
        self
    }

    /// Highlight the message if it mentions the signed-in user.
    pub fn mention(mut self, mention: bool) -> Self {
        self.mention = mention;
        self
    }
}

/// The distance of the toolbar and the emoji picker from the right edge.
const INSET: f32 = 16.0;

impl<'a, Message: Clone + 'static> Post<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let is_compact = self.author.as_ref().is_some_and(|it| it.avatar.is_none());
        let (gutter, heading) = match self.author {
            Some(author) => author.parts(),
            None => (layout::space().width(theme::GUTTER).into(), None),
        };
        let starts_group = heading.is_some();
        let mut content: Vec<View<'a, Message>> = Vec::new();
        content.extend(heading);
        let body = container(self.body).width(Fill);
        content.push(body.style(self.stage.style()).into());
        content.extend(self.pictures.map(View::from));
        content.extend(self.stage.note());
        content.extend(self.links.map(View::from));
        if !self.reactions.is_empty() {
            let reactions = row(self.reactions).spacing(4).wrap();
            content.push(container(reactions).padding(padding::vertical(4)).into());
        }

        let content = row![gutter, column(content).width(BODY)]
            .align_y(Top)
            .width(Fill);
        let quote = self
            .reply
            .map(|(quote, on_press)| quoted(quote, on_press, is_compact));
        let post = column(quote.into_iter().chain([content.into()])).width(Fill);
        let padding = if is_compact {
            padding::vertical(1).right(theme::GUTTER_INSET)
        } else {
            padding::vertical(2).right(48)
        };
        let post = container(post).width(Fill).padding(padding);
        // Highlights for what the user is doing go before the one for a
        // mention.
        let mut post: Element<'a, Message> = if self.is_target {
            use theme::container::{target, target_edge};
            highlighted(post.into(), target, target_edge)
        } else if self.is_replying {
            use theme::container::{reply, reply_edge};
            highlighted(post.into(), reply, reply_edge)
        } else if self.mention {
            use theme::container::{mention, mention_edge};
            highlighted(post.into(), mention, mention_edge)
        } else {
            post.into()
        };

        if let Some(actions) = self.actions {
            post = with_actions(post, actions, is_compact);
        }
        if let Some((picker, on_close)) = self.picker {
            post = layout::stack![post, floating(picker, on_close)]
                .width(Fill)
                .into();
        }
        // The gap is outside the hover area, so the toolbar doesn't show there.
        let gap = if starts_group { theme::GROUP_GAP } else { 0.0 };
        container(post)
            .width(Fill)
            .padding(padding::top(gap))
            .into()
    }
}

/// Show `actions` at the top right of a row on hover.
pub(super) fn with_actions<'a, Message: Clone + 'static>(
    row: Element<'a, Message>,
    actions: Toolbar<'a, Message>,
    is_compact: bool,
) -> Element<'a, Message> {
    // In a compact row the first line can contain links all the way to the
    // right edge. Overlap only the padding so the toolbar is still reachable.
    let offset = if is_compact { -2.0 } else { -20.0 };
    let actions = reveal(row, actions).side_offset(offset).align_offset(INSET);
    hover(actions).boxed()
}

/// The quote above a reply, connected to its author.
fn quoted<'a, Message: Clone + 'static>(
    quote: reply::Quote<'a>,
    on_press: Option<Message>,
    is_compact: bool,
) -> View<'a, Message> {
    const HEIGHT: f32 = 22.0;

    let quote: Element<'a, Message> = quote.into();
    let quote = match on_press {
        Some(on_press) => mouse_area(quote)
            .on_press(on_press)
            .interaction(mouse::Interaction::Pointer)
            .into(),
        None => quote,
    };
    let connector = if is_compact {
        container(connector::above(0.0, (20.0, HEIGHT)).boxed())
            .padding(padding::right(4))
            .align_x(Right)
            .width(compact_gutter())
    } else {
        let middle = theme::GUTTER_INSET + theme::AVATAR / 2.0 - 1.0;
        container(connector::above(middle, (theme::GUTTER - 4.0, HEIGHT)).boxed())
            .padding(padding::right(4))
    };
    row![connector, container(quote).width(BODY)]
        .width(Fill)
        .align_y(Center)
        .into()
}

/// Highlight a message with a tint and a bar at the left edge.
fn highlighted<'a, Message: 'a>(
    post: Element<'a, Message>,
    tint: fn(&Theme) -> Style,
    edge: fn(&Theme) -> Style,
) -> Element<'a, Message> {
    let tint = container(post).width(Fill).style(tint);
    let bar = container(layout::space()).width(2).height(Fill).style(edge);
    layout::stack![tint, bar].width(Fill).into()
}

/// The open emoji picker, at the place of the toolbar.
fn floating<'a, Message: Clone + 'static>(
    picker: emoji::Picker<'a, Message>,
    on_close: Message,
) -> Element<'a, Message> {
    let on_leave = on_close.clone();
    let popover = top(popover(
        |_| layout::space().width(1).height(1),
        move |_| {
            let on_close = on_leave.clone();
            // This includes Escape in the search field, although the field
            // captures it.
            listener(picker.clone().into(), move |event, _| {
                (is_escape(event) || is_focus_change(event)).then(|| on_close.clone())
            })
            .boxed()
        },
    )
    .open(true)
    .on_open_change(move |_| on_close.clone())
    .side(Side::Bottom)
    .align(Align::End)
    .width(emoji::WIDTH));
    layout::right(popover.boxed())
        .padding(padding::right(INSET).top(18))
        .into()
}

super::element!(Post);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::toolbar;
    use iced::{Point, Rectangle};
    use iced_test::simulator;

    fn body<'a>() -> Element<'a, &'static str> {
        container(text::body("Hello")).into()
    }

    fn avatar<'a>() -> Element<'a, &'static str> {
        super::super::avatar(7, "Ada Lovelace").into()
    }

    /// A quote of a message by Bo.
    fn said<'a>(words: &str) -> reply::Quote<'a> {
        let words = reply::Piece::Words(words.into());
        reply::quote("Bo", [words], &crate::testing::theme())
    }

    #[test]
    fn the_actions_under_the_pointer_do_not_capture_escape() {
        use crate::testing;
        use iced::keyboard::key::Named;

        let post = post(body()).actions(toolbar().action(crate::icon::reply(), "Reply", "reply"));
        let window = container(Element::from(post))
            .padding(padding::top(60))
            .width(Fill)
            .height(Fill);
        let window = listener(window.into(), |event, _| is_escape(event).then_some("left"));
        let mut ui = testing::view(window.boxed(), (600.0, 200.0));
        testing::hover(&mut ui, 300.0, 70.0);
        testing::wait(&mut ui);
        assert!(ui.find(testing::symbol("reply")).is_ok());
        let _ = ui.tap_key(Named::Escape);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["left"]);
    }

    #[test]
    fn a_message_that_failed_can_be_sent_again_changed_or_dropped() {
        let failed = |on_retry, on_edit| {
            let failure = Failure {
                reason: "Lost.".into(),
                on_retry,
                on_edit,
                on_discard: "discard",
            };
            simulator(Element::from(post(body()).stage(Stage::Failed(failure))))
        };
        let mut ui = failed(Some("retry"), Some("edit"));
        assert!(ui.find("Hello").is_ok() && ui.find("Lost.").is_ok());
        for action in ["Retry", "Edit", "Discard"] {
            ui.click(action).unwrap();
        }
        let messages: Vec<&str> = ui.into_messages().collect();
        assert_eq!(messages, ["retry", "edit", "discard"]);

        // Without `on_retry` there is no Retry button. Without `on_edit` the
        // Edit button is disabled.
        let mut ui = failed(None, None);
        assert!(ui.find("Retry").is_err());
        ui.click("Edit").unwrap();
        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn only_the_color_of_the_text_says_that_a_message_is_being_sent() {
        let content = crate::content::markdown::parse(
            "Hello **you**, `code` and [this](https://a.example)\n\n```rust\nlet a = 1;\n```",
        );
        let theme = crate::testing::theme();
        let palette = crate::testing::palette();
        let draw = |stage| {
            let is_dim = matches!(stage, Stage::Sending { .. });
            let body = crate::content::markdown::view(
                &content,
                &theme,
                &palette,
                Vec::new(),
                is_dim,
                |_| "",
            );
            let post = post(body).stage(stage);
            crate::testing::picture(post.into(), (300.0, 160.0), None, &theme, 1.0).pixels
        };
        // The brightness of each pixel.
        let light = |pixels: &[u8]| -> Vec<u32> {
            let pixels = pixels.chunks(4);
            pixels
                .map(|it| it[..3].iter().map(|it| u32::from(*it)).sum())
                .collect()
        };
        let sending = light(&draw(Stage::Sending { is_late: false }));
        let arrived = light(&draw(Stage::Arrived));
        assert_ne!(sending, arrived);
        let is_dimmer = |(sending, arrived): (&u32, &u32)| sending <= arrived;
        assert!(sending.iter().zip(&arrived).all(is_dimmer));
        // Even its brightest pixel is dimmer than normal text.
        let most = |light: &[u32]| light.iter().copied().max().unwrap();
        assert!(most(&sending) * 4 < most(&arrived) * 3);
    }

    #[test]
    fn text_lines_up_whether_or_not_it_starts_a_group() {
        let left = |post: Post<'_, &'static str>| {
            let mut ui = simulator(Element::from(post));
            ui.find("Hello").unwrap().bounds().x
        };
        let first = left(post(body()).author(author("Ada", avatar(), "9:41 AM")));
        assert_eq!(first, theme::GUTTER);
        assert_eq!(first, left(post(body())));
        assert_eq!(
            first,
            left(post(body()).mention(true).reply(said("Hi"), None))
        );
        assert_eq!(first, left(post(body()).replying(true)));
    }

    #[test]
    fn compact_names_and_times_share_the_first_line_even_in_a_narrow_pane() {
        let positions = |name: &'static str, width| {
            let post = post(body()).author(compact(name, "09:41"));
            let mut ui = crate::testing::view(post.into(), (width, 100.0));
            let [clock, name, body] =
                ["09:41", name, "Hello"].map(|it| ui.find(it).unwrap().bounds());
            assert!(clock.x + clock.width < name.x);
            assert!(name.x + name.width < body.x);
            assert_eq!(name.y, body.y);
            assert!(body.y < 2.0);
            assert_eq!(name.height, body.height);
            assert!((clock.center_y() - body.center_y()).abs() < 1.0);
            (name.x + name.width, body.x)
        };
        for width in [theme::CONVERSATION_MIN, 600.0] {
            let short = positions("Ada", width);
            let long = positions("A very long name that cannot possibly fit here", width);
            assert!((short.0 - long.0).abs() < 1.0, "{short:?} {long:?}");
            assert_eq!(short.1, long.1);
            assert!(short.1 < width / 2.0);
        }
    }

    #[test]
    fn a_compact_reply_keeps_the_author_and_the_quote_clickable() {
        let author = compact("Ada", "09:41")
            .on_press(|_| "profile")
            .on_menu("menu");
        let reply = post(body()).author(author).reply(said("Hi"), Some("jump"));
        let mut ui = crate::testing::view(reply.into(), (theme::CONVERSATION_MIN, 100.0));
        let sender = ui.find("Bo").unwrap().bounds();
        let body = ui.find("Hello").unwrap().bounds();
        assert_eq!(sender.x, body.x);
        assert!(sender.y < body.y);
        ui.click("Ada").unwrap();
        crate::testing::click_right(&mut ui, "Ada");
        ui.click("Hi").unwrap();
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            ["profile", "menu", "jump"]
        );
    }

    #[test]
    fn a_long_name_leaves_room_for_the_app_tag_in_a_compact_row() {
        let author = compact("A very long bot name", "09:41").app(true);
        let post = post(body()).author(author);
        let mut ui = crate::testing::view(post.into(), (theme::CONVERSATION_MIN, 100.0));
        let [name, app, body] =
            ["A very long bot name", "APP", "Hello"].map(|it| ui.find(it).unwrap().bounds());
        assert!(name.width > 0.0 && name.x + name.width < app.x);
        assert!(app.width > 0.0 && app.x + app.width < body.x);
        assert!((app.center_y() - body.center_y()).abs() < 1.0);
    }

    #[test]
    fn compact_actions_leave_the_first_line_clear() {
        use crate::testing;
        let post = post(body())
            .author(compact("Ada", "09:41"))
            .actions(toolbar().action(crate::icon::reply(), "Reply", "reply"));
        let below = crate::component::column![layout::space().height(80), post].width(Fill);
        let mut ui = testing::view(below.into(), (400.0, 200.0));
        testing::hover(&mut ui, 360.0, 90.0);
        testing::wait(&mut ui);
        let reply = testing::symbol("reply");
        let icon = ui.find(reply).unwrap().bounds();
        assert!(icon.y + icon.height < ui.find("Hello").unwrap().bounds().y);
        ui.click(reply).unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["reply"]);
    }

    #[test]
    fn nothing_moves_when_a_reply_to_a_message_starts() {
        let place = |post: Post<'_, &'static str>| {
            let below = container(text::body("Below"));
            let column = column([post.into(), below.into()] as [View<'_, _>; 2]);
            let mut ui = simulator(Element::from(column));
            ["Hello", "Below"].map(|words| ui.find(words).unwrap().bounds())
        };
        for is_mention in [false, true] {
            let row = || post(body()).mention(is_mention);
            let first = || row().author(author("Ada", avatar(), "9:41 AM"));
            assert_eq!(place(row()), place(row().replying(true)));
            assert_eq!(place(first()), place(first().replying(true)));
        }
    }

    #[test]
    fn a_reply_shows_over_a_mention() {
        let theme = crate::testing::theme();
        let draw = |post: Post<'static, &'static str>| {
            crate::testing::picture(post.into(), (300.0, 40.0), None, &theme, 1.0).pixels
        };
        let replying = draw(post(body()).replying(true));
        assert!(replying == draw(post(body()).replying(true).mention(true)));
        assert!(replying != draw(post(body()).mention(true)));
        assert!(replying != draw(post(body())));
    }

    #[test]
    fn a_quote_sits_above_the_text_and_lines_up_with_it() {
        let post = post(body())
            .author(author("Ada", avatar(), "9:41 AM"))
            .reply(said("Hi"), None);
        let mut ui = simulator(Element::from(post));
        let mut bounds = |words: &str| -> Rectangle { ui.find(words).unwrap().bounds() };
        assert_eq!(bounds("Bo").x, bounds("Hello").x);
        assert!(bounds("Bo").y < bounds("Ada").y);
        assert!(bounds("Ada").y < bounds("Hello").y);
    }

    #[test]
    fn a_press_on_a_quote_opens_the_quoted_message() {
        let post = post(body())
            .author(author("Ada", avatar(), "9:41 AM"))
            .reply(said("Hi"), Some("led"));
        let mut ui = simulator(Element::from(post));
        for words in ["Hi", "Bo", "Hello"] {
            let _ = ui.click(words).unwrap();
        }
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["led", "led"]);
    }

    #[test]
    fn hovering_a_message_reveals_its_actions() {
        let post = post(body()).actions(toolbar().action(crate::icon::reply(), "Reply", "replied"));
        let below = crate::component::column![layout::space().height(80), post].width(Fill);
        let mut ui = simulator(Element::from(below));
        let reply = crate::testing::symbol("reply");
        assert!(ui.find(reply).is_err());
        ui.point_at(Point::new(200.0, 90.0));
        ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: Point::new(200.0, 90.0),
        })]);
        ui.click(reply).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["replied"]);
    }

    #[test]
    fn the_actions_stay_at_the_top_edge_of_a_message_that_grows() {
        let view = |height: f32| {
            let below = container(layout::space()).height(height);
            let post = post(body())
                .links(Some(below.into()))
                .actions(toolbar().action(crate::icon::reply(), "Reply", "replied"));
            crate::component::column![layout::space().height(80), post]
                .width(Fill)
                .into()
        };
        let reply = crate::testing::symbol("reply");
        // The pointer is in the middle of the view, over the message.
        let mut frames = crate::testing::Frames::new((600.0, 190.0));
        frames.point_at_middle::<&str>(view(0.0));
        let mut place = |height| frames.show::<&str>(view(height), 0.0, reply);
        let before = place(0.0).expect("the actions show under the pointer");
        assert!((60.0..90.0).contains(&before), "{before}");
        for height in [300.0, 300.0, 0.0] {
            assert_eq!(place(height), Some(before));
        }
    }

    #[test]
    fn only_the_toolbar_changes_under_the_pointer() {
        const SIZE: (f32, f32) = (600.0, 200.0);
        let draw = |pointer| {
            let post = post(body())
                .author(author("Ada", avatar(), "9:41 AM"))
                .actions(toolbar().action(crate::icon::reply(), "Reply", "replied"));
            let below = crate::component::column![layout::space().height(80), post].width(Fill);
            crate::testing::picture(below.into(), SIZE, pointer, &crate::testing::theme(), 1.0)
        };
        let (still, hovered) = (draw(None), draw(Some((200.0, 120.0))));
        assert_ne!(still.pixels, hovered.pixels, "the toolbar shows");
        // Everything outside the corner with the toolbar and its shadow is
        // unchanged.
        for (index, (before, after)) in still.pixels.iter().zip(&hovered.pixels).enumerate() {
            if index / 4 % 600 < 480 {
                assert_eq!(before, after, "at {}", index / 4);
            }
        }
    }

    #[test]
    fn choosing_from_the_open_picker_publishes_the_emoji() {
        let mut ui = picking();
        ui.click("\u{1F986}").unwrap();
        assert_eq!(messages(ui), ["chose 1"]);
    }

    fn picking<'a>() -> crate::testing::View<'a, String> {
        let choice = |id, characters: &'static str| emoji::Choice {
            id,
            name: "an emoji",
            symbol: emoji::Symbol::Characters(characters.into()),
        };
        let section = emoji::Section {
            title: "Birds",
            choices: vec![choice(0, "\u{1F989}"), choice(1, "\u{1F986}")],
        };
        let picker = emoji::picker(
            vec![section],
            "",
            |query| query,
            |id| format!("chose {id}"),
            |_| "hovered".into(),
        );
        let body = container(text::body("Hello"));
        let post = post(Element::from(body)).picker(picker, "closed".into());
        crate::testing::view(post.into(), (600.0, 600.0))
    }

    fn messages(ui: crate::testing::View<'_, String>) -> Vec<String> {
        ui.into_messages().filter(|it| it != "hovered").collect()
    }

    #[test]
    fn enter_chooses_the_first_emoji_and_escape_leaves() {
        use iced::keyboard::key::Named;
        for (key, message) in [(Named::Enter, "chose 0"), (Named::Escape, "closed")] {
            let mut ui = picking();
            ui.click("Search emoji").unwrap();
            let _ = ui.tap_key(key);
            assert_eq!(messages(ui), [message]);
        }
        let mut ui = picking();
        crate::testing::click(&mut ui, 20.0, 590.0);
        assert_eq!(messages(ui), ["closed"]);
    }

    #[test]
    fn the_picker_closes_when_the_window_loses_or_gets_the_focus() {
        use iced::window::Event::{Focused, Unfocused};
        for event in [Focused, Unfocused] {
            let mut ui = picking();
            ui.simulate([iced::Event::Window(event)]);
            assert_eq!(messages(ui), ["closed"]);
        }
    }
}
