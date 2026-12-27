//! A picture attached to a message that isn't sent yet.

use std::borrow::Cow;

use iced::widget::image;
use iced::widget::image::Handle;

use super::{Tone, button, column, container, text};
use crate::{ContentFit, Element, icon, layout, padding, theme};

/// How far the upload of an attachment is.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    on_open: Option<Message>,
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
        on_open: None,
        on_remove,
    }
}

impl<'a, Message: Clone + 'static> Attachment<'a, Message> {
    /// Open the full picture when its thumbnail is pressed.
    pub fn on_open(mut self, message: Message) -> Self {
        self.on_open = Some(message);
        self
    }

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
        let picture = button::bare(picture).on_press_maybe(self.on_open);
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
                layout::stack![picture, remove],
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
    use crate::testing;

    #[test]
    fn an_attachment_can_be_opened_or_removed_at_each_stage_of_upload() {
        let picture = Handle::from_rgba(2, 2, vec![255; 16]);
        for (state, words) in [
            (State::Uploading, "Uploading\u{2026}"),
            (State::Ready, "paste-0.png"),
            (State::Failed("offline".into()), "Failed: offline"),
        ] {
            let preview = attachment(&picture, "paste-0.png", state, "remove").on_open("open");
            let mut ui = testing::view(preview.into(), (360.0, 240.0));
            assert!(ui.find(words).is_ok());
            testing::click(&mut ui, 80.0, 80.0);
            ui.click(testing::symbol("x")).unwrap();
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["open", "remove"]);
        }
    }
}
