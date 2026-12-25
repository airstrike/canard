//! How far the open conversations are read, and where the "new messages" line
//! goes.

use std::collections::{HashMap, HashSet};

use canard_client::event_queue::unread::Change;
use ui::component::conversation::Viewport;

use super::place::{Pane, Place};
use super::{Row, key};
use crate::org::unread;
use crate::panes::relocation::Relocation;

/// The "new messages" line: where the messages start that were unread when a
/// conversation was opened, or that arrived unseen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Divider {
    /// The first new message.
    pub id: i64,
    /// How many new messages there are.
    pub count: usize,
}

/// How far the messages of a pane reach.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shown {
    /// The newest message in the list.
    pub last: Option<i64>,
    /// Whether that is the newest message of the conversation.
    pub is_latest: bool,
}

/// The reading state of a conversation since it was opened.
struct Reading {
    place: Place,
    line: Option<Divider>,
    /// The newest message that is included in the line's count.
    counted: i64,
    /// Whether the line has been visible, so the bar with the count is not
    /// needed.
    is_done: bool,
    /// Whether the line still has to be set from the messages that were unread
    /// before the conversation was opened.
    is_new: bool,
    /// Whether a message was marked as unread while the conversation is open.
    /// Scrolling does not mark it as read then.
    is_retained: bool,
    /// Whether the message list has reported what it shows.
    is_placed: bool,
    /// The newest message that was unread when the line was dismissed. The next
    /// line goes below it.
    dismissed: i64,
    /// Whether the line was dismissed since the last [`State::follow`].
    is_dismissed: bool,
}

/// The reading state of the open conversations, by pane.
#[derive(Default)]
pub struct State {
    readings: HashMap<Pane, Reading>,
    /// What each pane's list last reported as visible, with the last message it
    /// had then.
    viewports: HashMap<Pane, (Viewport, Option<i64>)>,
    /// The panes that are scrolled far up from the end of their list.
    far: HashSet<Pane>,
}

impl State {
    /// Store which rows of its list a pane shows. `last` is the newest message
    /// in the list.
    pub fn record(&mut self, pane: Pane, viewport: Viewport, last: Option<i64>) {
        self.viewports.insert(pane, (viewport, last));
    }

    /// The first visible message or thread in a list that ends at the message
    /// `last`, or 0 if the start of the conversation is visible.
    pub fn top(&self, pane: Pane, last: Option<i64>) -> Option<i64> {
        let (viewport, _) = self.viewports.get(&pane).filter(|(_, it)| *it == last)?;
        let tops = viewport
            .rows
            .iter()
            .filter_map(|key| match super::row(*key) {
                (Some(Row::Welcome), _) => Some(0),
                (Some(Row::Message | Row::Thread), id) => Some(id),
                _ => None,
            });
        tops.min()
    }

    /// Store whether a pane is scrolled far up from the end of its list.
    pub fn detach(&mut self, pane: Pane, is_far: bool) {
        if is_far {
            self.far.insert(pane);
        } else {
            self.far.remove(&pane);
        }
    }

    /// Whether a pane is scrolled far up from the end of its list.
    pub fn is_far(&self, pane: Pane) -> bool {
        self.far.contains(&pane)
    }

    /// Forget the state of a pane that was closed.
    pub fn close(&mut self, pane: Pane) {
        self.viewports.remove(&pane);
        self.far.remove(&pane);
        self.readings.remove(&pane);
    }

    /// Update the line and the read state of `pane`, which shows `place`, if
    /// any. While the user is `watching`, visible messages count as read: this
    /// returns the last read message if any unread ones are up to it.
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
            let newest = unread.after(&reading.place, reading.dismissed).pop();
            reading.dismissed = newest.unwrap_or(reading.dismissed);
        }
        reading.is_retained &= unread.first(&reading.place).is_some();
        let new = unread.after(&reading.place, reading.dismissed);
        let first = new.first().copied();
        if reading.is_new {
            reading.is_new = false;
            reading.draw(first);
        }
        reading.count(unread);

        let viewport = self.viewports.get(&pane);
        let viewport = viewport.filter(|(_, last)| *last == shown.last && last.is_some());
        reading.is_placed |= viewport.is_some();
        if let (Some(line), Some((viewport, _))) = (reading.line, viewport) {
            reading.is_done |= viewport.rows.contains(&key(Row::New, line.id));
        }
        let is_at_end = shown.is_latest && viewport.is_some_and(|(viewport, _)| viewport.is_at_end);
        let read = shown
            .last
            .filter(|_| is_at_end && watching && !reading.is_retained);
        if read.is_none_or(|last| first > Some(last)) {
            // The message arrived while the user was not looking.
            reading.draw(first);
            reading.count(unread);
        }
        // Unread messages that Canard hides, such as those from before the
        // account was added, are marked as read too.
        let oldest = unread.oldest(&reading.place);
        read.filter(|last| oldest.is_some_and(|oldest| oldest <= *last))
    }

    /// The messages that were fully visible in a pane whose list ends at the
    /// message `last`, while the user is `watching`. Empty if a message was
    /// marked as unread.
    pub fn seen(&self, pane: Pane, last: Option<i64>, watching: bool) -> Vec<i64> {
        let is_held = |it: &Reading| it.is_retained;
        let viewport = self.viewports.get(&pane).filter(|(_, it)| *it == last);
        let Some((viewport, _)) = viewport.filter(|_| watching) else {
            return Vec::new();
        };
        if self.readings.get(&pane).is_none_or(is_held) {
            return Vec::new();
        }
        let rows = match viewport.rows.as_slice() {
            // The last row can continue below the visible part.
            [rows @ .., _] if !viewport.is_at_end => rows,
            rows => rows,
        };
        let messages = rows.iter().filter_map(|key| match super::row(*key) {
            (Some(Row::Message), id) => Some(id),
            _ => None,
        });
        messages.collect()
    }

    /// Treat open conversations as just opened, to use the unread messages that
    /// the server sent after a reconnect.
    pub fn refresh(&mut self) {
        for reading in self.readings.values_mut() {
            reading.is_new = true;
        }
    }

    /// Reset the lines whose first message was hidden in the meantime.
    pub fn revise(&mut self, unread: &unread::State) {
        for reading in self.readings.values_mut() {
            if reading
                .line
                .is_some_and(|line| unread.hidden.is_hidden(line.id))
            {
                reading.line = None;
                reading.is_done = false;
                reading.is_new = true;
            }
        }
    }

    /// Apply that messages were marked as unread, on this device or another.
    /// They stay unread while the conversation is open, and the line moves to
    /// them.
    pub fn retain(&mut self, change: &Change, unread: &unread::State) {
        let Change::Unread(messages) = change else {
            return;
        };
        for reading in self.readings.values_mut() {
            if messages.iter().any(|it| unread.has(&reading.place, it.id)) {
                reading.is_retained = true;
                reading.dismissed = 0;
                reading.line = None;
                reading.is_done = false;
            }
        }
    }

    /// Apply moves of topics.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        for reading in self.readings.values_mut() {
            reading.place.relocate(moves);
        }
    }

    /// The "new messages" line of a pane.
    pub fn line(&self, pane: Pane) -> Option<Divider> {
        self.readings.get(&pane)?.line
    }

    /// The same line, unless it has been visible already. The bar above the
    /// messages shows it.
    pub fn unseen(&self, pane: Pane) -> Option<Divider> {
        let reading = self.readings.get(&pane)?;
        reading
            .line
            .filter(|_| reading.is_placed && !reading.is_done)
    }

    /// Remove the line from a pane. The next line is for messages that arrive
    /// later.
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
            is_retained: false,
            is_placed: false,
            dismissed: 0,
            is_dismissed: false,
        }
    }

    /// Put the line at this message, unless there is a line already.
    fn draw(&mut self, first: Option<i64>) {
        if let (None, Some(id)) = (self.line, first) {
            self.line = Some(Divider { id, count: 0 });
            self.counted = id.saturating_sub(1);
        }
    }

    /// Add new messages below the line to its count.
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

    /// Unread messages, and a pane with the channel open.
    struct Desk {
        unread: unread::State,
        state: State,
        last: i64,
        is_watching: bool,
    }

    impl Desk {
        /// The channel up to message 10, with the unread messages `ids`.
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

        /// Scroll to the end of the messages, or to an earlier part.
        fn view(&mut self, is_at_end: bool, rows: Vec<u64>) -> Option<i64> {
            let viewport = Viewport { is_at_end, rows };
            self.state.record(PANE, viewport, Some(self.last));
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
        assert_eq!(desk.view(false, vec![]), None);
        assert_eq!(desk.view(true, vec![]), Some(10));
        assert_eq!(desk.view(true, vec![]), None, "there is nothing new");
        assert_eq!(desk.line(), Some((8, 3)));
    }

    #[test]
    fn a_message_is_not_read_before_it_is_in_view() {
        let mut desk = Desk::new([]);
        assert_eq!(desk.view(true, vec![]), None);
        desk.arrive();
        assert_eq!(desk.go_on(), None);
        assert_eq!(desk.view(true, vec![]), Some(11));
    }

    #[test]
    fn nothing_is_read_while_nobody_looks() {
        let mut desk = Desk::new([]);
        desk.view(true, vec![]);
        desk.is_watching = false;
        desk.arrive();
        assert_eq!(desk.view(true, vec![]), None);
        desk.arrive();
        assert_eq!(desk.view(true, vec![]), None);
        assert_eq!(desk.line(), Some((11, 2)));
        desk.is_watching = true;
        assert_eq!(desk.go_on(), Some(12));
        assert_eq!(desk.line(), Some((11, 2)), "the line stays");
    }

    #[test]
    fn what_is_marked_as_unread_stays_so_while_it_is_open() {
        let mut desk = Desk::new([]);
        desk.view(true, vec![]);
        let change = Change::Unread(unread([7, 8]));
        desk.unread.apply(change.clone());
        desk.state.retain(&change, &desk.unread);
        assert_eq!(desk.view(true, vec![]), None);
        desk.arrive();
        assert_eq!(desk.view(true, vec![]), None);
        assert_eq!(desk.line(), Some((7, 3)));
        // Marked as read with the menu or on another device.
        desk.unread.apply(Change::AllRead);
        desk.go_on();
        desk.arrive();
        assert_eq!(desk.view(true, vec![]), Some(12));
    }

    #[test]
    fn a_dismissed_divider_returns_only_for_later_messages() {
        for is_read in [true, false] {
            let mut desk = Desk::new([8, 9, 10]);
            desk.view(is_read, vec![]);
            assert_eq!(desk.line(), Some((8, 3)));
            desk.state.dismiss(PANE);
            desk.go_on();
            assert_eq!(desk.view(false, vec![]), None);
            assert_eq!(desk.line(), None);
            assert_eq!(desk.state.unseen(PANE), None);

            desk.is_watching = false;
            desk.arrive();
            desk.arrive();
            desk.view(true, vec![]);
            assert_eq!(desk.line(), Some((11, 2)));
        }
    }

    #[test]
    fn a_message_marked_as_unread_has_a_divider_after_one_was_dismissed() {
        let mut desk = Desk::new([8, 9]);
        desk.view(true, vec![]);
        desk.state.dismiss(PANE);
        desk.go_on();
        let change = Change::Unread(unread([7, 8]));
        desk.unread.apply(change.clone());
        desk.state.retain(&change, &desk.unread);
        desk.go_on();
        assert_eq!(desk.line(), Some((7, 2)));
        desk.state.dismiss(PANE);
        desk.go_on();
        assert_eq!(desk.line(), None);
    }

    #[test]
    fn new_messages_are_announced_until_the_divider_was_visible() {
        let mut desk = Desk::new([8, 9]);
        desk.go_on();
        assert_eq!(desk.state.unseen(PANE), None);
        desk.view(true, vec![]);
        assert_eq!(desk.state.unseen(PANE), Some(Divider { id: 8, count: 2 }));
        desk.view(false, vec![key(Row::New, 8)]);
        assert_eq!(desk.state.unseen(PANE), None);
        assert_eq!(desk.view(true, vec![]), None);
        assert_eq!(desk.state.unseen(PANE), None);
        assert_eq!(desk.line(), Some((8, 2)));
    }
}
