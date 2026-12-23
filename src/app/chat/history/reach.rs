//! How far back the messages of a place go without a gap.

use crate::app::chat::passage::Load;

/// The messages of a place from one of them to the newest are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach {
    /// The oldest of them.
    pub from: i64,
    /// How loading those before it goes.
    pub older: Load,
    /// Whether messages changed since the server was asked for more, so that
    /// its answer can bring back what is gone.
    is_outdated: bool,
}

/// What an answer is good for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// It fits what is known.
    Good,
    /// Ask again.
    Outdated,
    /// Nobody waits for it any longer.
    Stray,
}

impl Reach {
    /// The messages from this one on are here.
    pub fn new(from: i64, has_oldest: bool) -> Self {
        Self {
            from,
            older: if has_oldest { Load::Done } else { Load::More },
            is_outdated: false,
        }
    }

    /// Note that more is about to load. Returns the message to ask from,
    /// unless there is nothing to ask for.
    pub fn begin(&mut self) -> Option<i64> {
        let should = matches!(self.older, Load::More | Load::Failed);
        should.then(|| {
            self.older = Load::Loading;
            self.is_outdated = false;
            self.from
        })
    }

    /// Take in that messages changed.
    pub fn outdate(&mut self) {
        self.is_outdated = true;
    }

    /// What the answer to a question for those before `from` is good for.
    pub fn judge(&mut self, from: i64) -> Verdict {
        if self.older != Load::Loading || self.from != from {
            Verdict::Stray
        } else if self.is_outdated {
            self.older = Load::More;
            Verdict::Outdated
        } else {
            Verdict::Good
        }
    }
}
