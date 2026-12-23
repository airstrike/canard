//! A window of settings: a list of sections beside the rows of one of them.

use std::borrow::Cow;

use iced::widget::Text;
use iced::widget::image::Handle;
use icedcn::Weight;
use icedcn::widget;

use super::{
    Tone, View, avatar, button, column, container, divider, entry, glyph, header, menu, row,
    scroll_area, text,
};
use crate::{Center, Element, Fill, Theme, Widget, icon, layout, padding, theme};

/// The list of sections.
const LIST: f32 = 232.0;
/// A window narrower than this has its sections in a row at the top.
const NARROW: f32 = 760.0;
/// The widest that rows get.
const CONTENT: f32 = 640.0;
/// The highest that the window gets.
const HEIGHT: f32 = 820.0;

/// A section to open.
#[derive(Clone)]
pub struct Section<'a, Message> {
    icon: fn() -> Text<'a, Theme>,
    name: &'a str,
    is_open: bool,
    is_apart: bool,
    on_press: Message,
}

/// Offer a section, which may be the one that is open.
pub fn section<'a, Message>(
    icon: fn() -> Text<'a, Theme>,
    name: &'a str,
    is_open: bool,
    on_press: Message,
) -> Section<'a, Message> {
    Section {
        icon,
        name,
        is_open,
        is_apart: false,
        on_press,
    }
}

impl<'a, Message: Clone + 'static> Section<'a, Message> {
    /// Set it apart from the others, at the bottom of the list.
    pub fn apart(mut self) -> Self {
        self.is_apart = true;
        self
    }

    fn button(self) -> super::button::Button<'a, Message> {
        let tone = if self.is_open {
            Tone::Title
        } else {
            Tone::Muted
        };
        let content = row![
            glyph((self.icon)()).size(18.0).tone(tone),
            text::name(self.name).style(tone),
        ]
        .spacing(10)
        .align_y(Center);
        button::row(content)
            .height(36)
            .style(theme::button::section(self.is_open))
            .on_press(self.on_press)
    }
}

/// Whose settings these are.
#[derive(Clone, Copy)]
pub struct Person<'a> {
    pub id: i64,
    pub name: &'a str,
    pub picture: Option<&'a Handle>,
}

/// Lay out the window: the person, a field that searches for `query`, and the
/// `sections`, beside the `rows` of the open one under its `title`.
pub fn window<'a, Message: Clone + 'static>(
    person: Person<'a>,
    query: &'a str,
    on_search: impl Fn(String) -> Message + Clone + 'a,
    sections: Vec<Section<'a, Message>>,
    title: &'a str,
    rows: impl Fn() -> Vec<Element<'a, Message>> + 'a,
) -> Element<'a, Message> {
    let body = layout::responsive(move |size| -> Element<'a, Message> {
        let on_search = on_search.clone();
        let search = entry::field("Search settings")
            .value(query)
            .on_input(on_search)
            .width(Fill)
            .text_size(theme::TEXT_BASE)
            .padding([8, 12]);
        // The rows start anew when another section opens.
        let content = container(column(rows()).width(Fill))
            .width(Fill.max(CONTENT))
            .padding(padding::horizontal(24).vertical(16));
        let content = scroll_area(layout::center_x(content))
            .width(Fill)
            .height(Fill);
        let heading = header::bar(
            container(text::heading(title)).padding(padding::horizontal(theme::MARGIN)),
            divider::panel(),
        );
        if size.width < NARROW {
            let sections = sections.clone().into_iter().map(|section| {
                let section = container(section.button());
                View::from(section.width(Fill.max(160)))
            });
            let top = column![
                // Clear of the button that closes the window.
                container(search).padding(padding::right(40)).width(Fill),
                row(sections).spacing(theme::MARGIN).width(Fill),
            ]
            .spacing(theme::MARGIN)
            .width(Fill);
            return column![
                container(top).padding(theme::MARGIN).width(Fill),
                divider::panel(),
                content
            ]
            .width(Fill)
            .height(Fill)
            .into();
        }
        let who = row![
            avatar(person.id, person.name).picture(person.picture),
            text::line(text::heading(person.name)),
        ]
        .spacing(12)
        .align_y(Center)
        .width(Fill);
        let sections = sections.clone().into_iter();
        let (apart, sections): (Vec<_>, Vec<_>) = sections.partition(|it| it.is_apart);
        let list = |sections: Vec<Section<'a, Message>>| {
            let sections = sections.into_iter().map(|it| View::from(it.button()));
            column(sections).spacing(2).width(Fill)
        };
        let list = column![
            container(who).padding(padding::horizontal(theme::MARGIN).vertical(4)),
            search,
            list(sections),
            layout::bottom(list(apart)).width(Fill),
        ]
        .spacing(12)
        .width(Fill)
        .height(Fill);
        row![
            container(list).width(LIST).padding(12).height(Fill),
            divider::panel_side(),
            column![heading, content].width(Fill).height(Fill),
        ]
        .width(Fill)
        .height(Fill)
        .into()
    });
    container(body.boxed())
        .width(Fill)
        // A dialog is as high as what is in it, and no higher than the window.
        .height(HEIGHT)
        .into()
}

/// One thing to know or change: a name, what it is about, and its control.
pub struct Row<'a, Message> {
    label: &'a str,
    description: Cow<'a, str>,
    control: Option<View<'a, Message>>,
    below: Option<View<'a, Message>>,
}

/// A row with this label.
pub fn setting<'a, Message>(label: &'a str) -> Row<'a, Message> {
    Row {
        label,
        description: Cow::Borrowed(""),
        control: None,
        below: None,
    }
}

impl<'a, Message: Clone + 'static> Row<'a, Message> {
    /// Say what it is about, or what it is.
    pub fn description(mut self, description: impl Into<Cow<'a, str>>) -> Self {
        self.description = description.into();
        self
    }

    /// Put a control at the end.
    pub fn control(mut self, control: impl Into<View<'a, Message>>) -> Self {
        self.control = Some(control.into());
        self
    }

    /// Put controls that need the whole width below the words.
    pub fn below(mut self, below: impl Into<View<'a, Message>>) -> Self {
        self.below = Some(below.into());
        self
    }

    fn element(self) -> Element<'a, Message> {
        let label = text::role(self.label, theme::TEXT_BODY, Weight::Semibold, Tone::Title);
        let mut words: Vec<View<'a, Message>> = vec![label.into()];
        if !self.description.is_empty() {
            words.push(text::small(self.description).width(Fill).into());
        }
        let words = column(words).spacing(3).width(Fill);
        let line = row(std::iter::once(View::from(words)).chain(self.control))
            .spacing(16)
            .align_y(Center)
            .width(Fill);
        let parts = std::iter::once(View::from(line)).chain(self.below);
        container(column(parts).spacing(12).width(Fill))
            .padding(padding::vertical(12))
            .width(Fill)
            .into()
    }
}

super::element!(Row);

/// Things to choose from under a small heading, close to the group above.
pub fn group<'a, Message: 'a>(
    heading: impl Into<Cow<'a, str>>,
    choices: Element<'a, Message>,
) -> Element<'a, Message> {
    let heading: Cow<'a, str> = heading.into();
    container(column![text::label(heading), choices].spacing(8))
        .padding(padding::vertical(8))
        .into()
}

/// [`group`], with something to do with what is chosen at the end of its heading.
pub fn group_with<'a, Message: 'a>(
    heading: impl Into<Cow<'a, str>>,
    action: impl Into<View<'a, Message>>,
    choices: Element<'a, Message>,
) -> Element<'a, Message> {
    let heading: Cow<'a, str> = heading.into();
    let heading = row![text::label(heading), action].spacing(theme::MARGIN);
    container(column![heading, choices].spacing(8))
        .padding(padding::vertical(8))
        .into()
}

/// An action in a word, no higher than the heading it is beside.
pub fn action<'a, Message: Clone + 'static>(label: &'a str) -> button::Button<'a, Message> {
    button::bare(text::label(label).style(Tone::Accent))
}

/// A button that names what is chosen, with a menu of what else there is.
pub fn choice<'a, Message: Clone + 'static>(
    chosen: &'a str,
    groups: Vec<Vec<menu::Item<'a, Message>>>,
) -> Element<'a, Message> {
    let trigger = move |is_open| {
        let arrow = if is_open {
            icon::chevron_up()
        } else {
            icon::chevron_down()
        };
        let label = text::role(chosen, theme::TEXT_BASE, Weight::Medium, Tone::Inherit);
        let content = row![label, glyph(arrow).size(16.0).tone(Tone::Inherit)]
            .spacing(theme::MARGIN)
            .align_y(Center);
        button::chip(content)
            .height(34)
            .padding(padding::left(14).right(10))
            .style(theme::button::secondary)
    };
    menu::menu(trigger, groups)
}

/// Several things below each other, across the available width.
pub fn stacked<'a, Message: 'a>(parts: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let parts = parts.into_iter().map(View::from);
    column(parts).spacing(12).width(Fill).into()
}

/// A control that is on or off.
pub fn switch<'a, Message: Clone + 'static>(
    is_on: bool,
    on_change: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    widget::switch::switch()
        .checked(is_on)
        .on_checked_change(on_change)
        .track(40, 22)
        .into()
}

/// Say that a search found nothing.
pub fn nothing<'a, Message: 'a>() -> Element<'a, Message> {
    container(text::body("No results found.").style(Tone::Muted))
        .padding(padding::vertical(48))
        .center_x(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::Simulator;

    fn open<'a>(width: f32) -> Simulator<'a, String, Theme, crate::Renderer> {
        let person = Person {
            id: 7,
            name: "Ada Novak",
            picture: None,
        };
        let sections = vec![
            section(icon::user, "Account", true, "account".to_owned()),
            section(icon::palette, "Looks", false, "looks".to_owned()),
            section(icon::info, "Maker", false, "maker".to_owned()).apart(),
        ];
        let rows = || {
            vec![
                setting("Bell")
                    .description("Rings at noon.")
                    .control(switch(false, |on| format!("bell {on}")))
                    .into(),
            ]
        };
        let window = window(person, "", |query| query, sections, "Account", rows);
        Simulator::with_size(iced::Settings::default(), (width, 600.0), window)
    }

    #[test]
    fn sections_open_at_every_width() {
        for width in [500.0, 1000.0] {
            let mut ui = open(width);
            assert!(ui.find("Rings at noon.").is_ok());
            ui.click("Looks").unwrap();
            let messages: Vec<_> = ui.into_messages().collect();
            assert_eq!(messages, ["looks"]);
        }
    }

    #[test]
    fn a_section_set_apart_is_at_the_bottom_of_the_list() {
        let mut ui = open(1000.0);
        let looks = ui.find("Looks").unwrap().bounds();
        let maker = ui.find("Maker").unwrap().bounds();
        assert!(maker.y > 540.0 && maker.y > looks.y + 200.0);
        // They are in one row where there is no list.
        let mut ui = open(500.0);
        let looks = ui.find("Looks").unwrap().bounds();
        let maker = ui.find("Maker").unwrap().bounds();
        assert!(maker.y == looks.y && maker.x > looks.x);
    }

    #[test]
    fn a_narrow_window_leaves_the_person_out() {
        assert!(open(1000.0).find("Ada Novak").is_ok());
        assert!(open(500.0).find("Ada Novak").is_err());
    }

    #[test]
    fn a_switch_flips() {
        let mut ui = open(1000.0);
        let row = ui.find("Rings at noon.").unwrap().bounds();
        crate::testing::click(&mut ui, 900.0, row.y);
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["bell true"]);
    }
}
