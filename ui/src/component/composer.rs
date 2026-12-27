//! The box for writing a message.

use std::borrow::Cow;

use iced::advanced::text::parser::PlainText;
use iced::keyboard::Modifiers;
use iced::widget::text::LineHeight;
use iced::widget::{Id, text_editor};
use iced::{Event, Top, edit, mouse};

pub use text_editor::{Action, Binding, Content, KeyPress};

use super::listener::{Outcome, is_held_enter, listener};
use super::{Destination, Tone, View, column, container, divider, message, notice, reply, row};
use crate::font::typography;
use crate::interaction::mouse_area;
use crate::runtime::Task;
use crate::{Element, Fill, Shrink, Theme, Widget, layout, padding, theme};

type Keys<'a, Message> = Box<dyn Fn(KeyPress) -> Option<Binding<Message>> + 'a>;

/// A text editor that grows with its text, up to a limit. Its box also holds
/// the reply bar, an error, the topic to send to and the attachments.
pub struct Composer<'a, Message> {
    name: &'static str,
    content: &'a Content,
    placeholder: Cow<'a, str>,
    prompt: Option<Prompt<'a, Message>>,
    on_action: Option<Box<dyn Fn(Action) -> Message + 'a>>,
    keys: Option<Keys<'a, Message>>,
    on_paste: Option<Message>,
    reply: Option<reply::Draft<'a, Message>>,
    destination: Option<Destination<'a, Message>>,
    attachments: Vec<Element<'a, Message>>,
    error: Option<&'a str>,
}

struct Prompt<'a, Message> {
    name: &'a str,
    tone: Tone,
    has_time: bool,
    on_focus: Message,
}

/// Edit `content`. The `name` is the id of the editor. It has to differ between
/// composers that are open at the same time.
pub fn composer<'a, Message>(name: &'static str, content: &'a Content) -> Composer<'a, Message> {
    Composer {
        name,
        content,
        placeholder: Cow::Borrowed(""),
        prompt: None,
        on_action: None,
        keys: None,
        on_paste: None,
        reply: None,
        destination: None,
        attachments: Vec::new(),
        error: None,
    }
}

/// Focus the editor of the composer with this name.
pub fn focus<Message: Send + 'static>(name: &'static str) -> Task<Message> {
    iced::widget::operation::focus(Id::new(name))
}

/// How many lines fit before the text scrolls.
const MAX_LINES: f32 = 10.0;
const BORDER: f32 = 1.0;

/// Whether these modifiers make a letter a shortcut instead of typed text.
/// macOS reports such a letter as if it was typed. With Alt it doesn't count,
/// since that types a character of its own on many keyboards.
pub(super) fn is_shortcut(modifiers: Modifiers) -> bool {
    modifiers.command() && !modifiers.alt()
}

/// A text editor at the size of a message, without a box around it.
pub(super) fn editor<'a, Message: Clone>(
    content: &'a Content,
) -> text_editor::TextEditor<'a, PlainText, Message, Theme> {
    let typography = typography::current();
    let style = typography.message();
    text_editor(content)
        .font(typography.message_font())
        .letter_spacing(style.spacing)
        .size(style.size)
        .line_height(LineHeight::Absolute(style.line().into()))
        .style(theme::text_editor::message)
}

impl<'a, Message> Composer<'a, Message> {
    /// Place the signed-in user's name and the draft under the corresponding
    /// columns of a compact message. Clicking the name requests focus.
    pub fn compact(mut self, name: &'a str, tone: Tone, has_time: bool, on_focus: Message) -> Self {
        self.prompt = Some(Prompt {
            name,
            tone,
            has_time,
            on_focus,
        });
        self
    }

    /// Set the placeholder shown while there is no text.
    pub fn placeholder(mut self, placeholder: impl Into<Cow<'a, str>>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Set the message published with each edit, to be applied with
    /// [`Content::perform`]. Without one the composer is disabled.
    pub fn on_action(mut self, on_action: impl Fn(Action) -> Message + 'a) -> Self {
        self.on_action = Some(Box::new(on_action));
        self
    }

    /// Decide what each key does. Return [`Binding::from_key_press`] for the
    /// usual behavior and `None` to swallow the key.
    pub fn key_binding(mut self, keys: impl Fn(KeyPress) -> Option<Binding<Message>> + 'a) -> Self {
        self.keys = Some(Box::new(keys));
        self
    }

    /// Set the message published when the user pastes, with the keyboard or
    /// from the menu bar. The editor inserts pasted text by itself, so this is
    /// for everything else, such as pictures.
    pub fn on_paste(mut self, on_paste: Message) -> Self {
        self.on_paste = Some(on_paste);
        self
    }

    /// Show the "Replying to" or "Editing message" bar above the text.
    pub fn reply(mut self, draft: reply::Draft<'a, Message>) -> Self {
        self.reply = Some(draft);
        self
    }

    /// Show which topic the message goes to, where the conversation doesn't
    /// make that clear.
    pub fn destination(mut self, destination: Option<Destination<'a, Message>>) -> Self {
        self.destination = destination;
        self
    }

    /// Show the attachments that will be sent with the text.
    pub fn attachments(mut self, attachments: Vec<Element<'a, Message>>) -> Self {
        self.attachments = attachments;
        self
    }
}

impl<'a, Message> Composer<'a, Message> {
    /// Show an error above the text.
    pub fn error(mut self, error: Option<&'a str>) -> Self {
        self.error = error;
        self
    }
}

impl<'a, Message: Clone + 'static> Composer<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        // Keep a one-line composer level with the user bar. The standard
        // card includes its border, while the compact footer adds a rule.
        let line = typography::current().message().line();
        let is_compact = self.prompt.is_some();
        let (dock, sides) = if is_compact {
            (theme::compact_dock(), 0)
        } else {
            (theme::DOCK - 2.0 * BORDER, 16)
        };
        let inset = ((dock - line) / 2.0).max(0.0);
        let mut editor = editor(self.content)
            .id(self.name)
            .placeholder(self.placeholder)
            .padding(padding::vertical(inset).horizontal(sides))
            .height(Shrink.max(MAX_LINES * line + 2.0 * inset));
        if let Some(on_action) = self.on_action {
            editor = editor.on_action(on_action);
        }
        let keys = self
            .keys
            .unwrap_or_else(|| Box::new(Binding::from_key_press));
        let on_paste = self.on_paste.clone();
        let editor = editor.key_binding(move |key_press| {
            let modifiers = key_press.modifiers;
            match keys(key_press) {
                Some(Binding::Insert(_)) if is_shortcut(modifiers) => None,
                Some(Binding::Paste) => Some(match &on_paste {
                    Some(on_paste) => {
                        Binding::Sequence(vec![Binding::Custom(on_paste.clone()), Binding::Paste])
                    }
                    None => Binding::Paste,
                }),
                other => other,
            }
        });
        // On macOS the menu bar owns the shortcut for pasting. It sends an edit
        // event instead of a key press, which the editor handles without asking
        // `key_binding`.
        let on_paste = self.on_paste;
        let editor = listener(editor.boxed(), move |event, outcome| {
            let is_paste = matches!(event, Event::Edit(edit::Command::Paste));
            on_paste
                .clone()
                .filter(|_| is_paste && outcome == Outcome::Captured)
        });
        // Ignore the repeats of a held Enter key, so that it sends only one
        // message.
        let editor = editor.skip(is_held_enter);
        // Match the width and right inset of a compact post.
        let (prompt, padding) = match &self.prompt {
            Some(prompt) => {
                let name = message::prompt(prompt.name, prompt.tone, prompt.has_time, inset);
                (name, padding::right(theme::GUTTER_INSET))
            }
            None => (layout::space().width(0).into(), iced::Padding::ZERO),
        };
        // Keep the editor in the same slot even when switching layouts.
        let draft = row![prompt, container(editor.boxed()).width(message::BODY)]
            .align_y(Top)
            .width(Fill)
            .padding(padding);
        // The editor handles its own presses first. Any remaining space,
        // including the whole sender column, can still focus the editor.
        let mut draft = mouse_area(draft);
        if let Some(prompt) = self.prompt {
            draft = draft
                .on_press(prompt.on_focus)
                .interaction(mouse::Interaction::Text);
        }

        let mut parts: Vec<View<'a, Message>> = Vec::new();
        if let Some(draft) = self.reply {
            parts.extend([draft.into(), divider::card().into()]);
        }
        if let Some(error) = self.error {
            let error =
                container(notice::error(error)).padding(padding::vertical(8).horizontal(16));
            parts.extend([error.into(), divider::card().into()]);
        }
        if let Some(destination) = self.destination {
            parts.extend([destination.into(), divider::card().into()]);
        }
        if !self.attachments.is_empty() {
            let attachments = row(self.attachments).spacing(12).wrap();
            parts.extend([
                container(attachments).padding(16).into(),
                divider::card().into(),
            ]);
        }
        // The parts have a column of their own, so that the editor is always the
        // second child. If its position changed, it would lose the focus.
        let content = column![column(parts).width(Fill), draft].width(Fill);
        let card = container(content).width(Fill);
        if is_compact {
            super::footer::footer(card)
        } else {
            super::footer::card(card.padding(BORDER).style(theme::container::dock))
        }
    }
}

super::element!(Composer);

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::{Code, Named, Physical};
    use iced::keyboard::{self, Key, Location};
    use iced::{Event, Point};
    use iced_test::core::clipboard;
    use iced_test::simulator;

    type View<'a> = crate::testing::View<'a, Message>;

    const WINDOW: (f32, f32) = (1024.0, 768.0);

    #[derive(Debug, Clone)]
    enum Message {
        Focus,
        Edit(Action),
        Submit,
        PasteImage,
    }

    fn view(content: &Content) -> Element<'_, Message> {
        composer("message", content)
            .placeholder("Message #general")
            .on_action(Message::Edit)
            .key_binding(|key_press| {
                let modifiers = key_press.modifiers;
                match Binding::from_key_press(key_press) {
                    Some(Binding::Enter) if !modifiers.shift() => {
                        Some(Binding::Custom(Message::Submit))
                    }
                    other => other,
                }
            })
            .on_paste(Message::PasteImage)
            .into()
    }

    fn press(ui: &mut View<'_>, key: Key, code: Code, modifiers: Modifiers) {
        press_or_hold(ui, key, code, modifiers, false);
    }

    fn press_or_hold(ui: &mut View<'_>, key: Key, code: Code, modifiers: Modifiers, repeat: bool) {
        ui.simulate([
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: key.clone(),
                modified_key: key,
                physical_key: Physical::Code(code),
                location: Location::Standard,
                modifiers,
                repeat,
                text: None,
            }),
        ]);
    }

    fn focused(content: &Content) -> View<'_> {
        let mut ui = crate::testing::plain(view(content), WINDOW);
        ui.point_at(Point::new(40.0, 20.0));
        ui.simulate(simulator::click());
        ui.drain().for_each(drop);
        ui
    }

    #[test]
    fn enter_submits_through_the_custom_binding() {
        let content = Content::with_text("hello");
        let mut ui = focused(&content);
        press(
            &mut ui,
            Key::Named(Named::Enter),
            Code::Enter,
            Modifiers::empty(),
        );
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(messages[..], [Message::Submit]), "{messages:?}");
    }

    #[test]
    fn the_letter_of_a_shortcut_is_not_typed() {
        assert!(is_shortcut(Modifiers::COMMAND));
        assert!(!is_shortcut(Modifiers::COMMAND | Modifiers::ALT));
        assert!(!is_shortcut(Modifiers::SHIFT));
        let content = Content::new();
        let mut ui = focused(&content);
        ui.simulate([crate::testing::press(Modifiers::COMMAND, 'k')]);
        let is_edit = |message| matches!(message, Message::Edit(action) if action.is_edit());
        assert!(!ui.into_messages().any(is_edit));
    }

    #[test]
    fn enter_that_is_held_submits_once() {
        let content = Content::with_text("hello");
        let mut ui = focused(&content);
        for is_held in [false, true, true] {
            let enter = Key::Named(Named::Enter);
            press_or_hold(&mut ui, enter, Code::Enter, Modifiers::empty(), is_held);
        }
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(messages[..], [Message::Submit]), "{messages:?}");

        // Holding Shift+Enter or a letter keeps inserting it.
        let mut ui = focused(&content);
        let enter = Key::Named(Named::Enter);
        press_or_hold(&mut ui, enter, Code::Enter, Modifiers::SHIFT, true);
        assert!(matches!(
            ui.into_messages().collect::<Vec<_>>()[..],
            [Message::Edit(Action::Edit(text_editor::Edit::Enter))]
        ));
    }

    #[test]
    fn shift_enter_inserts_a_line_break() {
        let mut content = Content::with_text("hello");
        let messages: Vec<_> = {
            let mut ui = focused(&content);
            press(
                &mut ui,
                Key::Named(Named::Enter),
                Code::Enter,
                Modifiers::SHIFT,
            );
            ui.into_messages().collect()
        };
        assert!(!messages.is_empty());
        for message in messages {
            let Message::Edit(action) = message else {
                panic!("expected an edit, got {message:?}");
            };
            content.perform(action);
        }
        assert_eq!(content.line_count(), 2);
    }

    fn from_menu(ui: &mut View<'_>) {
        crate::testing::paste(ui);
    }

    #[test]
    fn paste_also_asks_for_an_image() {
        let content = Content::new();
        let copied = || {
            let text = clipboard::Content::Text("words".into());
            Event::Clipboard(clipboard::Event::Read(Ok(text.into())))
        };
        let pasted = |paste: fn(&mut View<'_>)| {
            let mut ui = focused(&content);
            paste(&mut ui);
            ui.simulate([copied()]);
            ui.into_messages().collect::<Vec<_>>()
        };
        let by_key = pasted(|ui| {
            press(
                ui,
                Key::Character("v".into()),
                Code::KeyV,
                Modifiers::COMMAND,
            );
        });
        let from_the_menu = pasted(from_menu);
        for messages in [by_key, from_the_menu] {
            assert!(
                matches!(
                    messages[..],
                    [Message::PasteImage, Message::Edit(Action::Edit(_))]
                ),
                "{messages:?}"
            );
        }
    }

    #[test]
    fn typing_goes_on_when_something_above_the_text_appears_or_goes_away() {
        let mut content = Content::with_text("hello");
        content.perform(Action::Move(text_editor::Motion::Right));
        content.perform(Action::Move(text_editor::Motion::Right));
        let plain = || composer("message", &content).on_action(Message::Edit);
        let compact = || plain().compact("Ada", Tone::Body, true, Message::Focus);
        let picture = || vec![crate::component::text::body("picture").into()];
        let with_picture = || plain().attachments(picture());
        let with_error = || plain().error(Some("It failed."));
        let changes: [[Element<'_, Message>; 2]; 7] = [
            [plain().into(), with_picture().into()],
            [with_picture().into(), plain().into()],
            [plain().into(), with_error().into()],
            [with_error().into(), plain().into()],
            [plain().into(), compact().into()],
            [compact().into(), plain().into()],
            [compact().into(), compact().attachments(picture()).into()],
        ];
        for (index, [before, after]) in changes.into_iter().enumerate() {
            let mut frames = crate::testing::Frames::new(WINDOW);
            frames.focus(before, 0);
            let letter = crate::testing::press(Modifiers::empty(), 'x');
            let messages = frames.send(after, [letter]);
            let [Message::Edit(action)] = &messages[..] else {
                panic!("change {index}: {messages:?}");
            };
            let mut typed: Content = Content::with_text("hello");
            typed.move_to(content.cursor());
            typed.perform(action.clone());
            assert_eq!(typed.text().trim_end(), "hexllo", "change {index}");
        }
    }

    #[test]
    fn nothing_is_pasted_without_the_focus() {
        let content = Content::new();
        let mut ui = crate::testing::plain(view(&content), WINDOW);
        crate::testing::paste(&mut ui);
        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn the_height_follows_the_text_up_to_a_limit() {
        let height = |lines: usize| {
            let content = Content::with_text(&vec!["line"; lines].join("\n"));
            let below =
                crate::component::column![view(&content), crate::component::text::body("below")];
            let mut ui = crate::testing::plain(below, WINDOW);
            ui.find("below").unwrap().bounds().y
        };
        assert!(height(5) > height(1));
        assert!(height(40) > height(5));
        assert_eq!(height(40), height(60));
    }

    #[test]
    fn compact_drafts_follow_both_columns_and_grow_up_to_ten_lines() {
        use typography::{Field, Settings};

        let mut large = Settings::default();
        large.set(Field::MessageSize, 22.0);
        large.set(Field::MessageHeight, 2.0);
        large.set(Field::MessageWeight, typography::Weight::Semibold.value());
        for metrics in [Settings::default(), large] {
            for (width, lines) in [(900.0, 1), (theme::CONVERSATION_MIN, 3), (455.0, 12)] {
                for has_time in [false, true] {
                    let text = Content::with_text(&vec!["Draft"; lines].join("\n"));
                    let column =
                        metrics.with(|| {
                            let post = message::post(message::body("Hello").into())
                                .author(message::compact("Ada"))
                                .time("09:41", !has_time);
                            let draft = composer("message", &text)
                                .on_action(Message::Edit)
                                .compact("Bo", Tone::Body, has_time, Message::Focus);
                            crate::component::column![post, draft].width(Fill)
                        });
                    let mut ui = crate::testing::view(column.into(), (width, WINDOW.1));
                    let [name, body, prompt] =
                        ["Ada", "Hello", "Bo"].map(|word| ui.find(word).unwrap().bounds());
                    let draft = ui.find(Id::new("message")).unwrap().bounds();
                    assert_eq!(draft.x, body.x);
                    assert!((name.x + name.width - prompt.x - prompt.width).abs() < 0.01);
                    let dock = metrics.with(theme::compact_dock);
                    let extra = (lines.min(10) - 1) as f32 * metrics.message().line();
                    assert_eq!(draft.height, dock + extra);
                    assert_eq!(prompt.center_y(), draft.y + dock / 2.0);
                }
            }
        }
    }

    #[test]
    fn dragging_across_the_first_line_of_a_compact_draft_selects_it_for_typing() {
        let mut content = Content::with_text("Hello\nthere");
        let draft = composer("message", &content)
            .on_action(Message::Edit)
            .compact("Ada", Tone::Body, true, Message::Focus);
        let mut ui = crate::testing::view(draft.into(), (theme::CONVERSATION_MIN, 100.0));
        let y = ui.find("Ada").unwrap().bounds().center_y();
        let x = ui.find(Id::new("message")).unwrap().bounds().x;
        crate::testing::drag(&mut ui, [(x + 1.0, y), (x + 80.0, y)]);
        ui.typewrite("A");
        for message in ui.into_messages() {
            let Message::Edit(action) = message else {
                panic!("expected an edit");
            };
            content.perform(action);
        }
        assert_eq!(content.text().trim_end(), "A\nthere");
    }

    #[test]
    fn clicks_on_the_prompt_and_the_space_below_it_focus_the_draft() {
        use crate::testing;
        use iced_test::futures::futures::executor::block_on;

        let content = Content::with_text("Hello\nthere");
        let view = || {
            composer("message", &content)
                .on_action(Message::Edit)
                .compact("Ada", Tone::Body, true, Message::Focus)
                .into()
        };
        let mut frames = testing::Frames::new(WINDOW);
        let name = frames.find(view(), "Ada").unwrap();
        for point in [
            name.center(),
            Point::new(24.0, name.center_y() + theme::LINE),
        ] {
            let messages = frames.send_at(view(), testing::left_click(), point);
            assert!(matches!(messages[..], [Message::Focus]), "{messages:?}");
            block_on(frames.run(view, focus("message")));
            assert!(frames.is_focused(view(), "message"));
        }
        let events = frames.send(view(), [testing::press(Modifiers::empty(), 'a')]);
        assert!(matches!(events[..], [Message::Edit(Action::Edit(_))]));
    }

    #[test]
    fn the_compact_prompt_and_first_typed_line_share_a_baseline_at_both_scales() {
        use crate::testing;
        use typography::{Field, Settings};

        let mut large = Settings::default();
        large.set(Field::MessageSize, 20.0);
        large.set(Field::MessageHeight, 1.8);
        large.set(Field::MessageWeight, typography::Weight::Bold.value());
        let theme = testing::theme();
        for scale in [1.0, 2.0] {
            for (metrics, draft) in [(Settings::default(), "HH"), (large, "HH\nmore")] {
                let draw = |name, text| {
                    let content = Content::with_text(text);
                    let view = metrics.with(|| {
                        composer("message", &content)
                            .on_action(Message::Edit)
                            .compact(name, Tone::Body, true, Message::Focus)
                            .into()
                    });
                    testing::picture(view, (416.0, 100.0), None, &theme, scale)
                };
                let empty = draw(" ", if draft.contains('\n') { " \n " } else { " " });
                let ink = draw("HH", draft);
                // At this width the two columns split at 160. Scan the
                // first line for the bottom edge of each capital H.
                let split = (160.0 * scale) as usize * 4;
                let width = ink.width as usize * 4;
                let rows = (metrics.with(theme::compact_dock) * scale) as usize;
                let bottom = |columns: std::ops::Range<usize>| {
                    (0..rows)
                        .rev()
                        .find(|y| {
                            columns.clone().any(|x| {
                                let i = y * width + x;
                                ink.pixels[i].abs_diff(empty.pixels[i]) > 64
                            })
                        })
                        .unwrap()
                };
                let name = bottom(0..split);
                let text = bottom(split..width);
                assert!(
                    name.abs_diff(text) <= 1,
                    "{scale}× {draft:?}: {name} vs {text}"
                );
            }
        }
    }

    #[test]
    fn changing_message_typography_keeps_the_dock_aligned_and_caps_the_editor_at_ten_lines() {
        use typography::{Field, Settings};

        let height = |lines: usize, metrics: Settings| {
            let content = Content::with_text(&vec!["line"; lines].join("\n"));
            let editor = metrics.with(|| view(&content));
            let below = crate::component::column![editor, crate::component::text::body("below")];
            let mut ui = crate::testing::plain(below, WINDOW);
            ui.find("below").unwrap().bounds().y
        };
        let default = Settings::default();
        let mut metrics = default;
        metrics.set(Field::MessageSize, 20.0);
        metrics.set(Field::MessageHeight, 1.8);
        let line = metrics.message().line();
        assert_eq!(height(1, metrics), height(1, default));
        assert_eq!(height(2, metrics) - height(1, metrics), line);
        assert_eq!(height(50, metrics) - height(1, metrics), line * 9.0);
        metrics.set(Field::MessageSize, Field::MessageSize.max());
        metrics.set(Field::MessageHeight, Field::MessageHeight.max());
        assert!(height(1, metrics) >= metrics.message().line());
    }

    #[test]
    fn the_selection_and_the_cursor_end_where_the_letters_do() {
        const SIZE: (f32, f32) = (1100.0, 56.0);

        let theme = crate::testing::theme();
        // The rightmost column of pixels that differs between two pictures.
        let end = |before: &crate::testing::Picture, after: &crate::testing::Picture| {
            let pixels = before.pixels.chunks(4).zip(after.pixels.chunks(4));
            let changed = pixels.enumerate().filter(|(_, (old, new))| old != new);
            let columns = changed.map(|(index, _)| index % before.width as usize);
            columns.max().expect("something is drawn")
        };
        let resting =
            |content: &Content| crate::testing::picture(view(content), SIZE, None, &theme, 1.0);
        let focused = |content: &Content| {
            crate::testing::picture_focused(view(content), SIZE, (40.0, 28.0), &theme)
        };
        let check = |count| {
            let mut content = Content::with_text(&"m".repeat(count));
            content.perform(Action::Move(text_editor::Motion::DocumentEnd));
            let empty = Content::with_text(" ");
            let letters = resting(&content);
            let last = end(&resting(&empty), &letters);
            let cursor = end(&letters, &focused(&content));
            content.perform(Action::SelectAll);
            let selection = end(&letters, &focused(&content));
            assert!(cursor.abs_diff(last) <= 3 && selection.abs_diff(last) <= 3);
        };
        // Letters without the tracking would be 12 pixels wider in all.
        check(80);
        let mut metrics = typography::Settings::default();
        metrics.set(typography::Field::MessageSize, 17.0);
        metrics.set(typography::Field::MessageSpacing, 0.06);
        metrics.set(typography::Field::MessageHeight, 1.6);
        metrics.with(|| check(50));
    }
}
