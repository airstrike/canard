//! Stands in for the system in tests, and records what would be shown.

use super::{Event, Notice, Teller, Trouble};

pub struct System {
    pub teller: Teller,
    /// How often the user was asked for permission.
    pub asked: usize,
    pub shown: Vec<Notice>,
    pub count: usize,
}

impl System {
    pub fn start(teller: Teller) -> Self {
        Self {
            teller,
            asked: 0,
            shown: Vec::new(),
            count: 0,
        }
    }

    pub fn trouble(&self) -> Option<Trouble> {
        None
    }

    pub fn ask(&mut self) {
        self.asked += 1;
        self.teller.tell(Event::Checked(Ok(())));
    }

    pub fn show(&mut self, notice: Notice) {
        self.ask();
        self.shown.retain(|shown| shown.key != notice.key);
        self.shown.push(notice);
    }

    pub fn withdraw(&mut self, keys: &[String]) {
        self.shown.retain(|shown| !keys.contains(&shown.key));
    }

    pub fn count(&mut self, count: usize) {
        self.count = count;
    }
}
