//! The dialog for choosing the people of a new direct conversation.

use std::borrow::Cow;

use iced::widget::Id;

use super::{
    Avatar, Tone, View, button, column, container, entry, glyph, menu, modal, notice, row,
    scroll_area, text,
};
use crate::interaction::sensor;
use crate::runtime::Task;
use crate::{Center, Element, Fill, Widget, icon, layout, padding, theme};

/// The id of the search field.
const FIELD: &str = "find people";
/// The height of the list.
const LIST: f32 = 264.0;
/// The height of a row in the list.
const ROW: f32 = 44.0;

/// A person in the list.
pub struct Choice<'a, Message> {
    pub avatar: Avatar<'a>,
    pub name: &'a str,
    /// Tells them apart from other people with the same name.
    pub detail: Option<Cow<'a, str>>,
    pub is_chosen: bool,
    /// Published to select the person, or to unselect them again.
    pub on_toggle: Message,
    /// Published when the row becomes visible, for example to load the picture.
    pub on_show: Option<Message>,
}

/// A person who is selected.
pub struct Chosen<'a, Message> {
    pub name: &'a str,
    /// Tells them apart from other people with the same name.
    pub detail: Option<String>,
    /// Published to unselect the person.
    pub on_remove: Message,
}

/// The content of the dialog.
pub struct Picker<'a, Message> {
    pub title: &'a str,
    /// A line of text below the title.
    pub subtitle: Cow<'a, str>,
    /// The text in the search field.
    pub query: &'a str,
    pub on_query: fn(String) -> Message,
    /// Published when Enter is pressed in the search field.
    pub on_enter: Message,
    pub chosen: Vec<Chosen<'a, Message>>,
    pub choices: Vec<Choice<'a, Message>>,
    /// Why the selected people can't be used, if they can't.
    pub error: Option<Cow<'a, str>>,
    pub action: &'a str,
    /// Published by the main button, whose label is `action`. Without this the
    /// button is disabled.
    pub on_done: Option<Message>,
    pub on_cancel: Message,
}

/// Focus the search field.
pub fn focus<Message: Send + 'static>() -> Task<Message> {
    iced::widget::operation::focus(Id::new(FIELD))
}

impl<'a, Message: Clone + 'static> Picker<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let title = column![
            text::title(self.title),
            text::body(self.subtitle).style(Tone::Muted)
        ]
        .spacing(4);
        let field = entry::field("Type the name of a person")
            .id(FIELD)
            .value(self.query)
            .on_input(self.on_query)
            .on_submit(self.on_enter)
            .width(Fill)
            .text_size(theme::interface(theme::TEXT_BODY))
            .padding([10, 12]);
        let chosen = (!self.chosen.is_empty()).then(|| {
            let chips = self.chosen.into_iter().map(|chosen| {
                let name = text::label(chosen.name).style(Tone::Inherit);
                let detail = chosen.detail.map(|words| text::caption(words).into());
                let cross = glyph(icon::x()).size(12.0).tone(Tone::Inherit);
                let label = [View::from(name)].into_iter().chain(detail);
                let label = row(label.chain([cross.into()]));
                let chip = button::chip(label.spacing(6).align_y(Center));
                let chip = chip.style(theme::button::secondary);
                View::from(chip.on_press(chosen.on_remove))
            });
            View::from(row(chips).spacing(6).wrap())
        });
        let choices: View<'a, Message> = if self.choices.is_empty() {
            layout::center_x(text::small("No one found"))
                .padding(padding::vertical(24))
                .into()
        } else {
            let rows = self.choices.into_iter().map(|it| View::from(it.element()));
            // Leave room for the scrollbar beside the rows.
            let rows = column(rows).width(Fill).padding(padding::right(10));
            scroll_area(rows).width(Fill).height(Fill).into()
        };
        let list = container(choices).width(Fill).height(LIST);
        let actions = modal::buttons(vec![
            button::cancel("Cancel").on_press(self.on_cancel).into(),
            button::primary(self.action)
                .disabled(self.on_done.is_none())
                .on_press_maybe(self.on_done)
                .into(),
        ]);
        let error = self.error.map(|words| notice::error(words).into());
        let parts = [
            Some(title.into()),
            Some(field.into()),
            chosen,
            Some(list.into()),
            error,
        ];
        let parts = parts.into_iter().flatten().chain([actions.into()]);
        column(parts).spacing(12).width(Fill).into()
    }
}

super::element!(Picker);

impl<'a, Message: Clone + 'static> Choice<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let name = text::snug(text::name(self.name).style(Tone::Title));
        let detail = self.detail.map(|words| text::caption(words).into());
        let words = row([View::from(name)].into_iter().chain(detail))
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(Fill);
        let content = row![
            self.avatar.size(theme::AVATAR_ROW).on_card(),
            words,
            menu::check(self.is_chosen)
        ]
        .spacing(12)
        .align_y(Center)
        .width(Fill);
        let row = button::row(content)
            .height(ROW)
            .style(theme::button::quiet)
            .on_press(self.on_toggle);
        match self.on_show {
            Some(on_show) => sensor(Element::from(row))
                .on_show(move |_| on_show.clone())
                .boxed(),
            None => row.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::avatar;
    use iced_test::simulator;

    #[test]
    fn someone_is_chosen_and_taken_out_again() {
        let picker = |is_ready: bool| Picker {
            title: "New Message",
            subtitle: "Pick someone.".into(),
            query: "",
            on_query: |_| "query",
            on_enter: "enter",
            chosen: vec![Chosen {
                name: "Imke",
                detail: Some("imke@harbor.example".into()),
                on_remove: "out",
            }],
            choices: vec![Choice {
                avatar: avatar(7, "Ada"),
                name: "Ada Lovelace",
                detail: None,
                is_chosen: false,
                on_toggle: "in",
                on_show: None,
            }],
            error: None,
            action: "Create DM",
            on_done: is_ready.then_some("done"),
            on_cancel: "cancel",
        };
        let mut ui = simulator(Element::from(picker(true)));
        for words in ["Ada Lovelace", "Imke", "Create DM"] {
            ui.click(words).unwrap();
        }
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["in", "out", "done"]);
        let mut ui = simulator(Element::from(picker(false)));
        ui.click("Create DM").unwrap();
        assert_eq!(ui.into_messages().count(), 0);
    }
}
