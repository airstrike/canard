//! The keyboard shortcuts of the whole window, and the list of all of them.

use ui::component::shortcuts::{self, Section};
use ui::component::switcher::Step;
use ui::runtime::event::{self, Event, Status};
use ui::runtime::keyboard::key::{self, Code, Named};
use ui::runtime::keyboard::{self, Modifiers};
use ui::runtime::{Subscription, window};

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Ask where to go, or stop asking.
    Switch,
    /// List the shortcuts, or stop that.
    List,
    /// Go to the place before or after this one.
    Go(Step),
    /// The same among those with something unread.
    GoUnread(Step),
    /// Go to the direct messages of all organizations.
    Direct,
    /// Go to the organization at this position, counted from one.
    Organization(usize),
    /// Search here.
    Search,
    /// Mark the open place as read.
    Read,
}

/// Something to do with keys.
struct Shortcut {
    words: &'static str,
    /// Each way to do it.
    keys: &'static [Keys],
}

/// Keys that are pressed together.
struct Keys {
    modifiers: Modifiers,
    key: Key,
    /// What they do, unless that is heard where the focus is or in the menu
    /// bar.
    action: Option<Action>,
}

/// The key that is pressed last.
#[derive(Clone, Copy)]
enum Key {
    /// The one with this character.
    Character(char),
    /// The digits from one to another. The action gets which of them it is,
    /// counted from one.
    Digits(usize, usize),
    Up,
    Down,
    Enter,
    Escape,
}

impl Keys {
    const fn new(modifiers: Modifiers, key: Key, action: Action) -> Self {
        Self {
            modifiers,
            key,
            action: Some(action),
        }
    }

    /// Keys that something else hears.
    const fn elsewhere(modifiers: Modifiers, key: Key) -> Self {
        Self {
            modifiers,
            key,
            action: None,
        }
    }
}

const NONE: Modifiers = Modifiers::empty();
const ALT_SHIFT: Modifiers = Modifiers::ALT.union(Modifiers::SHIFT);

/// All of them, as the list shows them.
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
                keys: &[Keys::elsewhere(NONE, Key::Enter)],
            },
            Shortcut {
                words: "Start a new line",
                keys: &[Keys::elsewhere(Modifiers::SHIFT, Key::Enter)],
            },
            Shortcut {
                words: "Edit your last message",
                keys: &[Keys::elsewhere(NONE, Key::Up)],
            },
            Shortcut {
                words: "Mark as read",
                keys: &[Keys::new(NONE, Key::Escape, Action::Read)],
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
                keys: &[Keys::elsewhere(Modifiers::COMMAND, Key::Character(','))],
            },
        ],
    ),
];

fn all() -> impl Iterator<Item = &'static Keys> {
    let shortcuts = ALL.iter().flat_map(|(_, shortcuts)| *shortcuts);
    shortcuts.flat_map(|shortcut| shortcut.keys)
}

/// The keys of the list, for the menu bar.
pub fn of_list() -> Option<(Modifiers, char)> {
    all().find_map(|keys| match (keys.key, keys.action) {
        (Key::Character(character), Some(Action::List)) => Some((keys.modifiers, character)),
        _ => None,
    })
}

/// What the list shows.
pub fn sections() -> Vec<Section> {
    let shortcut = |shortcut: &'static Shortcut| shortcuts::Shortcut {
        words: shortcut.words,
        keys: shortcut.keys.iter().map(names).collect(),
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
        Key::Enter => "Enter".to_owned(),
        Key::Escape => "Esc".to_owned(),
    };
    shortcuts::keys(keys.modifiers, key)
}

/// Hear the shortcuts, whatever has the focus.
pub fn listen() -> Subscription<Action> {
    event::listen_with(hear)
}

fn hear(event: Event, status: Status, _window: window::Id) -> Option<Action> {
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
    // Some keyboards have a slash only together with Shift.
    let is_typed = |character: char| {
        let mut typed = [0; 4];
        let typed = &*character.encode_utf8(&mut typed);
        matches!(&modified_key, keyboard::Key::Character(it) if it == typed)
    };
    let digit = digit(physical_key);
    let is_pressed = |keys: &&Keys| match keys.key {
        Key::Character(character) if character.is_ascii_punctuation() => {
            modifiers - Modifiers::SHIFT == keys.modifiers && is_typed(character)
        }
        Key::Character(character) => modifiers == keys.modifiers && letter == Some(character),
        Key::Digits(first, last) => {
            modifiers == keys.modifiers && digit.is_some_and(|it| (first..=last).contains(&it))
        }
        Key::Up => modifiers == keys.modifiers && key == keyboard::Key::Named(Named::ArrowUp),
        Key::Down => modifiers == keys.modifiers && key == keyboard::Key::Named(Named::ArrowDown),
        // It is first for what has the focus or can be closed.
        Key::Escape => {
            status == Status::Ignored
                && modifiers == keys.modifiers
                && key == keyboard::Key::Named(Named::Escape)
        }
        // It does different things in different fields.
        Key::Enter => false,
    };
    let keys = all().find(is_pressed)?;
    let action = match (keys.action?, keys.key, digit) {
        (Action::Organization(_), Key::Digits(first, _), Some(digit)) => {
            Action::Organization(digit - first + 1)
        }
        (action, ..) => action,
    };
    // The menu bar has these keys on macOS, so that they count once.
    let is_in_menu = cfg!(target_os = "macos") && action == Action::List;
    (!is_in_menu).then_some(action)
}

/// The digit of a key above the letters, which on some keyboards gives it only
/// together with Shift.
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

/// The position after `at` in the direction of `step`, among these which are
/// `wanted`. It goes round at the ends, and begins there without an `at`.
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

    fn heard(event: Event) -> Option<Action> {
        hear(event, Status::Captured, window::Id::unique())
    }

    #[test]
    fn a_shortcut_counts_with_its_own_keys_alone() {
        assert_eq!(heard(press(Modifiers::COMMAND, 'k')), Some(Action::Switch));
        assert_eq!(heard(press(NONE, 'k')), None);
        let more = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(heard(press(more, 'k')), None);
    }

    #[test]
    fn the_list_opens_with_or_without_shift_where_there_is_no_menu_bar() {
        let expected = (!cfg!(target_os = "macos")).then_some(Action::List);
        assert_eq!(heard(press(Modifiers::COMMAND, '/')), expected);
        let shifted = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(heard(press(shifted, '/')), expected);
        assert_eq!(of_list(), Some((Modifiers::COMMAND, '/')));
    }

    #[test]
    fn the_arrows_and_the_digits_go_places() {
        let arrow = |modifiers, name| heard(ui::testing::press_named(modifiers, name));
        let up = arrow(Modifiers::ALT, Named::ArrowUp);
        assert_eq!(up, Some(Action::Go(Step::Up)));
        let down = arrow(ALT_SHIFT, Named::ArrowDown);
        assert_eq!(down, Some(Action::GoUnread(Step::Down)));
        assert_eq!(arrow(NONE, Named::ArrowUp), None);
        let digit = |digit| heard(press(Modifiers::COMMAND, digit));
        assert_eq!(digit('1'), Some(Action::Direct));
        assert_eq!(digit('2'), Some(Action::Organization(1)));
        assert_eq!(digit('9'), Some(Action::Organization(8)));
        assert_eq!(digit('0'), None);
        assert_eq!(heard(press(NONE, '2')), None);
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
    fn the_next_place_goes_round_and_skips_what_is_not_wanted() {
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
    fn escape_counts_only_if_nothing_else_took_it() {
        let escape = || ui::testing::press_named(NONE, Named::Escape);
        assert_eq!(heard(escape()), None);
        let free = hear(escape(), Status::Ignored, window::Id::unique());
        assert_eq!(free, Some(Action::Read));
    }

    #[test]
    fn no_keys_are_there_twice() {
        let names: Vec<_> = all().map(names).collect();
        for (index, keys) in names.iter().enumerate() {
            assert!(!names[..index].contains(keys), "{keys:?}");
        }
    }
}
