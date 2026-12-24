//! Creates people and channels with default settings.

use crate::organization::channel::{Channel, Topics};
use crate::organization::person::{Person, Presence, Role};

pub fn person(
    id: i64,
    name: &'static str,
    domain: &str,
    role: Role,
    presence: Presence,
    picture: bool,
) -> Person {
    const TIMEZONES: [&str; 5] = [
        "Europe/Lisbon",
        "America/New_York",
        "Asia/Kolkata",
        "Europe/Warsaw",
        "Pacific/Auckland",
    ];
    let mut person = Person {
        id,
        name,
        email: String::new(),
        role,
        presence,
        picture,
        timezone: TIMEZONES[(id.unsigned_abs() % 5) as usize],
    };
    person.email = format!("{}@{domain}", person.handle());
    person
}

pub fn channel(
    id: i64,
    name: &'static str,
    color: &'static str,
    description: &'static str,
) -> Channel {
    Channel {
        id,
        name,
        description,
        color,
        members: None,
        muted: false,
        pinned: false,
        notifies_all: None,
        notifies_mentions_of_all: None,
        left: Vec::new(),
        topics: Topics::Inherit,
        folder: None,
        archived: false,
        restricted: false,
    }
}
