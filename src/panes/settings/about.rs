//! The settings page about the app and its author.

use std::time::{Duration, Instant};

use ui::Action;
use ui::component::{about, text};
use ui::runtime::Task;

use super::{Row, row};
use crate::edition;
use crate::menubar::PROJECT;

/// The website of the author.
const AUTHOR: &str = "https://github.com/airstrike";
/// How many presses on the logo make it quack.
const PRESSES: usize = 5;
/// The time within which the presses must happen.
const SPAN: Duration = Duration::from_secs(2);
/// How long the "Quack!" is shown.
const QUACK: Duration = Duration::from_millis(1500);

/// The messages of the page.
#[derive(Debug, Clone)]
pub enum Message {
    /// Open an address in the browser.
    Open(&'static str),
    /// The logo was pressed.
    Press,
    /// Hide the "Quack!" that was shown at this time.
    Hush(Instant),
}

/// The state of the page.
#[derive(Default)]
pub struct State {
    /// The times of the recent presses on the logo.
    presses: Vec<Instant>,
    /// When the logo quacked, while the "Quack!" is shown.
    quack: Option<Instant>,
}

impl State {
    /// React to a message at the time `now`.
    pub fn update<I>(&mut self, message: Message, now: Instant) -> Action<I, Message> {
        match message {
            Message::Open(address) => {
                if let Err(err) = open::that_detached(address) {
                    tracing::warn!("Failed to open {address}: {err}");
                }
            }
            Message::Press => {
                self.presses.retain(|at| now.duration_since(*at) <= SPAN);
                self.presses.push(now);
                if self.presses.len() >= PRESSES {
                    self.presses.clear();
                    self.quack = Some(now);
                    let over = async { tokio::time::sleep(QUACK).await };
                    return Action::task(Task::perform(over, move |()| Message::Hush(now)));
                }
            }
            Message::Hush(at) => {
                self.quack.take_if(|quack| *quack == at);
            }
        }
        Action::none()
    }
}

/// The page as a single row.
pub(super) fn rows(state: &State) -> Vec<Row<'_, Message>> {
    let link = |address: &'static str| {
        let shown = address.trim_start_matches("https://");
        about::link(shown).on_press(Message::Open(address)).into()
    };
    let groups = vec![
        about::group([text::body("Written by Andy Terra").into(), link(AUTHOR)]),
        about::group([text::body("Source code").into(), link(PROJECT)]),
        about::group([
            text::caption("Built with iced and icedcn").into(),
            text::caption("\u{a9} 2026 Andy Terra. MIT license.").into(),
        ]),
    ];
    let page = about::page(
        about::logo(state.quack.map(|_| "Quack!"), Message::Press),
        edition::NAME,
        format!("Version {}", edition::version()),
        groups,
    );
    vec![row(
        "canard version author andy terra website github source code license mit copyright",
        page,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Press the logo at these times, in milliseconds after `start`.
    fn press(state: &mut State, start: Instant, times: impl IntoIterator<Item = u64>) {
        for time in times {
            let now = start + Duration::from_millis(time);
            let _ = state.update::<()>(Message::Press, now);
        }
    }

    #[test]
    fn five_quick_presses_make_the_logo_quack() {
        let (mut state, start) = (State::default(), Instant::now());
        press(&mut state, start, [0, 400, 800, 1200]);
        assert_eq!(state.quack, None);
        press(&mut state, start, [2000]);
        assert!(state.quack.is_some());
    }

    #[test]
    fn slow_presses_do_nothing() {
        let (mut state, start) = (State::default(), Instant::now());
        press(&mut state, start, (0..20).map(|index| index * 501));
        assert_eq!(state.quack, None);
    }

    #[test]
    fn the_count_starts_over_after_a_quack() {
        let (mut state, start) = (State::default(), Instant::now());
        press(&mut state, start, [0, 100, 200, 300, 400]);
        let first = state.quack.unwrap();
        let _ = state.update::<()>(Message::Hush(first), first + QUACK);
        press(&mut state, start, [500, 600, 700, 800]);
        assert_eq!(state.quack, None);
        press(&mut state, start, [900]);
        assert!(state.quack.is_some());
    }

    #[test]
    fn the_timer_of_an_earlier_quack_does_not_end_a_later_one() {
        let (mut state, start) = (State::default(), Instant::now());
        press(&mut state, start, [0, 1, 2, 3, 4]);
        let first = state.quack.unwrap();
        press(&mut state, start, [500, 501, 502, 503, 504]);
        let second = state.quack.unwrap();
        let _ = state.update::<()>(Message::Hush(first), first + QUACK);
        assert_eq!(state.quack, Some(second));
        let _ = state.update::<()>(Message::Hush(second), second + QUACK);
        assert_eq!(state.quack, None);
    }
}
