//! The list of communities (Zulip servers) to sign in to, below the field for
//! the address.

use std::borrow::Cow;

use iced::widget::image::Handle;
use iced::widget::operation::{self, Animation};
use iced::widget::{Id, image, scrollable};
use icedcn::widget::spinner::spinner;

use super::{Tone, View, button, column, container, notice, row, scroll_area, text};
use crate::runtime::Task;
use crate::{Center, Element, Fill, Widget, layout, padding, theme};

/// The id of the list.
const LIST: &str = "communities";
/// The height of a row.
const ROW: f32 = 52.0;
/// The width and height of a logo, or of the tile with the initials.
const MARK: f32 = 36.0;
/// The height of the list. It is fixed, whatever the number of rows.
const HEIGHT: f32 = 4.0 * ROW;

/// A community in the list.
pub struct Choice<'a, Message> {
    name: Cow<'a, str>,
    detail: Cow<'a, str>,
    picture: Option<&'a Handle>,
    active: bool,
    on_press: Option<Message>,
}

/// A row with the name of a community, and its address as the `detail` below.
pub fn choice<'a, Message>(
    name: impl Into<Cow<'a, str>>,
    detail: impl Into<Cow<'a, str>>,
) -> Choice<'a, Message> {
    Choice {
        name: name.into(),
        detail: detail.into(),
        picture: None,
        active: false,
        on_press: None,
    }
}

impl<'a, Message: Clone + 'static> Choice<'a, Message> {
    /// Show the logo. Without one, the initials of the name show.
    pub fn picture(mut self, picture: Option<&'a Handle>) -> Self {
        self.picture = picture;
        self
    }

    /// Whether this row is selected, so that Enter chooses it.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Set the message published when it is pressed.
    pub fn on_press(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    fn element(self) -> Element<'a, Message> {
        let words = column![
            text::snug(text::name(self.name.clone()).style(Tone::Title)),
            text::line(text::caption(self.detail)),
        ]
        .spacing(1)
        .width(Fill);
        let mark = match self.picture {
            Some(picture) => image(picture.clone())
                .width(MARK)
                .height(MARK)
                .border_radius(theme::RADIUS)
                .boxed()
                .into(),
            None => monogram(&self.name, MARK, theme::TEXT_LABEL),
        };
        let content = row![mark, words].spacing(12).align_y(Center).width(Fill);
        button::row(content)
            .height(ROW)
            .style(theme::button::section(self.active))
            .disabled(self.on_press.is_none())
            .on_press_maybe(self.on_press)
            .into()
    }
}

super::element!(Choice);

/// The initials of a name on a tile, for a community without a logo.
pub(super) fn monogram<'a, Message: 'a>(name: &str, size: f32, letters: f32) -> View<'a, Message> {
    let initials = text::initials(name, 2);
    let initials = text::role(initials, letters, icedcn::Weight::Medium, Tone::Inherit);
    container(initials)
        .center(size)
        .style(theme::container::monogram)
        .into()
}

/// What shows below the rows of the list.
pub enum Note<'a, Message> {
    None,
    /// The list is still loading, so more rows can follow.
    Searching,
    Words(&'a str),
    /// An error, and the message that the button to retry publishes.
    Problem(&'a str, Message),
}

/// The list of communities, with a `note` below them.
pub fn list<'a, Message: Clone + 'static>(
    rows: impl IntoIterator<Item = Choice<'a, Message>>,
    note: Note<'a, Message>,
) -> Element<'a, Message> {
    let mut rows = rows.into_iter().peekable();
    let is_alone = rows.peek().is_none();
    let note: Option<View<'a, Message>> = match note {
        Note::None => None,
        Note::Searching => Some(
            layout::center_x(spinner().size(20.0))
                .padding(padding::vertical(16))
                .into(),
        ),
        // Without rows, the text is in the middle of the list.
        Note::Words(words) if is_alone => {
            let words = text::small(words).align_x(Center);
            return container(words)
                .padding(16)
                .center_x(Fill)
                .center_y(HEIGHT)
                .into();
        }
        Note::Words(words) => Some(
            layout::center_x(text::small(words).align_x(Center))
                .padding([24, 16])
                .into(),
        ),
        Note::Problem(words, on_retry) => Some(
            container(notice::problem(words, on_retry))
                .padding(padding::top(theme::MARGIN))
                .width(Fill)
                .into(),
        ),
    };
    let rows = rows.map(|it| View::from(it.element()));
    // Leave room for the scrollbar beside the rows.
    let rows = column(rows.chain(note))
        .width(Fill)
        .padding(padding::right(10));
    let list = scroll_area(rows).id(LIST).width(Fill).height(Fill);
    container(list).width(Fill).height(HEIGHT).into()
}

/// Scroll the list to the row at this position.
pub fn reveal<Message: Send + 'static>(position: usize) -> Task<Message> {
    let above = position.saturating_sub(2) as f32 * ROW;
    let offset = scrollable::AbsoluteOffset { x: 0.0, y: above };
    operation::scrollable::scroll_to(Id::new(LIST), offset, Animation::Instant)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_place_is_chosen_and_a_problem_can_be_tried_again() {
        let kelp = choice("Kelp", "kelp.example").on_press(Some("kelp"));
        let mut ui = simulator(list([kelp], Note::Problem("It broke.", "retry")));
        ui.click("kelp.example").unwrap();
        ui.click("Retry").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["kelp", "retry"]);
    }
}
