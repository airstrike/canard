//! The profile of a person: beside their direct conversation, or on a card over
//! the window.

use std::borrow::Cow;
use std::iter;

use iced::advanced::widget::Id;
use icedcn::Weight;

use super::emoji::{self, Symbol};
use super::menu::{self, Item};
use super::{
    Avatar, Rank, Tone, View, button, column, container, entry, glyph, rank, row, scroll_area, tag,
    text,
};
use crate::runtime::Task;
use crate::{Alignment, Center, Element, Fill, Widget, icon, layout, padding, theme};

/// The height of the colored band behind the picture.
const BAND: f32 = 104.0;
/// The height of that band on the card.
const LOW_BAND: f32 = 72.0;
/// The width and height of the picture.
const PORTRAIT: f32 = 80.0;
/// The width of the ring around the picture, in the color of the card.
const RING: f32 = 6.0;
/// The space to the left and the right of the text.
const INSET: f32 = 16.0;

/// The id of the field for writing the person a message.
pub const FIELD: &str = "message to a person";

/// The field for writing the person a message.
struct Field<'a, Message> {
    hint: Cow<'a, str>,
    words: &'a str,
    on_input: Box<dyn Fn(String) -> Message + 'a>,
    on_submit: Message,
}

/// The profile of a person.
pub struct Profile<'a, Message> {
    id: i64,
    portrait: Avatar<'a>,
    name: Cow<'a, str>,
    is_app: bool,
    rank: Option<Rank>,
    line: Cow<'a, str>,
    status: Option<(Option<Symbol<'a>>, Cow<'a, str>)>,
    time: Option<Cow<'a, str>>,
    facts: Vec<(Cow<'a, str>, Cow<'a, str>)>,
    groups: Vec<Cow<'a, str>>,
    menu: Vec<Vec<Item<'a, Message>>>,
    field: Option<Field<'a, Message>>,
}

/// The profile of the person with this id and name.
pub fn profile<'a, Message>(
    id: i64,
    portrait: Avatar<'a>,
    name: impl Into<Cow<'a, str>>,
) -> Profile<'a, Message> {
    Profile {
        id,
        portrait,
        name: name.into(),
        is_app: false,
        rank: None,
        line: Cow::default(),
        status: None,
        time: None,
        facts: Vec::new(),
        groups: Vec::new(),
        menu: Vec::new(),
        field: None,
    }
}

/// Focus the field on the card for writing a message.
pub fn focus<Message: Send + 'static>() -> Task<Message> {
    iced::widget::operation::focus(Id::new(FIELD))
}

impl<'a, Message> Profile<'a, Message> {
    /// Whether this is a bot, which shows an "APP" tag.
    pub fn app(mut self, is_app: bool) -> Self {
        self.is_app = is_app;
        self
    }

    /// Color the band behind the picture by this rank. On the card, the icon of
    /// the rank also shows beside the name.
    pub fn rank(mut self, rank: Option<Rank>) -> Self {
        self.rank = rank;
        self
    }

    /// Show small text below the name on the card, such as the email address.
    /// Nothing shows if it is empty.
    pub fn line(mut self, words: impl Into<Cow<'a, str>>) -> Self {
        self.line = words.into();
        self
    }

    /// Show the person's status, with its emoji.
    pub fn status(mut self, symbol: Option<Symbol<'a>>, words: impl Into<Cow<'a, str>>) -> Self {
        self.status = Some((symbol, words.into()));
        self
    }

    /// Show the person's local time on the card.
    pub fn time(mut self, words: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.time = words.map(Into::into);
        self
    }

    /// Add a fact about the person, such as their email address, below its
    /// `name`. Nothing is added if there are no `words`.
    pub fn fact(
        mut self,
        name: impl Into<Cow<'a, str>>,
        words: Option<impl Into<Cow<'a, str>>>,
    ) -> Self {
        let words = words.map(|words| (name.into(), words.into()));
        self.facts.extend(words);
        self
    }

    /// Show the person's role and groups as chips on the card. If there are
    /// many, only the first ones show, and how many more there are.
    pub fn groups(mut self, groups: impl IntoIterator<Item = impl Into<Cow<'a, str>>>) -> Self {
        self.groups = groups.into_iter().map(Into::into).collect();
        self
    }

    /// Show a button with this menu in the corner of the card.
    pub fn menu(mut self, groups: Vec<Vec<Item<'a, Message>>>) -> Self {
        self.menu = groups;
        self
    }

    /// Show a field on the card for writing the person a message.
    pub fn field(
        mut self,
        hint: impl Into<Cow<'a, str>>,
        words: &'a str,
        on_input: impl Fn(String) -> Message + 'a,
        on_submit: Message,
    ) -> Self {
        self.field = Some(Field {
            hint: hint.into(),
            words,
            on_input: Box::new(on_input),
            on_submit,
        });
        self
    }
}

impl<'a, Message: Clone + 'static> Profile<'a, Message> {
    /// The version beside the conversation, which fills its pane.
    fn element(self) -> Element<'a, Message> {
        let head = head((self.id, self.rank), self.portrait, BAND, None);
        let name = name(self.name, None, self.is_app);
        let status = self.status.map(|(symbol, words)| status(symbol, words));
        let facts = self.facts.into_iter().map(|it| fact(it, 4.0));
        let words = column([name].into_iter().chain(status).chain(facts)).spacing(16);
        let card = container(column![head, body(words.width(Fill).into())].width(Fill))
            .width(Fill)
            .height(Fill)
            .style(theme::container::card);
        container(scroll_area(card).width(Fill).height(Fill))
            .padding(theme::MARGIN)
            .width(theme::PROFILE)
            .height(Fill)
            .into()
    }

    /// The version on a card over the window. Missing details take no space.
    pub fn card(self) -> Element<'a, Message> {
        let menu = (!self.menu.is_empty()).then(|| {
            let trigger = |_| {
                let mark = glyph(icon::ellipsis()).size(18.0).tone(Tone::Inherit);
                button::square(mark, 32.0).style(theme::button::overlay)
            };
            menu::menu(trigger, self.menu)
        });
        let head = head((self.id, self.rank), self.portrait, LOW_BAND, menu);
        let line = (!self.line.is_empty()).then(|| text::caption(self.line).into());
        let name = name(self.name, self.rank, self.is_app);
        let name = column([name].into_iter().chain(line)).spacing(2);
        let status = self.status.map(|(symbol, words)| status(symbol, words));
        let time = self.time.map(|time| text::caption(time).into());
        let facts = self.facts.into_iter().map(|it| fact(it, 2.0));
        let groups = (!self.groups.is_empty()).then(|| groups(self.groups));
        let field = self.field.map(|field| {
            entry::field(field.hint)
                .id(FIELD)
                .value(field.words)
                .on_input(field.on_input)
                .on_submit(field.on_submit)
                .width(Fill)
                .text_size(theme::TEXT_BASE)
                .padding(padding::vertical(10).horizontal(12))
                .into()
        });
        let parts = iter::once(View::from(name.width(Fill)))
            .chain(status)
            .chain(time)
            .chain(facts)
            .chain(groups)
            .chain(field);
        let words = column(parts).spacing(12).width(Fill);
        let card = column![head, body(words.into())].width(Fill);
        container(scroll_area(card).width(Fill))
            .width(theme::PROFILE)
            .style(theme::container::profile)
            .into()
    }
}

/// The picture over the lower edge of the colored band. A `menu` goes into the
/// corner of the band.
fn head<'a, Message: 'a>(
    (id, rank): (i64, Option<Rank>),
    portrait: Avatar<'a>,
    band: f32,
    menu: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let back = container(layout::space())
        .width(Fill)
        .height(band)
        .style(theme::container::band(id, rank));
    let portrait = container(portrait.size(PORTRAIT).on_card())
        .padding(RING)
        .style(theme::container::cutout(theme::container::Ground::Card));
    let top = band - PORTRAIT / 2.0 - RING;
    let portrait = container(portrait).padding(padding::left(INSET - RING).top(top));
    let menu = menu.unwrap_or_else(|| layout::space().boxed());
    let menu = container(menu)
        .width(Fill)
        .align_x(Alignment::End)
        .padding(theme::MARGIN);
    layout::stack![
        Element::from(column![back].width(Fill)),
        Element::from(portrait),
        Element::from(menu),
    ]
    .width(Fill)
    .height(top + PORTRAIT + 2.0 * RING)
    .boxed()
}

/// The name with the rank and the "APP" tag. A long name wraps.
fn name<'a, Message: 'a>(
    name: Cow<'a, str>,
    rank: Option<Rank>,
    is_app: bool,
) -> View<'a, Message> {
    let name = text::title(name);
    let mark = rank.map(|rank| rank::mark(rank).into());
    let tag = is_app.then(tag::app);
    row(iter::once(View::from(name)).chain(mark).chain(tag))
        .spacing(theme::MARGIN)
        .align_y(Center)
        .wrap()
        .into()
}

fn status<'a, Message: 'a>(symbol: Option<Symbol<'a>>, words: Cow<'a, str>) -> View<'a, Message> {
    let symbol = symbol.map(|symbol| symbol.view(emoji::Size::Text));
    let words = (!words.is_empty()).then(|| {
        let words = text::role(words, theme::TEXT_BASE, Weight::Normal, Tone::Body);
        words.width(Fill).into()
    });
    row(symbol.into_iter().chain(words))
        .spacing(theme::MARGIN)
        .align_y(Center)
        .width(Fill)
        .into()
}

fn fact<'a, Message: 'a>(
    (name, words): (Cow<'a, str>, Cow<'a, str>),
    gap: f32,
) -> View<'a, Message> {
    let name = text::role(name, theme::TEXT_SMALL, Weight::Semibold, Tone::Title);
    let words = text::role(words, theme::TEXT_BASE, Weight::Normal, Tone::Body);
    let fact = column![name, words.width(Fill)].spacing(gap).width(Fill);
    fact.into()
}

fn groups<'a, Message: 'a>(names: Vec<Cow<'a, str>>) -> View<'a, Message> {
    /// The maximum number of groups to show.
    const MOST: usize = 4;

    let rest = names.len().saturating_sub(MOST);
    let rest = (rest > 0).then(|| Cow::from(format!("+{rest}")));
    let chips = names.into_iter().take(MOST).chain(rest).map(|name| {
        let name = text::role(name, theme::TEXT_SMALL, Weight::Medium, Tone::Body);
        let chip = container(text::snug(name)).padding(padding::vertical(3).horizontal(8));
        Element::from(chip.style(theme::container::chip))
    });
    row(chips).spacing(4).wrap().into()
}

fn body<'a, Message: 'a>(words: View<'a, Message>) -> View<'a, Message> {
    container(words)
        .padding(padding::all(INSET).top(theme::MARGIN))
        .width(Fill)
        .into()
}

super::element!(Profile);

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;

    use super::*;
    use crate::component::avatar;
    use iced_test::simulator;

    #[test]
    fn only_what_is_known_is_told() {
        let card = profile(7, avatar(7, "Ada"), "Ada Lovelace")
            .fact("Role", Some("Owner"))
            .fact("Email", None::<String>);
        let mut ui = simulator(Element::<()>::from(card));
        assert!(ui.find("Ada Lovelace").is_ok());
        assert!(ui.find("Role").is_ok() && ui.find("Owner").is_ok());
        assert!(ui.find("Email").is_err());
    }

    #[test]
    fn a_card_is_only_as_high_as_what_it_tells() {
        let ada = || profile::<String>(7, avatar(7, "Ada"), "Ada Lovelace");
        let height = |profile: Profile<'static, String>| {
            let mut frames = crate::testing::Frames::new((400.0, 800.0));
            let end = container(text::body("end"));
            let view = crate::component::column![profile.card(), Element::from(end)];
            frames.find(view.into(), "end").unwrap().y
        };
        let short = height(ada());
        assert!(short < 200.0, "{short}");
        let told = ada()
            .line("ada@harbor.example")
            .status(None, "At the pier")
            .groups(["Owner"])
            .field("Message @Ada", "", |words| words, "sent".into());
        assert!(height(told) > short + 100.0);
    }

    #[test]
    fn the_band_has_the_color_of_the_rank_or_else_of_the_person() {
        let theme = crate::testing::theme();
        let band = |id, rank| theme::container::band(id, rank)(&theme).background;
        let rank = Some(Rank::Administrator);
        assert_eq!(band(1, rank), band(2, rank));
        assert_ne!(band(1, rank), band(1, None));
        assert_ne!(band(1, None), band(2, None));
    }

    #[test]
    fn a_message_is_written_on_the_card() {
        let card = profile(7, avatar(7, "Ada"), "Ada Lovelace")
            .groups(["One", "Two", "Three", "Four", "Five", "Six"])
            .field("Message @Ada", "", |words| words, "sent".into());
        let mut ui = simulator(card.card());
        assert!(ui.find("Four").is_ok() && ui.find("+2").is_ok());
        assert!(ui.find("Five").is_err());
        ui.click("Message @Ada").unwrap();
        let _ = ui.typewrite("H");
        let _ = ui.tap_key(Named::Enter);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["H", "sent"]);
    }
}
