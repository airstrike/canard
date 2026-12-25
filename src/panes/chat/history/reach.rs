//! How far back the messages of a place are loaded without a gap.

use crate::panes::chat::passage::Load;

/// All messages of a place from one of them to the newest are loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach {
    /// The oldest message of that range.
    pub from: i64,
    /// The load state of the messages before it.
    pub older: Load,
    /// Whether messages changed since the older ones were requested. The answer
    /// could then bring back moved or deleted messages.
    is_outdated: bool,
}

/// What to do with an answer for older messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Use it.
    Good,
    /// It is out of date, so request them again.
    Outdated,
    /// Ignore it, as nothing waits for it.
    Unknown,
}

impl Reach {
    /// A range that starts at this message.
    pub fn new(from: i64, has_oldest: bool) -> Self {
        Self {
            from,
            older: if has_oldest { Load::Done } else { Load::More },
            is_outdated: false,
        }
    }

    /// Mark the older messages as loading. Returns the message id to load from.
    /// `None` if there is nothing to load or it is loading already.
    pub fn begin(&mut self) -> Option<i64> {
        let should = matches!(self.older, Load::More | Load::Failed);
        should.then(|| {
            self.older = Load::Loading;
            self.is_outdated = false;
            self.from
        })
    }

    /// Mark a pending request as out of date, because messages changed.
    pub fn outdate(&mut self) {
        self.is_outdated = true;
    }

    /// What to do with the answer to a request for the messages before `from`.
    pub fn judge(&mut self, from: i64) -> Verdict {
        if self.older != Load::Loading || self.from != from {
            Verdict::Unknown
        } else if self.is_outdated {
            self.older = Load::More;
            Verdict::Outdated
        } else {
            Verdict::Good
        }
    }
}
