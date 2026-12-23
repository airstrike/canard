//! Allotment Twelve.

use super::outline;
use super::talk::{Talk, direct, topic};
use crate::organization::channel::{Channel, Topics};
use crate::organization::person::{Person, Presence, Role};

const DOMAIN: &str = "allotment.test";

pub fn people() -> Vec<Person> {
    use Presence::{Active, Idle, Unseen};
    use Role::{Admin, Member, Owner};
    [
        (8, "Wren Halloway", Member, Active, true),
        (51, "Maud Pettifer", Owner, Active, true),
        (52, "Hollis Greaves", Admin, Active, false),
        (53, "Anselm Birdwhistle", Member, Idle, true),
        (54, "Oluchi Barrow", Member, Unseen, true),
        (55, "Greta Nightingale-Umar", Member, Unseen, false),
    ]
    .into_iter()
    .map(|(id, name, role, presence, picture)| {
        outline::person(id, name, DOMAIN, role, presence, picture)
    })
    .collect()
}

pub fn channels() -> Vec<Channel> {
    let mut channels = vec![
        outline::channel(21, "general", "#76ce90", "Gate, shed, hose and weather."),
        outline::channel(22, "seed-swap", "#fae589", "Take one, leave one."),
        outline::channel(23, "plot-questions", "#c2726a", "One question per topic."),
        outline::channel(24, "committee", "#95a5fd", "Minutes and biscuits."),
    ];
    channels[2].topics = Topics::Named;
    channels[3].members = Some(vec![51, 52]);
    channels
}

pub fn talks() -> Vec<Talk> {
    vec![
        topic("general", "", 2, 200)
            .say("maud", 0, "The gate code changes on Monday. Hollis has the new one, so please ask him in person.")
            .say("hollis", 25, "I will not be shouting it across the beds this time.")
            .react("laughing", &["wren", "maud", "oluchi"]),
        topic("general", "", 0, 190)
            .say("anselm", 0, "Frost tonight! Cover your pots.")
            .react("snowflake", &["maud", "wren"])
            .say("wren", 14, "Thank you! Lemon tree is coming inside."),
        topic("seed-swap", "", 4, 90)
            .say("oluchi", 0, "The new beds, before anything has had a chance to eat them.\n\n[beds.png](/user_uploads/2/seed/beds.png)")
            .react("seedling", &["maud", "wren", "greta"]),
        topic("plot-questions", "What is eating my beans?", 3, 45)
            .say("greta", 0, "Neat round holes, only on the lower leaves.")
            .say("hollis", 31, "Slugs. Go out with a torch at ten and introduce yourself.")
            .react("snail", &["greta", "wren"]),
        topic("plot-questions", "When to prune the old pear", 0, 120)
            .unread()
            .say("oluchi", 0, "Is it too early? It still has two leaves, and I don't want to be rude."),
        topic("committee", "Shed roof", 1, 0)
            .say("maud", 0, "Two quotes in, and both are alarming."),
        direct(&["wren", "maud"], 1, 20)
            .say("maud", 0, "Could you water plot nine while Greta is away?")
            .say("wren", 9, "Happy to!"),
    ]
}
