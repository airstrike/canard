//! A picture attached to a message that isn't sent yet.

use std::borrow::Cow;

use iced::widget::image;
use iced::widget::image::Handle;

use super::{Tone, button, column, container, text};
use crate::{ContentFit, Element, Widget, icon, layout, padding, theme};

/// How far the upload of an attachment is.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum State<'a> {
    /// Uploading to the server.
    Uploading,
    /// Uploaded, so the message can be sent.
    Ready,
    /// The upload failed, for this reason.
    Failed(Cow<'a, str>),
}

/// A preview of the picture with its name and a button to remove it.
pub struct Attachment<'a, Message> {
    picture: &'a Handle,
    name: Cow<'a, str>,
    state: State<'a>,
    on_remove: Message,
}

/// Preview `picture`, which will be sent as `name`.
pub fn attachment<'a, Message>(
    picture: &'a Handle,
    name: impl Into<Cow<'a, str>>,
    state: State<'a>,
    on_remove: Message,
) -> Attachment<'a, Message> {
    Attachment {
        picture,
        name: name.into(),
        state,
        on_remove,
    }
}

impl<'a, Message: Clone + 'static> Attachment<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        const SIZE: f32 = 144.0;

        let picture = image(self.picture.clone())
            .width(SIZE)
            .height(SIZE)
            .content_fit(ContentFit::Cover)
            .border_radius(theme::RADIUS - 2.0)
            .opacity(match self.state {
                State::Failed(_) => 0.4,
                State::Uploading => 0.7_f32,
                State::Ready => 1.0,
            });
        let remove = layout::right(
            container(button::icon(icon::x()).height(28).on_press(self.on_remove))
                .style(theme::container::panel),
        )
        .padding(4);
        let status = match self.state {
            State::Uploading => text::caption("Uploading\u{2026}"),
            State::Ready => text::caption(self.name).style(Tone::Body),
            State::Failed(reason) => text::caption(format!("Failed: {reason}")).style(Tone::Danger),
        };
        container(
            column![
                layout::stack![picture.boxed(), Element::from(remove)].boxed(),
                container(text::line(status))
                    .width(SIZE)
                    .padding(padding::horizontal(2)),
            ]
            .spacing(6),
        )
        .style(theme::container::inset)
        .padding(theme::MARGIN)
        .into()
    }
}

super::element!(Attachment);

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn an_attachment_says_how_its_upload_is_going() {
        let picture = Handle::from_rgba(2, 2, vec![255; 16]);
        for (state, words) in [
            (State::Uploading, "Uploading\u{2026}"),
            (State::Ready, "paste-0.png"),
            (State::Failed("offline".into()), "Failed: offline"),
        ] {
            let mut ui = simulator(Element::from(attachment(
                &picture,
                "paste-0.png",
                state,
                (),
            )));
            assert!(ui.find(words).is_ok());
            ui.click(crate::testing::symbol("x")).unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }
}
