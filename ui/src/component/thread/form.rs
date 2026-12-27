//! The form for a new thread, beside the chat: its name and its first message.

use std::borrow::Cow;

use iced::keyboard::key::Named;
use iced::keyboard::{self};

use super::mark;
use crate::component::composer::{self, Action, Binding, Content};
use crate::component::{View, column, container, conversation, entry, header, notice, text};
use crate::runtime::Task;
use crate::{Element, Fill, layout, padding, theme};

/// The id of the editor for the first message.
const TEXT: &str = "first message of a thread";
/// The id of the field for the name.
const NAME: &str = "name of a new thread";

/// The form for a new thread.
pub struct Form<'a, Message> {
    name: &'a str,
    on_name: Box<dyn Fn(String) -> Message + 'a>,
    content: &'a Content,
    on_action: Box<dyn Fn(Action) -> Message + 'a>,
    on_submit: Option<Message>,
    on_close: Message,
    error: Option<Cow<'a, str>>,
}

/// A form with the `name` of a new thread, and its first message in `content`.
pub fn form<'a, Message>(
    name: &'a str,
    on_name: impl Fn(String) -> Message + 'a,
    content: &'a Content,
    on_action: impl Fn(Action) -> Message + 'a,
    on_close: Message,
) -> Form<'a, Message> {
    Form {
        name,
        on_name: Box::new(on_name),
        content,
        on_action: Box::new(on_action),
        on_submit: None,
        on_close,
        error: None,
    }
}

impl<'a, Message> Form<'a, Message> {
    /// Set the message published for Enter. Without one, Enter does nothing.
    pub fn on_submit(mut self, on_submit: Option<Message>) -> Self {
        self.on_submit = on_submit;
        self
    }

    /// Show why the thread can't be created.
    pub fn error(mut self, error: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.error = error.map(Into::into);
        self
    }
}

/// Focus the editor for the first message.
pub fn focus<Message: Send + 'static>() -> Task<Message> {
    composer::focus(TEXT)
}

impl<'a, Message: Clone + 'static> Form<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        let header = header::beside("New Thread", true).on_close("Close", self.on_close.clone());
        let name = entry::field("New Thread")
            .id(NAME)
            .value(self.name)
            .on_input(self.on_name);
        let name = match self.on_submit.clone() {
            Some(on_submit) => name.on_submit(on_submit),
            None => name,
        };
        let name = name
            .width(Fill)
            .text_size(theme::interface(theme::TEXT_BODY))
            .padding([10, 12]);
        let error = self.error.map(|error| notice::error(error).into());
        let parts: [View<'a, Message>; 3] = [
            conversation::emblem(mark()),
            container(text::name("Thread Name"))
                .padding(padding::top(theme::MARGIN))
                .into(),
            name.into(),
        ];
        let parts = column(parts.into_iter().chain(error))
            .spacing(theme::MARGIN)
            .width(Fill);
        let parts = layout::bottom(parts)
            .padding(padding::all(theme::GUTTER_INSET).bottom(24))
            .width(Fill)
            .clip(true);
        let on_close = self.on_close;
        let on_submit = self.on_submit;
        let message = composer::composer(TEXT, self.content)
            .placeholder("Enter a message to start the conversation!")
            .on_action(self.on_action)
            .key_binding(move |key_press| {
                let modifiers = key_press.modifiers;
                let is_escape = key_press.key == keyboard::Key::Named(Named::Escape);
                match Binding::from_key_press(key_press) {
                    Some(Binding::Enter) if !modifiers.shift() => {
                        on_submit.clone().map(Binding::Custom)
                    }
                    Some(Binding::Unfocus) if is_escape => Some(Binding::Custom(on_close.clone())),
                    other => other,
                }
            });
        column![header, parts, message]
            .width(Fill)
            .height(Fill)
            .into()
    }
}

crate::component::element!(Form);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[derive(Debug, Clone)]
    enum Message {
        Name,
        Write,
        Submit,
        Close,
    }

    fn view<'a>(content: &'a Content, error: Option<&'a str>) -> testing::View<'a, Message> {
        let form = form(
            "boats",
            |_| Message::Name,
            content,
            |_| Message::Write,
            Message::Close,
        );
        let form = form.on_submit(Some(Message::Submit)).error(error);
        testing::view(form.into(), (420.0, 600.0))
    }

    #[test]
    fn enter_starts_the_thread_from_the_name_and_the_message() {
        let content = Content::with_text("Who has oars?");
        for y in [500.0, 572.0] {
            let mut ui = view(&content, None);
            testing::click(&mut ui, 200.0, y);
            let _ = ui.tap_key(Named::Enter);
            let is_sent = |it| matches!(it, Message::Submit);
            assert!(ui.into_messages().any(is_sent), "at {y}");
        }
    }

    #[test]
    fn what_is_wrong_is_said_below_the_name() {
        let content = Content::new();
        let mut ui = view(&content, Some("Enter a name for the thread."));
        let words = ui.find("Enter a name for the thread.").unwrap().bounds();
        assert!(words.y > ui.find("Thread Name").unwrap().bounds().y);
    }

    #[test]
    fn escape_and_the_cross_close_it() {
        let content = Content::new();
        let mut ui = view(&content, None);
        ui.click(testing::symbol("x")).unwrap();
        testing::click(&mut ui, 200.0, 572.0);
        let _ = ui.tap_key(Named::Escape);
        let closed = ui.into_messages().filter(|it| matches!(it, Message::Close));
        assert_eq!(closed.count(), 2);
    }
}
