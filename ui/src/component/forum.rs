//! A forum: a list or a gallery of posts, below the box for finding and
//! creating posts.

mod cover;

use std::borrow::Cow;
use std::iter;

use icedcn::Weight;
use icedcn::widget::input;

use iced::widget::{Grid, Id, text_editor};

use super::button::{self, Button};
use super::composer::{self, Action, Binding, Content, KeyPress};
use super::tooltip::{Side, tooltip};
use super::{
    Tone, View, column, container, divider, entry, glyph, notice, row, scroll_area, skeleton, text,
    unread,
};
use crate::{Center, Element, Fill, Shrink, Widget, icon, layout, padding, theme};

pub use cover::{Corners, Cover, MAX, corners, cover};

/// The space around the posts.
const INSET: f32 = 16.0;
/// The height of every card. It is fixed so that the list doesn't jump while
/// cards load.
const CARD: f32 = 98.0;

/// The id of the field that filters posts and holds the title of a new post.
const TITLE: &str = "post title";
/// The id of the editor for the text of a new post.
const BODY: &str = "post body";

/// A field of the form for a new post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Text,
}

/// Focus a field of the form for a new post.
pub fn focus<Message: Send + 'static>(field: Field) -> iced::Task<Message> {
    let id = match field {
        Field::Title => TITLE,
        Field::Text => BODY,
    };
    iced::widget::operation::focus(Id::new(id))
}

/// A list of `posts` that scrolls, with the `top` box above them.
pub fn list<'a, Message: 'a>(
    top: impl Into<View<'a, Message>>,
    posts: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    page(top, column(posts).spacing(10).width(Fill).into())
}

/// A grid of [`cover`]s that scrolls, with the `top` box above them. It has one
/// to three columns, depending on the width.
pub fn gallery<'a, Message: 'a>(
    top: impl Into<View<'a, Message>>,
    covers: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    const GAP: f32 = 16.0;

    let grid = Grid::with_children(covers)
        .fluid(cover::WIDTH)
        .spacing(GAP)
        .height(Shrink);
    let widest = 3.0 * cover::WIDTH + 2.0 * GAP;
    let grid = container(grid.boxed()).width(Fill.max(widest));
    page(top, layout::center_x(grid).into())
}

fn page<'a, Message: 'a>(
    top: impl Into<View<'a, Message>>,
    posts: View<'a, Message>,
) -> Element<'a, Message> {
    let posts = container(posts)
        .padding(padding::horizontal(INSET).bottom(INSET))
        .width(Fill);
    column![
        container(top.into())
            .padding(padding::all(INSET).bottom(12))
            .width(Fill),
        scroll_area(posts).width(Fill).height(Fill),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// The box above the posts. It filters them by title, and turns into a form for
/// creating a post with that title.
pub struct Finder<'a, Message> {
    title: input::Input<'a, Message>,
    action: Option<Button<'a, Message>>,
    switches: Vec<(Layout, Message)>,
    draft: Option<Draft<'a, Message>>,
}

struct Draft<'a, Message> {
    content: &'a Content,
    on_action: Box<dyn Fn(Action) -> Message + 'a>,
    on_cancel: Message,
    on_post: Option<Message>,
    error: Option<Cow<'a, str>>,
}

/// The views of a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// One chat, without posts.
    Chat,
    List,
    Gallery,
}

/// The field with the `title` to find or create, and a `hint` as its
/// placeholder. `on_new` starts a new post, and is `None` if the user can't
/// post.
pub fn finder<'a, Message: Clone + 'static>(
    hint: &'a str,
    title: &'a str,
    on_title: impl Fn(String) -> Message + 'a,
    on_new: Option<Message>,
) -> Finder<'a, Message> {
    let field = entry::title(hint).id(TITLE).value(title).on_input(on_title);
    let field = match on_new.clone() {
        Some(on_new) => field.on_submit(on_new),
        None => field,
    };
    let field = field
        .width(Fill)
        .text_size(theme::interface(theme::TEXT_LARGE))
        .padding([8, 4]);
    Finder {
        title: field,
        action: on_new.map(|on_new| button::primary("New Post").on_press(on_new)),
        switches: Vec::new(),
        draft: None,
    }
}

impl<'a, Message: Clone + 'static> Finder<'a, Message> {
    /// Add a button that switches to another layout, after the ones added
    /// before. Pressing it publishes `on_switch`.
    pub fn switch(mut self, to: Layout, on_switch: Message) -> Self {
        self.switches.push((to, on_switch));
        self
    }

    /// Show the form for a new post, with its text in `content`. `on_post` is
    /// `None` while the post can't be sent. `error` says why, if the user needs
    /// to know.
    pub fn draft(
        mut self,
        content: &'a Content,
        on_action: impl Fn(Action) -> Message + 'a,
        on_cancel: Message,
        on_post: Option<Message>,
        error: Option<Cow<'a, str>>,
    ) -> Self {
        self.draft = Some(Draft {
            content,
            on_action: Box::new(on_action),
            on_cancel,
            on_post,
            error,
        });
        self
    }

    fn element(self) -> Element<'a, Message> {
        let mark = container(glyph(icon::search()).tone(Tone::Muted)).padding(padding::left(8));
        let head = |end: Vec<View<'a, Message>>| {
            let parts = [mark.into(), self.title.into()].into_iter().chain(end);
            container(row(parts).spacing(6).align_y(Center).width(Fill))
                .padding(padding::horizontal(theme::MARGIN))
                .center_y(theme::DOCK - 2.0)
                .width(Fill)
        };
        let content = match self.draft {
            None => {
                let action = self
                    .action
                    .map(|action| container(action.height(34)).width(104).into());
                let switches = self.switches.into_iter().map(|(to, on_switch)| {
                    let (icon, name) = match to {
                        Layout::Chat => (icon::message_square(), "View as Chat"),
                        Layout::List => (icon::layout_list(), "View as List"),
                        Layout::Gallery => (icon::layout_grid(), "View as Gallery"),
                    };
                    let button = button::icon(icon).on_press(on_switch);
                    tooltip(button, Side::Bottom, name).into()
                });
                let ends: Vec<View<'a, Message>> = switches.chain(action).collect();
                column![head(ends)].width(Fill)
            }
            Some(draft) => {
                let can_post = draft.on_post.clone();
                let editor = composer::editor(draft.content)
                    .id(BODY)
                    .placeholder("Enter a message...")
                    .padding([12, 16])
                    .height(Shrink.min(120).max(280))
                    .on_action(draft.on_action)
                    .key_binding(move |key_press| post_with_command(key_press, can_post.clone()));
                let mut parts: Vec<View<'a, Message>> = vec![
                    head(Vec::new()).into(),
                    divider::card().into(),
                    editor.into(),
                ];
                if let Some(error) = draft.error {
                    let error = container(notice::error(error))
                        .padding(padding::horizontal(12).bottom(12))
                        .width(Fill);
                    parts.push(error.into());
                }
                let actions = row![
                    container(
                        button::cancel("Cancel")
                            .height(34)
                            .on_press(draft.on_cancel)
                    )
                    .width(88),
                    container(
                        button::primary("Post")
                            .height(34)
                            .disabled(draft.on_post.is_none())
                            .on_press_maybe(draft.on_post)
                    )
                    .width(88),
                ]
                .spacing(theme::MARGIN);
                parts.push(
                    layout::right(actions)
                        .padding(padding::horizontal(12).bottom(12))
                        .into(),
                );
                column(parts).width(Fill)
            }
        };
        container(content)
            .padding(1)
            .width(Fill)
            .style(theme::container::card)
            .into()
    }
}

super::element!(Finder);

/// Enter starts a new line in a post. Cmd+Enter on macOS, or Ctrl+Enter
/// elsewhere, sends it.
fn post_with_command<Message>(
    key_press: KeyPress,
    on_post: Option<Message>,
) -> Option<Binding<Message>> {
    let modifiers = key_press.modifiers;
    match text_editor::Binding::from_key_press(key_press) {
        Some(Binding::Enter) if modifiers.command() => on_post.map(Binding::Custom),
        Some(Binding::Insert(_)) if composer::is_shortcut(modifiers) => None,
        other => other,
    }
}

/// The preview of a post's first message.
enum Preview<'a> {
    Loading,
    Message {
        author: Cow<'a, str>,
        tone: Tone,
        words: Cow<'a, str>,
    },
    Missing,
}

/// A post in the list.
pub struct Card<'a, Message> {
    title: Cow<'a, str>,
    preview: Preview<'a>,
    picture: Option<Element<'a, Message>>,
    reactions: Vec<Element<'a, Message>>,
    answers: Option<String>,
    activity: Option<String>,
    is_open: bool,
    is_unread: bool,
    mentions: usize,
    on_press: Message,
}

/// The card for the post with this title. It shows a placeholder for the first
/// message, which is still loading.
pub fn card<'a, Message>(title: impl Into<Cow<'a, str>>, on_press: Message) -> Card<'a, Message> {
    Card {
        title: title.into(),
        preview: Preview::Loading,
        picture: None,
        reactions: Vec::new(),
        answers: None,
        activity: None,
        is_open: false,
        is_unread: false,
        mentions: 0,
        on_press,
    }
}

impl<'a, Message> Card<'a, Message> {
    /// Show the first message on one line, with the name of its author in this
    /// `tone`.
    pub fn preview(
        mut self,
        author: impl Into<Cow<'a, str>>,
        tone: Tone,
        words: impl Into<Cow<'a, str>>,
    ) -> Self {
        self.preview = Preview::Message {
            author: author.into(),
            tone,
            words: words.into(),
        };
        self
    }

    /// Say that the first message couldn't be loaded.
    pub fn missing(mut self) -> Self {
        self.preview = Preview::Missing;
        self
    }

    /// Show a [`square`](super::thumbnail::square) picture at the right.
    pub fn picture(mut self, picture: Option<Element<'a, Message>>) -> Self {
        self.picture = picture;
        self
    }

    /// Show the reactions to the first message.
    pub fn reactions(mut self, reactions: Vec<Element<'a, Message>>) -> Self {
        self.reactions = reactions;
        self
    }

    /// Show the number of replies.
    pub fn answers(mut self, count: Option<String>) -> Self {
        self.answers = count;
        self
    }

    /// Whether the post has unread messages, which makes its title stand out.
    pub fn unread(mut self, is_unread: bool) -> Self {
        self.is_unread = is_unread;
        self
    }

    /// Set how many unread messages mention the signed-in user.
    pub fn mentions(mut self, count: usize) -> Self {
        self.mentions = count;
        self
    }

    /// Whether this post is open, which highlights its card.
    pub fn open(mut self, is_open: bool) -> Self {
        self.is_open = is_open;
        self
    }

    /// Set how long ago the last message was written.
    pub fn activity(mut self, ago: Option<String>) -> Self {
        self.activity = ago;
        self
    }
}

impl<'a, Message: Clone + 'static> Card<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let title = title(self.title, theme::TEXT_POST, self.is_unread, self.mentions);
        let is_loading = matches!(self.preview, Preview::Loading);
        let preview: View<'a, Message> = match self.preview {
            Preview::Loading => container(bar(320.0)).center_y(LINE).width(Fill).into(),
            Preview::Message {
                author,
                tone,
                words,
            } => row![
                text::role(
                    format!("{author}:"),
                    theme::TEXT_BASE,
                    Weight::Semibold,
                    tone
                ),
                text::mixed(words, theme::TEXT_BASE, Weight::Normal, Tone::Body),
            ]
            .spacing(6)
            .align_y(Center)
            .width(Fill)
            .height(LINE)
            .into(),
            Preview::Missing => container(text::small("Couldn't load message."))
                .center_y(LINE)
                .width(Fill)
                .into(),
        };
        let mut foot: Vec<View<'a, Message>> = self.reactions.into_iter().map(View::from).collect();
        foot.extend(self.answers.map(answers));
        match self.activity {
            Some(ago) => foot.push(text::small(ago).into()),
            None if is_loading => foot.push(bar(56.0)),
            None => {}
        }
        let content = column![
            title,
            preview,
            row(foot).spacing(theme::MARGIN).align_y(Center).height(28),
        ]
        .spacing(2)
        .align_x(icedcn::Left)
        .width(Fill);
        let content = row(iter::once(View::from(content)).chain(self.picture.map(View::from)))
            .spacing(12)
            .align_y(Center)
            .width(Fill);
        button::block(content, CARD)
            .style(theme::button::post(self.is_open))
            .on_press(self.on_press)
            .into()
    }
}

super::element!(Card);

/// The width and height of the picture on a card.
pub const PICTURE: f32 = 72.0;

const LINE: f32 = 20.0;

/// The title of a post. It stands out while the post has unread messages.
fn title<'a, Message: 'a>(
    title: Cow<'a, str>,
    size: f32,
    is_unread: bool,
    mentions: usize,
) -> View<'a, Message> {
    let tone = if is_unread { Tone::Title } else { Tone::Muted };
    let title = text::mixed(title, size, Weight::Semibold, tone);
    match unread::badge(mentions) {
        Some(count) => row![title, count]
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(Fill)
            .into(),
        None => title,
    }
}

/// The number of replies to a post, with an icon.
fn answers<'a, Message: 'a>(count: String) -> View<'a, Message> {
    let count = text::role(count, theme::TEXT_BASE, Weight::Medium, Tone::Muted);
    row![
        glyph(icon::message_circle()).size(14.0).tone(Tone::Muted),
        count
    ]
    .spacing(5)
    .align_y(Center)
    .into()
}

/// A placeholder for a line of text.
fn bar<'a, Message: 'a>(width: f32) -> View<'a, Message> {
    container(skeleton().width(Fill).height(12).radius(6.0))
        .width(Fill.max(width))
        .into()
}

/// The heading above posts without recent messages.
pub fn older<'a, Message: 'a>() -> Element<'a, Message> {
    container(text::label("Older posts"))
        .padding(padding::top(14).bottom(2))
        .into()
}

/// Placeholders for cards, while the list of posts loads.
pub fn loading<'a, Message: 'a>() -> Vec<Element<'a, Message>> {
    [180.0, 260.0, 140.0, 220.0]
        .into_iter()
        .map(|width| {
            let lines = column![bar(width), bar(2.0 * width), bar(56.0)]
                .spacing(18)
                .align_x(icedcn::Left)
                .width(Fill);
            container(lines)
                .padding(16)
                .height(CARD)
                .width(Fill)
                .style(theme::container::card)
                .into()
        })
        .collect()
}

/// Placeholders for covers, while the list of posts loads.
pub fn loading_covers<'a, Message: Clone + 'static>() -> Vec<Element<'a, Message>> {
    let outline = || {
        container(skeleton().width(Fill).height(Fill).radius(theme::RADIUS))
            .padding(12)
            .height(320)
            .width(Fill)
            .style(theme::container::card)
            .into()
    };
    (0..6).map(|_| outline()).collect()
}

/// Text that says why there are no posts.
pub fn nothing<'a, Message: 'a>(words: impl Into<Cow<'a, str>>) -> Element<'a, Message> {
    let words: Cow<'a, str> = words.into();
    container(text::body(words).style(Tone::Muted))
        .padding(padding::vertical(48))
        .center_x(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::component::emoji::Symbol;
    use crate::component::reaction;
    use iced_test::simulator;

    #[test]
    fn a_card_opens_in_every_state() {
        for card in [
            card("Rust on the hull", ()),
            card("Rust on the hull", ()).missing(),
            card("Rust on the hull", ()).preview("Ada", Tone::Body, "It is back."),
        ] {
            let mut ui = simulator(Element::from(card));
            ui.click("Rust on the hull").unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }

    #[test]
    fn the_edge_of_a_card_is_highlighted_under_the_pointer_in_every_theme() {
        use iced::widget::button::Status;
        use theme::scheme::{CANARD, COLORFUL, DEFAULTS};

        let card = || Element::from(card("Rust on the hull", ()));
        let size = (400.0, CARD);
        // Also in the empty space beside the text.
        for x in [20.0, 390.0] {
            let pointer = crate::testing::interaction(card(), size, (x, 90.0));
            assert_eq!(pointer, iced::mouse::Interaction::Pointer);
        }
        for scheme in std::iter::once(&CANARD).chain(&DEFAULTS).chain(&COLORFUL) {
            let theme = Theme::from(scheme);
            let rest = theme::button::closed_post(&theme, Status::Active);
            let hovered = theme::button::closed_post(&theme, Status::Hovered);
            assert_eq!(rest.background, hovered.background);
            assert_eq!(rest.border.width, hovered.border.width);
            let on_page = |color: iced::Color| {
                let edge = icedcn::Color::from(color).over(theme.neutral.base);
                theme::contrast::ratio(edge, theme.neutral.base)
            };
            let step = on_page(hovered.border.color) / on_page(rest.border.color);
            assert!(step > 1.3, "{} steps by {step}", scheme.id);
        }
    }

    #[test]
    fn who_reacted_is_shown_over_a_card_without_opening_the_post() {
        let symbol = || Symbol::Characters("!".into());
        let names = vec!["Ada", "Bo", "Cy", "Di", "Ed"];
        let theme = crate::testing::theme();
        let who = reaction::who(symbol(), "wow", names, "all", &theme);
        let chip = reaction::chip(symbol(), 5).who(who).into();
        let card = card("Rust", "post").reactions(vec![chip]);
        let place = crate::component::container(Element::from(card));
        let place = place.padding(crate::padding::top(200));
        let mut ui = crate::testing::view(place.into(), (700.0, 500.0));
        let chip = ui.find("5").unwrap().bounds().center();
        crate::testing::rest(&mut ui, chip.x, chip.y);
        ui.click("See emoji details").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["all"]);
    }

    #[test]
    fn a_reaction_on_a_card_opens_the_post_too() {
        let reaction = reaction::chip(Symbol::Characters("!".into()), 12).into();
        let card = card("Rust", ()).reactions(vec![reaction]);
        let mut ui = simulator(Element::from(card));
        ui.click("12").unwrap();
        assert_eq!(ui.into_messages().count(), 1);
    }

    #[test]
    fn a_post_that_can_not_be_sent_says_why() {
        let content = Content::with_text("hello");
        let finder = finder("Search", "Rust", |_| "title", Some("new")).draft(
            &content,
            |_| "edit",
            "cancel",
            None,
            Some("There is one already.".into()),
        );
        let mut ui = simulator(Element::from(finder));
        assert!(ui.find("There is one already.").is_ok());
        ui.click("Post").unwrap();
        ui.click("Cancel").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["cancel"]);
    }
}
