//! How far the open conversations are read, and where the new messages in
//! them start.

use std::collections::{HashMap, HashSet};

use canard_client::event_queue::unread::Change;
use ui::component::conversation::Sight;

use super::place::{Pane, Place};
use super::{Row, key};
use crate::app::relocation::Relocation;
use crate::org::unread;

/// Where the messages start that were unread when a conversation was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    /// The first of them.
    pub id: i64,
    /// How many there are.
    pub count: usize,
}

/// The messages that a pane shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shown {
    /// The newest of them.
    pub last: Option<i64>,
    /// Whether that is the newest of its conversation.
    pub is_latest: bool,
}

/// A conversation, since it was opened.
struct Reading {
    place: Place,
    line: Option<Line>,
    /// The newest message that the line counts.
    counted: i64,
    /// Whether the line was in view, or is of no interest.
    is_done: bool,
    /// Whether the unread messages from before it was opened are still to be
    /// taken in.
    is_new: bool,
    /// Whether something in it was marked as unread, which it stays.
    is_held: bool,
    /// Whether its messages are on the screen.
    is_placed: bool,
    /// The newest message that was unread when the line was dismissed. The
    /// next line is below it.
    passed: i64,
    /// Whether the line was dismissed since the unread messages were last
    /// looked at.
    is_dismissed: bool,
}

/// The open conversations, by the pane they are in.
#[derive(Default)]
pub struct State {
    readings: HashMap<Pane, Reading>,
    /// What was last seen of the list in each pane, with its last message.
    sights: HashMap<Pane, (Sight, Option<i64>)>,
    /// The panes whose list is scrolled well above its end.
    far: HashSet<Pane>,
}

impl State {
    /// Take in which part of its list a pane shows. The newest message in all
    /// of the list is `last`.
    pub fn see(&mut self, pane: Pane, sight: Sight, last: Option<i64>) {
        self.sights.insert(pane, (sight, last));
    }

    /// The first message or thread in view of a list that ends at the message
    /// `last`, or 0 at the start of all.
    pub fn top(&self, pane: Pane, last: Option<i64>) -> Option<i64> {
        let (sight, _) = self.sights.get(&pane).filter(|(_, it)| *it == last)?;
        let tops = sight.rows.iter().filter_map(|key| match super::row(*key) {
            (Some(Row::Welcome), _) => Some(0),
            (Some(Row::Message | Row::Thread), id) => Some(id),
            _ => None,
        });
        tops.min()
    }

    /// Take in whether a pane shows a part that is well above the end.
    pub fn stray(&mut self, pane: Pane, is_far: bool) {
        if is_far {
            self.far.insert(pane);
        } else {
            self.far.remove(&pane);
        }
    }

    /// Whether the end of a list is far below what its pane shows.
    pub fn is_far(&self, pane: Pane) -> bool {
        self.far.contains(&pane)
    }

    /// Forget what a pane showed that is closed.
    pub fn close(&mut self, pane: Pane) {
        self.sights.remove(&pane);
        self.far.remove(&pane);
        self.readings.remove(&pane);
    }

    /// Go on with what is open. In `pane` that is `place`, if any. Where the
    /// person is `watching`, they read what is in view: this returns the last
    /// message they read, if there is anything new up to that.
    pub fn follow(
        &mut self,
        pane: Pane,
        place: Option<Place>,
        shown: Shown,
        watching: bool,
        unread: &unread::State,
    ) -> Option<i64> {
        let Some(place) = place else {
            self.readings.remove(&pane);
            return None;
        };
        let reading = self
            .readings
            .entry(pane)
            .or_insert_with(|| Reading::new(place.clone()));
        if reading.place != place {
            *reading = Reading::new(place);
        }
        if reading.is_dismissed {
            reading.is_dismissed = false;
            let newest = unread.after(&reading.place, reading.passed).pop();
            reading.passed = newest.unwrap_or(reading.passed);
        }
        reading.is_held &= unread.first(&reading.place).is_some();
        let new = unread.after(&reading.place, reading.passed);
        let first = new.first().copied();
        if reading.is_new {
            reading.is_new = false;
            reading.draw(first);
        }
        reading.count(unread);

        let sight = self.sights.get(&pane);
        let sight = sight.filter(|(_, last)| *last == shown.last && last.is_some());
        reading.is_placed |= sight.is_some();
        if let (Some(line), Some((sight, _))) = (reading.line, sight) {
            reading.is_done |= sight.rows.contains(&key(Row::New, line.id));
        }
        let is_at_end = shown.is_latest && sight.is_some_and(|(sight, _)| sight.is_at_end);
        let read = shown
            .last
            .filter(|_| is_at_end && watching && !reading.is_held);
        if read.is_none_or(|last| first > Some(last)) {
            // It arrived while nobody looked.
            reading.draw(first);
            reading.count(unread);
        }
        // What does not show as unread is read all the same.
        let oldest = unread.oldest(&reading.place);
        read.filter(|last| oldest.is_some_and(|oldest| oldest <= *last))
    }

    /// The messages that a pane showed to their end, in a list that ends at the
    /// message `last`, while someone is `watching`. None count where something
    /// was marked as unread.
    pub fn seen(&self, pane: Pane, last: Option<i64>, watching: bool) -> Vec<i64> {
        let is_held = |it: &Reading| it.is_held;
        let sight = self.sights.get(&pane).filter(|(_, it)| *it == last);
        let Some((sight, _)) = sight.filter(|_| watching) else {
            return Vec::new();
        };
        if self.readings.get(&pane).is_none_or(is_held) {
            return Vec::new();
        }
        let rows = match sight.rows.as_slice() {
            // It can go on below what is in view.
            [rows @ .., _] if !sight.is_at_end => rows,
            rows => rows,
        };
        let messages = rows.iter().filter_map(|key| match super::row(*key) {
            (Some(Row::Message), id) => Some(id),
            _ => None,
        });
        messages.collect()
    }

    /// Take in what was unread before the connection was there, as if what is
    /// open was only opened now.
    pub fn refresh(&mut self) {
        for reading in self.readings.values_mut() {
            reading.is_new = true;
        }
    }

    /// Move the lines that are at a message which was hidden since.
    pub fn revise(&mut self, unread: &unread::State) {
        for reading in self.readings.values_mut() {
            if reading
                .line
                .is_some_and(|line| unread.fresh.is_hidden(line.id))
            {
                reading.line = None;
                reading.is_done = false;
                reading.is_new = true;
            }
        }
    }

    /// Take in what was marked as unread, here or elsewhere. It stays so while
    /// it is open, and the line goes there.
    pub fn hold(&mut self, change: &Change, unread: &unread::State) {
        let Change::Unread(messages) = change else {
            return;
        };
        for reading in self.readings.values_mut() {
            if messages.iter().any(|it| unread.has(&reading.place, it.id)) {
                reading.is_held = true;
                reading.passed = 0;
                reading.line = None;
                reading.is_done = false;
            }
        }
    }

    /// Follow topics that moved.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        for reading in self.readings.values_mut() {
            reading.place.relocate(moves);
        }
    }

    /// Where the new messages in a pane start.
    pub fn line(&self, pane: Pane) -> Option<Line> {
        self.readings.get(&pane)?.line
    }

    /// The same, for as long as it was not seen.
    pub fn unseen(&self, pane: Pane) -> Option<Line> {
        let reading = self.readings.get(&pane)?;
        reading
            .line
            .filter(|_| reading.is_placed && !reading.is_done)
    }

    /// Take the line out of a pane. The next one is for messages that are still
    /// to come.
    pub fn dismiss(&mut self, pane: Pane) {
        if let Some(reading) = self.readings.get_mut(&pane) {
            reading.line = None;
            reading.is_done = false;
            reading.is_dismissed = true;
        }
    }
}

impl Reading {
    fn new(place: Place) -> Self {
        Self {
            place,
            line: None,
            counted: 0,
            is_done: false,
            is_new: true,
            is_held: false,
            is_placed: false,
            passed: 0,
            is_dismissed: false,
        }
    }

    /// Start the new messages at this one, unless they start somewhere.
    fn draw(&mut self, first: Option<i64>) {
        if let (None, Some(id)) = (self.line, first) {
            self.line = Some(Line { id, count: 0 });
            self.counted = id.saturating_sub(1);
        }
    }

    /// Count the messages that arrived below the line.
    fn count(&mut self, unread: &unread::State) {
        if let Some(line) = &mut self.line {
            let newer = unread.after(&self.place, self.counted);
            line.count += newer.len();
            self.counted = newer.last().copied().unwrap_or(self.counted);
        }
    }
}

#[cfg(test)]
mod tests {
    use canard_client::event_queue;

    use super::*;

    const PANE: Pane = Pane::Main;

    fn unread(ids: impl IntoIterator<Item = i64>) -> Vec<event_queue::unread::Message> {
        let message = |id| event_queue::unread::Message {
            id,
            place: event_queue::unread::Place::Topic {
                stream_id: 1,
                topic: "boats".into(),
            },
            is_mention: false,
        };
        ids.into_iter().map(message).collect()
    }

    /// What is unread, and a pane with the channel open.
    struct Desk {
        unread: unread::State,
        state: State,
        last: i64,
        is_watching: bool,
    }

    impl Desk {
        /// The channel up to message 10, with the last ones unread.
        fn new(ids: impl IntoIterator<Item = i64>) -> Self {
            let mut known = unread::State::default();
            known.reset(unread(ids));
            Self {
                unread: known,
                state: State::default(),
                last: 10,
                is_watching: true,
            }
        }

        fn go_on(&mut self) -> Option<i64> {
            let shown = Shown {
                last: Some(self.last),
                is_latest: true,
            };
            let (place, watching) = (Some(Place::channel(1)), self.is_watching);
            let read = self
                .state
                .follow(PANE, place, shown, watching, &self.unread);
            if let Some(last) = read {
                let read = self.unread.after(&Place::channel(1), 0);
                let read = read.into_iter().filter(|id| *id <= last);
                self.unread.forget(&read.collect::<Vec<_>>());
            }
            read
        }

        /// Look at the end of the messages, or at an earlier part.
        fn look(&mut self, is_at_end: bool, rows: Vec<u64>) -> Option<i64> {
            let sight = Sight { is_at_end, rows };
            self.state.see(PANE, sight, Some(self.last));
            self.go_on()
        }

        fn arrive(&mut self) {
            self.last += 1;
            let change = Change::Unread(unread([self.last]));
            self.unread.apply(change);
        }

        fn line(&self) -> Option<(i64, usize)> {
            self.state.line(PANE).map(|line| (line.id, line.count))
        }
    }

    #[test]
    fn a_conversation_is_read_once_its_end_is_in_view() {
        let mut desk = Desk::new([8, 9, 10]);
        assert_eq!(desk.go_on(), None, "nothing is on the screen yet");
        assert_eq!(desk.look(false, vec![]), None);
        assert_eq!(desk.look(true, vec![]), Some(10));
        assert_eq!(desk.look(true, vec![]), None, "there is nothing new");
        assert_eq!(desk.line(), Some((8, 3)));
    }

    #[test]
    fn a_message_is_not_read_before_it_is_in_view() {
        let mut desk = Desk::new([]);
        assert_eq!(desk.look(true, vec![]), None);
        desk.arrive();
        assert_eq!(desk.go_on(), None);
        assert_eq!(desk.look(true, vec![]), Some(11));
    }

    #[test]
    fn nothing_is_read_while_nobody_looks() {
        let mut desk = Desk::new([]);
        desk.look(true, vec![]);
        desk.is_watching = false;
        desk.arrive();
        assert_eq!(desk.look(true, vec![]), None);
        desk.arrive();
        assert_eq!(desk.look(true, vec![]), None);
        assert_eq!(desk.line(), Some((11, 2)));
        desk.is_watching = true;
        assert_eq!(desk.go_on(), Some(12));
        assert_eq!(desk.line(), Some((11, 2)), "the line stays");
    }

    #[test]
    fn what_is_marked_as_unread_stays_so_while_it_is_open() {
        let mut desk = Desk::new([]);
        desk.look(true, vec![]);
        let change = Change::Unread(unread([7, 8]));
        desk.unread.apply(change.clone());
        desk.state.hold(&change, &desk.unread);
        assert_eq!(desk.look(true, vec![]), None);
        desk.arrive();
        assert_eq!(desk.look(true, vec![]), None);
        assert_eq!(desk.line(), Some((7, 3)));
        // Read after all, by the menu or elsewhere.
        desk.unread.apply(Change::AllRead);
        desk.go_on();
        desk.arrive();
        assert_eq!(desk.look(true, vec![]), Some(12));
    }

    #[test]
    fn a_line_that_was_dismissed_is_back_only_for_later_messages() {
        for is_read in [true, false] {
            let mut desk = Desk::new([8, 9, 10]);
            desk.look(is_read, vec![]);
            assert_eq!(desk.line(), Some((8, 3)));
            desk.state.dismiss(PANE);
            desk.go_on();
            assert_eq!(desk.look(false, vec![]), None);
            assert_eq!(desk.line(), None);
            assert_eq!(desk.state.unseen(PANE), None);

            desk.is_watching = false;
            desk.arrive();
            desk.arrive();
            desk.look(true, vec![]);
            assert_eq!(desk.line(), Some((11, 2)));
        }
    }

    #[test]
    fn a_message_marked_as_unread_has_a_line_after_one_was_dismissed() {
        let mut desk = Desk::new([8, 9]);
        desk.look(true, vec![]);
        desk.state.dismiss(PANE);
        desk.go_on();
        let change = Change::Unread(unread([7, 8]));
        desk.unread.apply(change.clone());
        desk.state.hold(&change, &desk.unread);
        desk.go_on();
        assert_eq!(desk.line(), Some((7, 2)));
        desk.state.dismiss(PANE);
        desk.go_on();
        assert_eq!(desk.line(), None);
    }

    #[test]
    fn new_messages_are_told_of_before_the_line_is_seen() {
        let mut desk = Desk::new([8, 9]);
        desk.go_on();
        assert_eq!(desk.state.unseen(PANE), None);
        desk.look(true, vec![]);
        assert_eq!(desk.state.unseen(PANE), Some(Line { id: 8, count: 2 }));
        desk.look(false, vec![key(Row::New, 8)]);
        assert_eq!(desk.state.unseen(PANE), None);
        assert_eq!(desk.look(true, vec![]), None);
        assert_eq!(desk.state.unseen(PANE), None);
        assert_eq!(desk.line(), Some((8, 2)));
    }
}
