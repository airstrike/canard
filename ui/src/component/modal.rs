//! The dialog that every modal of the app is shown in.

use std::borrow::Cow;

use icedcn::widget::dialog;

use super::layer::above;
use super::{Container, View, column, container, notice, row, text};
use crate::{Element, Fill, Widget, layout, padding, theme};

/// How much of the window a modal takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// A question, as high as its content.
    Small,
    /// Lists below a header with a way out of its own, from edge to edge.
    Medium,
    /// A place of its own, which content fills from edge to edge.
    Large,
}

/// The button that opens a dialog, and the dialog while it is `open`.
/// `on_open_change` is published when the button is pressed and when the
/// dialog is dismissed. It lies above everything else in the window.
pub fn modal<'a, Message: Clone + 'static, T: Into<View<'a, Message>>>(
    size: Size,
    trigger: impl Fn() -> T + 'a,
    open: bool,
    on_open_change: impl Fn(bool) -> Message + 'a,
    content: impl Fn() -> Element<'a, Message> + 'a,
) -> Element<'a, Message> {
    let (width, padding, margin) = match size {
        Size::Small => (440.0, 24, 16.0),
        Size::Medium => (480.0, 0, 16.0),
        Size::Large => (1080.0, 0, 40.0),
    };
    let dialog = dialog::dialog(
        move |handle| handle.trigger(trigger().into()),
        move |_| content(),
    )
    .open(open)
    .on_open_change(on_open_change)
    .show_close_button(size != Size::Medium)
    .max_width(width)
    .padding(padding)
    .margin(margin);
    above(dialog).boxed()
}

/// A dialog that something else opens. `on_close` is published when it is
/// dismissed.
pub fn floating<'a, Message: Clone + 'static>(
    size: Size,
    open: bool,
    on_close: Message,
    content: impl Fn() -> Element<'a, Message> + 'a,
) -> Element<'a, Message> {
    modal(
        size,
        || container(layout::space()),
        open,
        move |_| on_close.clone(),
        content,
    )
}

/// Ask something on top of `base`, if there is a `question`.
pub fn ask<'a, Message: Clone + 'static>(
    base: Element<'a, Message>,
    question: Option<impl Fn() -> Element<'a, Message> + 'a>,
    on_close: Message,
) -> Element<'a, Message> {
    over(Size::Small, base, question, on_close)
}

/// Lay a dialog of this `size` over `base`, if there is `content` for one.
pub fn over<'a, Message: Clone + 'static>(
    size: Size,
    base: Element<'a, Message>,
    content: Option<impl Fn() -> Element<'a, Message> + 'a>,
    on_close: Message,
) -> Element<'a, Message> {
    let is_open = content.is_some();
    let dialog = floating(size, is_open, on_close, move || match &content {
        Some(content) => content(),
        None => layout::space().boxed(),
    });
    layout::stack![base, dialog].boxed()
}

/// Content for a small modal that asks whether to go on: a title, what will
/// happen, what went `wrong` with it, and the ways out.
pub fn question<'a, Message: 'a>(
    title: impl Into<Cow<'a, str>>,
    words: impl Into<Cow<'a, str>>,
    wrong: Option<&'a str>,
    actions: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let words: Cow<'a, str> = words.into();
    form(title, text::body(words), wrong, actions)
}

/// Content for a small modal with something to fill in or to read, and what
/// went `wrong` with it. A long title goes on below itself.
pub fn form<'a, Message: 'a>(
    title: impl Into<Cow<'a, str>>,
    content: impl Into<Element<'a, Message>>,
    wrong: Option<&'a str>,
    actions: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let title: Cow<'a, str> = title.into();
    let title = text::broken(text::title(title).width(Fill));
    let title = container(title).padding(padding::right(32));
    let actions = ways_out(actions.into_iter().map(View::from).collect());
    let parts = [View::from(title), content.into().into()]
        .into_iter()
        .chain(wrong.map(|words| notice::error(words).into()))
        .chain([actions.padding(padding::top(theme::MARGIN)).into()]);
    column(parts).spacing(12).width(Fill).into()
}

/// The buttons at the end of a dialog, at its right edge. The main one comes
/// last.
pub(super) fn ways_out<'a, Message: 'a>(
    actions: Vec<View<'a, Message>>,
) -> Container<View<'a, Message>> {
    layout::right(row(actions).spacing(12).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::button;
    use iced::keyboard::key::Named;
    use iced_test::simulator;

    fn settings<'a>(open: bool) -> Element<'a, bool> {
        modal(
            Size::Small,
            || button::icon(crate::icon::settings()),
            open,
            |open| open,
            || question("Settings", "Shall we?", None, Vec::new()),
        )
    }

    #[test]
    fn the_trigger_asks_for_the_modal_to_open() {
        let mut ui = simulator(settings(false));
        assert!(ui.find("Settings").is_err());
        ui.click(crate::testing::symbol("settings")).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, [true]);
    }

    #[test]
    fn an_open_modal_shows_its_question() {
        let mut ui = simulator(settings(true));
        assert!(ui.find("Settings").is_ok());
        assert!(ui.find("Shall we?").is_ok());
    }

    #[test]
    fn what_is_asked_lies_over_what_is_there() {
        for is_asking in [false, true] {
            let base = text::body("base").into();
            let ask_it = || question("Leave?", "For good.", Some("Refused"), Vec::new());
            let mut ui = simulator(ask(base, is_asking.then_some(ask_it), ()));
            assert!(ui.find("base").is_ok());
            assert_eq!(ui.find("For good.").is_ok(), is_asking);
            assert_eq!(ui.find("Refused").is_ok(), is_asking);
        }
    }

    #[test]
    fn the_ways_out_are_at_the_right_with_the_main_one_last() {
        // The dialog is as wide as it gets, and as narrow.
        for (window, right) in [(1000.0, 720.0), (360.0, 344.0)] {
            let ask = || {
                let ways = vec![
                    button::secondary("Cancel").on_press("stayed").into(),
                    button::danger("Remove All Embeds").on_press("left").into(),
                ];
                question("Leave?", "For good.", None, ways)
            };
            let dialog = floating(Size::Small, true, "closed", ask);
            let mut ui = crate::testing::view(dialog, (window, 500.0));
            let mut find = |words: &str| ui.find(words).unwrap().bounds();
            let (cancel, main) = (find("Cancel"), find("Remove All Embeds"));
            assert_eq!(cancel.center_y(), main.center_y());
            assert!(cancel.x + cancel.width < main.x);
            // What is left is the padding of the dialog and of the button.
            let left = right - (main.x + main.width);
            assert!((24.0..=48.0).contains(&left), "{left} in {window}");
            // The keyboard starts at the way back.
            let _ = ui.tap_key(Named::Enter);
            let messages: Vec<_> = ui.into_messages().collect();
            assert_eq!(messages, ["stayed"]);
        }
    }

    #[test]
    fn a_long_title_makes_a_dialog_no_wider() {
        for title in ["Harbor ".repeat(20), "Harbor".repeat(20)] {
            let ask = || question(title.trim(), "For good.", None, Vec::new());
            let dialog = floating(Size::Small, true, (), ask);
            let mut ui = crate::testing::view(dialog, (1000.0, 700.0));
            let bounds = ui.find(title.trim()).unwrap().bounds();
            assert!(bounds.x >= 280.0 && bounds.x + bounds.width <= 720.0);
            assert!(bounds.height > 40.0, "{bounds:?}");
        }
    }

    #[test]
    fn escape_dismisses_a_floating_modal() {
        let ask = || question("Leave?", "For good.", None, Vec::new());
        let mut ui = simulator(floating(Size::Small, true, "closed", ask));
        let _ = ui.tap_key(Named::Escape);
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["closed"]);
    }
}
