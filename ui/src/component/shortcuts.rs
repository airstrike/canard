//! The dialog that lists the keyboard shortcuts.

use iced::keyboard::Modifiers;
use icedcn::Weight;
use icedcn::widget::kbd::kbd;

use super::{Tone, View, column, container, modal, row, scroll_area, text};
use crate::{Center, Element, Fill, Shrink, Widget, layout, padding, theme};

/// The height of the list, in a window with enough room.
const HEIGHT: f32 = 560.0;

/// A group of shortcuts with a title.
pub struct Section {
    pub title: &'static str,
    pub rows: Vec<Shortcut>,
}

/// What a shortcut does, and its keys.
pub struct Shortcut {
    pub words: &'static str,
    /// The keys to press together. A shortcut can have several such
    /// combinations.
    pub keys: Vec<Vec<String>>,
}

/// The names of these keys, in the order that is usual on this platform.
pub fn keys(modifiers: Modifiers, key: String) -> Vec<String> {
    named(modifiers, key, cfg!(target_os = "macos"))
}

fn named(modifiers: Modifiers, key: String, is_mac: bool) -> Vec<String> {
    let names = if is_mac {
        [
            (Modifiers::CTRL, "\u{2303}"),
            (Modifiers::ALT, "\u{2325}"),
            (Modifiers::SHIFT, "\u{21e7}"),
            (Modifiers::LOGO, "\u{2318}"),
        ]
    } else {
        [
            (Modifiers::CTRL, "Ctrl"),
            (Modifiers::ALT, "Alt"),
            (Modifiers::SHIFT, "Shift"),
            (Modifiers::LOGO, "Super"),
        ]
    };
    let held = names.into_iter().filter(|(it, _)| modifiers.contains(*it));
    held.map(|(_, name)| name.to_owned()).chain([key]).collect()
}

/// Show the dialog over `base`, if there are `sections`. `on_close` is
/// published when it is dismissed.
pub fn over<'a, Message: Clone + 'static>(
    base: Element<'a, Message>,
    sections: Option<impl Fn() -> Vec<Section> + 'a>,
    on_close: Message,
) -> Element<'a, Message> {
    let is_open = sections.is_some();
    let list = modal::floating(modal::Size::Small, is_open, on_close, move || {
        sections.as_ref().map_or_else(
            || layout::space().boxed(),
            |sections| {
                let title = text::title("Keyboard Shortcuts");
                let sections = column(sections().into_iter().map(section));
                let list = container(sections.spacing(24).width(Fill));
                // Leave room for the scrollbar beside the keys.
                let list = scroll_area(list.padding(padding::right(16)).width(Fill));
                let list = container(list.width(Fill)).width(Fill);
                let list = list.height(Shrink.max(HEIGHT));
                column![title, list].spacing(20).width(Fill).into()
            },
        )
    });
    layout::stack![base, list].boxed()
}

fn section<'a, Message: 'a>(section: Section) -> View<'a, Message> {
    let title = text::role(
        section.title,
        theme::TEXT_LABEL,
        Weight::Semibold,
        Tone::Muted,
    );
    let rows = section.rows.into_iter().map(|shortcut| {
        let ways = shortcut.keys.into_iter().map(|keys| {
            let keys = keys
                .into_iter()
                .map(|key| View::from(kbd(text::caption(key))));
            View::from(row(keys).spacing(4).align_y(Center))
        });
        let words = container(text::body(shortcut.words)).width(Fill);
        let ways = row(ways).spacing(12).align_y(Center);
        let content = row![words, ways];
        View::from(content.spacing(16).align_y(Center).width(Fill))
    });
    let rows = [title.into()].into_iter().chain(rows);
    column(rows).spacing(12).width(Fill).into()
}

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;

    use super::*;
    use crate::testing;

    #[test]
    fn each_platform_names_its_keys() {
        let held = Modifiers::SHIFT | Modifiers::ALT;
        assert_eq!(named(held, "K".into(), true), ["\u{2325}", "\u{21e7}", "K"]);
        assert_eq!(named(held, "K".into(), false), ["Alt", "Shift", "K"]);
    }

    #[test]
    fn the_list_scrolls_in_a_low_window_and_escape_closes_it() {
        let sections = || {
            let row = |words| Shortcut {
                words,
                keys: vec![vec!["Ctrl".into(), "K".into()]],
            };
            vec![Section {
                title: "Places",
                rows: vec!["one"; 60].into_iter().map(row).collect(),
            }]
        };
        let base = || layout::space().width(Fill).height(Fill).boxed();
        let mut ui = testing::view(over(base(), Some(sections), ()), (600.0, 400.0));
        assert!(ui.find("Keyboard Shortcuts").is_ok());
        ui.tap_key(Named::Escape);
        assert_eq!(ui.into_messages().count(), 1);
    }
}
