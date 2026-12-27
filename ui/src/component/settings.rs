//! The settings dialog: a list of sections beside the rows of the open one.

mod family;
pub mod typography;

pub use family::family;

use std::borrow::Cow;

use iced::widget::Text;
use iced::widget::image::Handle;
use icedcn::Weight;
use icedcn::widget;

use super::tooltip::{Side, tooltip};
use super::{
    Tone, View, avatar, button, column, container, divider, entry, glyph, header, menu, row,
    scroll_area, text,
};
use crate::{Center, Element, Fill, Theme, Widget, icon, layout, padding, theme};

/// The width of the list of sections.
const LIST: f32 = 232.0;
/// Below this width, the sections are in a row at the top instead of a list.
const NARROW: f32 = 760.0;
/// The maximum width of the rows.
const CONTENT: f32 = 640.0;
/// The maximum height of the dialog.
const HEIGHT: f32 = 820.0;
const RESET: f32 = 28.0;

/// Keep fields aligned without an invisible click or focus target.
fn restore<'a, Message: Clone + 'static>(reset: Option<Message>) -> Element<'a, Message> {
    let Some(message) = reset else {
        return layout::space().width(RESET).height(RESET).boxed();
    };
    let cross = glyph(icon::x()).size(15.0).tone(Tone::Muted);
    let button = button::square(cross, RESET).on_press(message);
    tooltip(button, Side::Left, "Restore default")
}

/// A section of the settings, such as "Fonts".
#[derive(Clone)]
pub struct Section<'a, Message> {
    icon: fn() -> Text<'a, Theme>,
    name: &'a str,
    group: Option<&'a str>,
    is_open: bool,
    is_separate: bool,
    on_press: Message,
}

/// A section in the list. Pressing it publishes `on_press`.
pub fn section<'a, Message>(
    icon: fn() -> Text<'a, Theme>,
    name: &'a str,
    is_open: bool,
    on_press: Message,
) -> Section<'a, Message> {
    Section {
        icon,
        name,
        group: None,
        is_open,
        is_separate: false,
        on_press,
    }
}

impl<'a, Message: Clone + 'static> Section<'a, Message> {
    /// Show a heading above the first visible section of this group.
    pub fn group(mut self, name: &'a str) -> Self {
        self.group = Some(name);
        self
    }

    /// Put the section at the bottom of the list, apart from the others.
    pub fn separate(mut self) -> Self {
        self.is_separate = true;
        self
    }

    fn tone(&self) -> Tone {
        if self.is_open {
            Tone::Title
        } else {
            Tone::Muted
        }
    }

    fn tab(self) -> super::button::Button<'a, Message> {
        let label = text::role(self.name, theme::TEXT_BASE, Weight::Medium, self.tone());
        button::chip(label)
            .height(34)
            .padding(padding::horizontal(theme::MARGIN))
            .style(theme::button::section(self.is_open))
            .on_press(self.on_press)
    }

    fn button(self) -> super::button::Button<'a, Message> {
        let tone = self.tone();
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

/// The user whose settings are shown.
#[derive(Clone, Copy)]
pub struct Person<'a> {
    pub id: i64,
    pub name: &'a str,
    pub picture: Option<&'a Handle>,
}

/// The settings dialog. The list has the `person`, a field to search the
/// settings for `query`, and the `sections`. Beside it are the `rows` of the
/// open section, below its `title`. In a narrow dialog the person is left out.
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
            .text_size(theme::interface(theme::TEXT_BASE))
            .padding([8, 12]);
        // Opening another section resets the state of the rows.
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
            // Let longer section names take the space they need. If the
            // chosen font is wide, move the whole button to the next line.
            let sections = sections.iter().cloned().map(Section::tab);
            let top = column![
                // Leave room for the button that closes the dialog.
                container(search).padding(padding::right(40)).width(Fill),
                row(sections).spacing(4).width(Fill).wrap(),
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
        let (separate, sections): (Vec<_>, Vec<_>) = sections.partition(|it| it.is_separate);
        let list = column![
            container(who).padding(padding::horizontal(theme::MARGIN).vertical(4)),
            search,
            scroll_area(list(sections)).width(Fill).height(Fill),
            list(separate),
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
    container(body)
        .width(Fill)
        // A dialog is as high as its content, but never higher than the window.
        .height(HEIGHT)
        .into()
}

/// Groups come from the visible sections, so filtering never leaves a heading
/// without an item below it.
fn list<'a, Message: Clone + 'static>(sections: Vec<Section<'a, Message>>) -> Element<'a, Message> {
    let mut rows = Vec::new();
    let mut previous = None;
    for section in sections {
        if let Some(group) = section.group
            && previous != Some(group)
        {
            let gap = if rows.is_empty() { 6 } else { 16 };
            let heading = container(text::label(group))
                .padding(padding::horizontal(theme::MARGIN).top(gap).bottom(4));
            rows.push(View::from(heading));
        }
        previous = section.group;
        rows.push(View::from(section.button()));
    }
    column(rows).spacing(2).width(Fill).into()
}

/// A setting: a label, a description and a control.
pub struct Row<'a, Message> {
    label: &'a str,
    inset: f32,
    description: Cow<'a, str>,
    control: Option<View<'a, Message>>,
    below: Option<View<'a, Message>>,
}

/// A setting with this label.
pub fn setting<'a, Message>(label: &'a str) -> Row<'a, Message> {
    Row {
        label,
        inset: 12.0,
        description: Cow::Borrowed(""),
        control: None,
        below: None,
    }
}

impl<'a, Message: Clone + 'static> Row<'a, Message> {
    /// Describe the setting, or show its value.
    pub fn description(mut self, description: impl Into<Cow<'a, str>>) -> Self {
        self.description = description.into();
        self
    }

    /// Put a control at the end of the row.
    pub fn control(mut self, control: impl Into<View<'a, Message>>) -> Self {
        self.control = Some(control.into());
        self
    }

    /// Put controls that need the whole width below the label.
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
            .padding(padding::vertical(self.inset))
            .width(Fill)
            .into()
    }
}

super::element!(Row);

/// A group of choices with a small heading, close to the group above it.
pub fn group<'a, Message: 'a>(
    heading: impl Into<Cow<'a, str>>,
    choices: Element<'a, Message>,
) -> Element<'a, Message> {
    let heading: Cow<'a, str> = heading.into();
    container(
        column![text::label(heading), choices]
            .spacing(8)
            .width(Fill),
    )
    .width(Fill)
    .padding(padding::vertical(8))
    .into()
}

/// [`group`] with an action beside its heading, such as "Customize" for the
/// chosen theme.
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

/// A text button for [`group_with`], no higher than the heading beside it.
pub fn action<'a, Message: Clone + 'static>(label: &'a str) -> button::Button<'a, Message> {
    button::bare(text::label(label).style(Tone::Accent))
}

/// A button that shows the current choice, and opens a menu with all choices.
pub fn choice<'a, Message: Clone + 'static>(
    chosen: &'a str,
    groups: Vec<Vec<menu::Item<'a, Message>>>,
) -> Element<'a, Message> {
    choice_at_width(chosen, groups, None)
}

fn choice_at_width<'a, Message: Clone + 'static>(
    chosen: &'a str,
    groups: Vec<Vec<menu::Item<'a, Message>>>,
    width: Option<f32>,
) -> Element<'a, Message> {
    let trigger = move |is_open| {
        let arrow = if is_open {
            icon::chevron_up()
        } else {
            icon::chevron_down()
        };
        let label = text::role(chosen, theme::TEXT_BASE, Weight::Medium, Tone::Inherit);
        let label = if width.is_some() {
            label.width(Fill)
        } else {
            label
        };
        let content = row![label, glyph(arrow).size(16.0).tone(Tone::Inherit)]
            .spacing(theme::MARGIN)
            .align_y(Center);
        let content = if width.is_some() {
            content.width(Fill)
        } else {
            content
        };
        let button = button::chip(content);
        match width {
            Some(width) => button
                .width(width)
                .height(32)
                .padding(padding::horizontal(10))
                .style(theme::button::choice),
            None => button
                .height(34)
                .padding(padding::left(14).right(10))
                .style(theme::button::secondary),
        }
    };
    menu::menu(trigger, groups)
}

/// Lay out several elements in a column across the available width.
pub fn stacked<'a, Message: 'a>(parts: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let parts = parts.into_iter().map(View::from);
    column(parts).spacing(12).width(Fill).into()
}

/// An on/off switch.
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

/// Text for a search without results.
pub fn nothing<'a, Message: 'a>() -> Element<'a, Message> {
    container(text::body("No results found.").style(Tone::Muted))
        .padding(padding::vertical(48))
        .center_x(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::modal;
    use crate::testing;

    fn open<'a>(width: f32) -> testing::View<'a, String> {
        let person = Person {
            id: 7,
            name: "Ada Novak",
            picture: None,
        };
        let sections = vec![
            section(icon::user, "Account", true, "account".to_owned()),
            section(icon::palette, "Looks", false, "looks".to_owned()),
            section(icon::info, "Maker", false, "maker".to_owned()).separate(),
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
        testing::plain(window, (width, 600.0))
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

    const PAGES: [&str; 7] = [
        "Account",
        "App",
        "Notifications",
        "Link Previews",
        "Theme",
        "Fonts",
        "About",
    ];

    fn pages(include: fn(&str) -> bool) -> Element<'static, &'static str> {
        let person = Person {
            id: 7,
            name: "Ada Novak",
            picture: None,
        };
        modal::floating(modal::Size::Large, true, "close", move || {
            let sections = PAGES
                .into_iter()
                .filter(|name| include(name))
                .map(|name| {
                    let page = section(icon::info, name, name == "Fonts", name);
                    match name {
                        "Theme" | "Fonts" => page.group("Appearance"),
                        "About" => page.separate(),
                        _ => page.group("General"),
                    }
                })
                .collect();
            window(person, "", |_| "search", sections, "Settings", Vec::new)
        })
    }

    #[test]
    fn the_sidebar_shows_each_visible_heading_once_and_keeps_about_pinned() {
        let mut ui = testing::view(pages(|_| true), (1160.0, 920.0));
        let words = testing::words(&mut ui);
        for group in ["General", "Appearance"] {
            assert_eq!(words.iter().filter(|word| *word == group).count(), 1);
        }
        let [first, account, previews, next, theme, fonts, about] = [
            "General",
            "Account",
            "Link Previews",
            "Appearance",
            "Theme",
            "Fonts",
            "About",
        ]
        .map(|word| ui.find(word).unwrap().bounds());
        assert_eq!(first.x, next.x);
        assert!(first.y < account.y && previews.y < next.y && next.y < theme.y);
        assert!(about.y > fonts.y + 200.0);
        ui.click("Fonts").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["Fonts"]);

        let mut ui = testing::view(pages(|name| name == "Fonts"), (1160.0, 920.0));
        assert!(ui.find("General").is_err());
        let remaining = ui.find("Appearance").unwrap().bounds();
        assert_eq!((remaining.x, remaining.y), (first.x, first.y));
    }

    #[test]
    fn a_short_sidebar_scrolls_the_groups_without_moving_about() {
        let mut ui = testing::view(pages(|_| true), (1080.0, 480.0));
        let pinned = ui.find("About").unwrap().visible_bounds().unwrap();
        let first = ui.find("Account").unwrap().visible_bounds().unwrap();
        testing::hover(&mut ui, first.center_x(), first.center_y());
        testing::scroll(&mut ui, -12.0);
        testing::wait(&mut ui);
        let fonts = ui.find("Fonts").unwrap().visible_bounds().unwrap();
        assert!(fonts.y + fonts.height < pinned.y);
        assert_eq!(ui.find("About").unwrap().visible_bounds(), Some(pinned));
        ui.click("Fonts").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["Fonts"]);
    }

    #[test]
    fn narrow_settings_keep_every_section_readable_and_clickable_at_large_type() {
        use crate::font::typography::{Field, Settings};

        let mut settings = Settings::default();
        settings.set(Field::InterfaceSize, 18.0);
        for width in [720.0, 775.0, 420.0] {
            let dialog = settings.with(|| pages(|_| true));
            let mut ui = testing::view(dialog, (width, 700.0));
            assert!(ui.find("General").is_err() && ui.find("Appearance").is_err());
            let labels = PAGES.map(|name| ui.find(name).unwrap().bounds());
            assert_eq!(labels[0].y == labels[6].y, width >= 720.0);
            for bounds in labels {
                assert!(bounds.x > 40.0 && bounds.x + bounds.width < width - 40.0);
                assert!(bounds.height < 34.0);
            }
            for pair in labels.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                assert!(a.x + a.width < b.x || a.y + a.height < b.y);
            }
            for name in PAGES {
                ui.click(name).unwrap();
            }
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), PAGES);
        }
    }

    #[test]
    fn a_section_set_apart_is_at_the_bottom_of_the_list() {
        let mut ui = open(1000.0);
        let looks = ui.find("Looks").unwrap().bounds();
        let maker = ui.find("Maker").unwrap().bounds();
        assert!(maker.y > 540.0 && maker.y > looks.y + 200.0);
        // In a narrow dialog, all sections are in one row.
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

    #[test]
    fn the_first_setting_under_a_short_heading_uses_the_whole_row() {
        let note = "Hide avatars and put the sender beside each message.";
        let first = setting("Compact Chat")
            .description(note)
            .control(switch(false, |on| on));
        let mut ui = testing::view(group("Chat", first.into()), (592.0, 160.0));
        let label = ui.find("Compact Chat").unwrap().bounds();
        let text = ui.find(note).unwrap().bounds();
        assert!(text.width > 500.0 && text.height < 24.0);
        testing::click(&mut ui, 572.0, (label.y + text.y + text.height) / 2.0);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [true]);
    }

    #[test]
    fn a_section_is_drawn_again_when_the_pointer_enters_it() {
        let dialog = || {
            let content = || {
                let person = Person {
                    id: 1,
                    name: "Ada Novak",
                    picture: None,
                };
                let looks = section(icon::info, "Looks", false, "looks".to_owned());
                window(person, "", |query| query, vec![looks], "Account", Vec::new)
            };
            modal::floating(modal::Size::Large, true, "close".to_owned(), content)
        };
        let size = (1200.0, 800.0);
        let row = testing::plain(dialog(), size).find("Looks").unwrap();
        let (x, y) = (row.bounds().center_x(), row.bounds().center_y());
        assert!(testing::redraws(dialog(), size, (x, 5.0), (x, y)));
        assert!(!testing::redraws(dialog(), size, (x, y), (x + 1.0, y)));
    }
}
