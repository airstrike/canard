//! The keyboard shortcuts that work in the whole window, and the list of all
//! shortcuts for the dialog.

use ui::component::shortcuts::{self, Section};
use ui::component::switcher::Step;
use ui::runtime::event::{self, Event, Status};
use ui::runtime::keyboard::key::{self, Code, Named};
use ui::runtime::keyboard::{self, Modifiers};
use ui::runtime::{Subscription, window};

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Open or close the quick switcher.
    Switch,
    /// Open or close the dialog with the keyboard shortcuts.
    List,
    /// Go to the previous or next conversation in the sidebar.
    Go(Step),
    /// The same, but skip conversations without unread messages.
    GoUnread(Step),
    /// Go to the Direct Messages page.
    Direct,
    /// Go to the organization at this position, counted from 1.
    Organization(usize),
    /// Search in the shown organization.
    Search,
    /// Mark the open conversation as read.
    Read,
    /// Mark all channels of the visible organization as read.
    ReadChannels,
    /// Go to the previous or next section of the settings.
    Section(Step),
}

/// An entry in the list of shortcuts.
struct Shortcut {
    words: &'static str,
    /// The key combinations. Each of them works.
    keys: &'static [Keys],
}

/// A key combination.
struct Keys {
    modifiers: Modifiers,
    key: Key,
    /// The action of the shortcut. `None` if it isn't handled here, but by the
    /// focused widget or the menu bar.
    action: Option<Action>,
    /// Whether the dialog shows this combination.
    is_listed: bool,
}

/// The key of a combination, without modifiers.
#[derive(Clone, Copy)]
enum Key {
    /// The key that types this character.
    Character(char),
    /// A digit in this range. The action gets its position in the range,
    /// counted from 1.
    Digits(usize, usize),
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Tab,
    Enter,
    Escape,
}

impl Keys {
    const fn new(modifiers: Modifiers, key: Key, action: Action) -> Self {
        Self {
            modifiers,
            key,
            action: Some(action),
            is_listed: true,
        }
    }

    /// A combination that is only listed here and handled somewhere else.
    const fn listed_only(modifiers: Modifiers, key: Key) -> Self {
        Self {
            modifiers,
            key,
            action: None,
            is_listed: true,
        }
    }

    /// Leave the combination out of the dialog. It still works.
    const fn unlisted(mut self) -> Self {
        self.is_listed = false;
        self
    }
}

const NONE: Modifiers = Modifiers::empty();
const ALT_SHIFT: Modifiers = Modifiers::ALT.union(Modifiers::SHIFT);
const CTRL_SHIFT: Modifiers = Modifiers::CTRL.union(Modifiers::SHIFT);

/// All shortcuts, in the order and sections of the dialog.
const ALL: &[(&str, &[Shortcut])] = &[
    (
        "Navigation",
        &[
            Shortcut {
                words: "Find a place",
                keys: &[Keys::new(
                    Modifiers::COMMAND,
                    Key::Character('k'),
                    Action::Switch,
                )],
            },
            Shortcut {
                words: "Previous or next channel",
                keys: &[
                    Keys::new(Modifiers::ALT, Key::Up, Action::Go(Step::Up)),
                    Keys::new(Modifiers::ALT, Key::Down, Action::Go(Step::Down)),
                ],
            },
            Shortcut {
                words: "Previous or next unread",
                keys: &[
                    Keys::new(ALT_SHIFT, Key::Up, Action::GoUnread(Step::Up)),
                    Keys::new(ALT_SHIFT, Key::Down, Action::GoUnread(Step::Down)),
                ],
            },
            Shortcut {
                words: "Go to Direct Messages",
                keys: &[Keys::new(
                    Modifiers::COMMAND,
                    Key::Digits(1, 1),
                    Action::Direct,
                )],
            },
            Shortcut {
                words: "Go to an organization",
                keys: &[Keys::new(
                    Modifiers::COMMAND,
                    Key::Digits(2, 9),
                    Action::Organization(1),
                )],
            },
            Shortcut {
                words: "Search",
                keys: &[Keys::new(
                    Modifiers::COMMAND,
                    Key::Character('f'),
                    Action::Search,
                )],
            },
        ],
    ),
    (
        "Messages",
        &[
            Shortcut {
                words: "Send",
                keys: &[Keys::listed_only(NONE, Key::Enter)],
            },
            Shortcut {
                words: "Start a new line",
                keys: &[Keys::listed_only(Modifiers::SHIFT, Key::Enter)],
            },
            Shortcut {
                words: "Edit your last message",
                keys: &[Keys::listed_only(NONE, Key::Up)],
            },
            Shortcut {
                words: "Previous or next image in viewer",
                keys: &[
                    Keys::listed_only(NONE, Key::Left),
                    Keys::listed_only(NONE, Key::Right),
                ],
            },
            Shortcut {
                words: "Mark as read",
                keys: &[Keys::new(NONE, Key::Escape, Action::Read)],
            },
            Shortcut {
                words: "Mark all channels as read",
                keys: &[Keys::new(
                    Modifiers::SHIFT,
                    Key::Escape,
                    Action::ReadChannels,
                )],
            },
        ],
    ),
    (
        "App",
        &[
            Shortcut {
                words: "Show this list",
                keys: &[Keys::new(
                    Modifiers::COMMAND,
                    Key::Character('/'),
                    Action::List,
                )],
            },
            Shortcut {
                words: "Open the settings",
                keys: &[Keys::listed_only(Modifiers::COMMAND, Key::Character(','))],
            },
            // The Control key on macOS too, as for the tabs of a browser. The
            // dialog has no room for all four combinations.
            Shortcut {
                words: "Previous or next settings section",
                keys: &[
                    Keys::new(CTRL_SHIFT, Key::Tab, Action::Section(Step::Up)),
                    Keys::new(Modifiers::CTRL, Key::Tab, Action::Section(Step::Down)),
                    Keys::new(Modifiers::CTRL, Key::PageUp, Action::Section(Step::Up)).unlisted(),
                    Keys::new(Modifiers::CTRL, Key::PageDown, Action::Section(Step::Down))
                        .unlisted(),
                ],
            },
        ],
    ),
];

fn all() -> impl Iterator<Item = &'static Keys> {
    let shortcuts = ALL.iter().flat_map(|(_, shortcuts)| *shortcuts);
    shortcuts.flat_map(|shortcut| shortcut.keys)
}

/// The key combination that opens the dialog with the shortcuts, for the menu
/// bar.
pub fn of_list() -> Option<(Modifiers, char)> {
    all().find_map(|keys| match (keys.key, keys.action) {
        (Key::Character(character), Some(Action::List)) => Some((keys.modifiers, character)),
        _ => None,
    })
}

/// The content of the dialog with the shortcuts.
pub fn sections() -> Vec<Section> {
    let shortcut = |shortcut: &'static Shortcut| shortcuts::Shortcut {
        words: shortcut.words,
        keys: shortcut
            .keys
            .iter()
            .filter(|keys| keys.is_listed)
            .map(names)
            .collect(),
    };
    let section = |(title, rows): &'static (&str, &[Shortcut])| Section {
        title,
        rows: rows.iter().map(shortcut).collect(),
    };
    ALL.iter().map(section).collect()
}

fn names(keys: &'static Keys) -> Vec<String> {
    let key = match keys.key {
        Key::Character(character) => character.to_uppercase().to_string(),
        Key::Digits(first, last) if first == last => first.to_string(),
        Key::Digits(first, last) => format!("{first}\u{2013}{last}"),
        Key::Up => "\u{2191}".to_owned(),
        Key::Down => "\u{2193}".to_owned(),
        Key::Left => "\u{2190}".to_owned(),
        Key::Right => "\u{2192}".to_owned(),
        Key::PageUp => "Page Up".to_owned(),
        Key::PageDown => "Page Down".to_owned(),
        Key::Tab => "Tab".to_owned(),
        Key::Enter => "Enter".to_owned(),
        Key::Escape => "Esc".to_owned(),
    };
    shortcuts::keys(keys.modifiers, key)
}

/// Listen for the shortcuts, whatever has the focus.
pub fn listen() -> Subscription<Action> {
    event::listen_with(handle)
}

fn handle(event: Event, status: Status, _window: window::Id) -> Option<Action> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modified_key,
        physical_key,
        modifiers,
        repeat: false,
        ..
    }) = event
    else {
        return None;
    };
    let letter = key.to_latin(physical_key).map(|it| it.to_ascii_lowercase());
    // On some keyboards, a slash requires Shift.
    let is_typed = |character: char| {
        let mut typed = [0; 4];
        let typed = &*character.encode_utf8(&mut typed);
        matches!(&modified_key, keyboard::Key::Character(it) if it == typed)
    };
    let digit = digit(physical_key);
    let is_named = |name| key == keyboard::Key::Named(name);
    let is_pressed = |keys: &&Keys| match keys.key {
        Key::Character(character) if character.is_ascii_punctuation() => {
            modifiers - Modifiers::SHIFT == keys.modifiers && is_typed(character)
        }
        Key::Character(character) => modifiers == keys.modifiers && letter == Some(character),
        Key::Digits(first, last) => {
            modifiers == keys.modifiers && digit.is_some_and(|it| (first..=last).contains(&it))
        }
        Key::Up => modifiers == keys.modifiers && is_named(Named::ArrowUp),
        Key::Down => modifiers == keys.modifiers && is_named(Named::ArrowDown),
        Key::PageUp => modifiers == keys.modifiers && is_named(Named::PageUp),
        Key::PageDown => modifiers == keys.modifiers && is_named(Named::PageDown),
        Key::Tab => modifiers == keys.modifiers && is_named(Named::Tab),
        // Escape is first handled by the focused widget, or closes a menu or
        // dialog. It only counts here if nothing else used it.
        Key::Escape => {
            status == Status::Ignored && modifiers == keys.modifiers && is_named(Named::Escape)
        }
        // The focused field or image viewer handles these keys.
        Key::Enter | Key::Left | Key::Right => false,
    };
    let keys = all().find(is_pressed)?;
    let action = match (keys.action?, keys.key, digit) {
        (Action::Organization(_), Key::Digits(first, _), Some(digit)) => {
            Action::Organization(digit - first + 1)
        }
        (action, ..) => action,
    };
    // On macOS, the menu bar handles these keys. They are left out here, so
    // that they don't act twice.
    let is_in_menu = cfg!(target_os = "macos") && action == Action::List;
    (!is_in_menu).then_some(action)
}

/// The digit of a key in the row above the letters. Some keyboards need Shift
/// to type it.
fn digit(key: key::Physical) -> Option<usize> {
    let key::Physical::Code(code) = key else {
        return None;
    };
    let digits = [
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
    ];
    let position = digits.iter().position(|it| *it == code);
    position.map(|position| position + 1)
}

/// The next position after `at` in the direction of `step` for which `wanted`
/// is true. It wraps around at the ends, and starts there if `at` is `None`.
pub fn next(wanted: &[bool], at: Option<usize>, step: Step) -> Option<usize> {
    let count = wanted.len();
    let start = match step {
        Step::Up => at.unwrap_or(count),
        Step::Down => at.map_or(0, |at| at + 1),
    };
    let mut positions = (0..count).map(|index| match step {
        Step::Up => (start + 2 * count - 1 - index) % count,
        Step::Down => (start + index) % count,
    });
    positions.find(|position| wanted[*position] && Some(*position) != at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::testing::press;

    fn handled(event: Event) -> Option<Action> {
        handle(event, Status::Captured, window::Id::unique())
    }

    #[test]
    fn a_shortcut_counts_with_its_own_keys_alone() {
        assert_eq!(
            handled(press(Modifiers::COMMAND, 'k')),
            Some(Action::Switch)
        );
        assert_eq!(handled(press(NONE, 'k')), None);
        let more = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(handled(press(more, 'k')), None);
    }

    #[test]
    fn the_list_opens_with_or_without_shift_where_there_is_no_menu_bar() {
        let expected = (!cfg!(target_os = "macos")).then_some(Action::List);
        assert_eq!(handled(press(Modifiers::COMMAND, '/')), expected);
        let shifted = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(handled(press(shifted, '/')), expected);
        assert_eq!(of_list(), Some((Modifiers::COMMAND, '/')));
    }

    #[test]
    fn the_arrows_and_the_digits_go_places() {
        let arrow = |modifiers, name| handled(ui::testing::press_named(modifiers, name));
        let up = arrow(Modifiers::ALT, Named::ArrowUp);
        assert_eq!(up, Some(Action::Go(Step::Up)));
        let down = arrow(ALT_SHIFT, Named::ArrowDown);
        assert_eq!(down, Some(Action::GoUnread(Step::Down)));
        assert_eq!(arrow(NONE, Named::ArrowUp), None);
        assert_eq!(arrow(NONE, Named::ArrowLeft), None);
        assert_eq!(arrow(NONE, Named::ArrowRight), None);
        let digit = |digit| handled(press(Modifiers::COMMAND, digit));
        assert_eq!(digit('1'), Some(Action::Direct));
        assert_eq!(digit('2'), Some(Action::Organization(1)));
        assert_eq!(digit('9'), Some(Action::Organization(8)));
        assert_eq!(digit('0'), None);
        assert_eq!(handled(press(NONE, '2')), None);
    }

    #[test]
    fn control_with_tab_or_a_page_key_changes_the_section_on_every_platform() {
        let pressed = |modifiers, name| handled(ui::testing::press_named(modifiers, name));
        let (previous, next) = (Action::Section(Step::Up), Action::Section(Step::Down));
        assert_eq!(pressed(Modifiers::CTRL, Named::Tab), Some(next));
        assert_eq!(pressed(CTRL_SHIFT, Named::Tab), Some(previous));
        assert_eq!(pressed(Modifiers::CTRL, Named::PageDown), Some(next));
        assert_eq!(pressed(Modifiers::CTRL, Named::PageUp), Some(previous));
        for modifiers in [NONE, Modifiers::SHIFT, Modifiers::LOGO] {
            for name in [Named::Tab, Named::PageUp, Named::PageDown] {
                assert_eq!(pressed(modifiers, name), None, "{modifiers:?} {name:?}");
            }
        }
    }

    #[test]
    fn the_list_names_the_digits_of_each_place() {
        let sections = sections();
        let mut rows = sections.iter().flat_map(|section| &section.rows);
        let mut last = |words| {
            let row = rows.find(|row| row.words == words).unwrap();
            row.keys[0].last().unwrap().clone()
        };
        assert_eq!(last("Go to Direct Messages"), "1");
        assert_eq!(last("Go to an organization"), "2\u{2013}9");
    }

    #[test]
    fn the_next_place_wraps_around_and_skips_filtered_ones() {
        let all = [true; 3];
        assert_eq!(next(&all, Some(2), Step::Down), Some(0));
        assert_eq!(next(&all, Some(0), Step::Up), Some(2));
        assert_eq!(next(&all, None, Step::Down), Some(0));
        assert_eq!(next(&all, None, Step::Up), Some(2));
        let some = [false, true, false, true];
        assert_eq!(next(&some, Some(1), Step::Down), Some(3));
        assert_eq!(next(&some, Some(2), Step::Up), Some(1));
        assert_eq!(next(&[false, true], Some(1), Step::Up), None);
        assert_eq!(next(&[], None, Step::Up), None);
    }

    #[test]
    fn escape_and_shift_escape_count_only_if_nothing_else_took_them() {
        for (modifiers, expected) in [
            (NONE, Some(Action::Read)),
            (Modifiers::SHIFT, Some(Action::ReadChannels)),
            (Modifiers::ALT, None),
            (ALT_SHIFT, None),
            (CTRL_SHIFT, None),
            (Modifiers::LOGO | Modifiers::SHIFT, None),
        ] {
            let escape = || ui::testing::press_named(modifiers, Named::Escape);
            assert_eq!(handled(escape()), None);
            let free = handle(escape(), Status::Ignored, window::Id::unique());
            assert_eq!(free, expected, "{modifiers:?}");
        }
    }

    #[test]
    fn no_keys_are_used_twice() {
        let names: Vec<_> = all().map(names).collect();
        for (index, keys) in names.iter().enumerate() {
            assert!(!names[..index].contains(keys), "{keys:?}");
        }
    }
}
