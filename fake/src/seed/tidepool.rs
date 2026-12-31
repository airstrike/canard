//! Tidepool Workshop.

use super::outline;
use super::talk::{Talk, direct, topic};
use crate::organization::Linkifier;
use crate::organization::channel::{Channel, Folder, Topics};
use crate::organization::person::{Person, Presence, Role};

const DOMAIN: &str = "tidepool.test";

pub fn people() -> Vec<Person> {
    use Presence::{Active, Away, Idle, Unseen};
    use Role::{Admin, Bot, Deactivated, Guest, Member, Moderator, Owner};
    [
        (8, "Wren Halloway", Owner, Active, true),
        (9, "Ines Corvalho", Admin, Active, true),
        (10, "Tomasz Brzeg", Moderator, Active, true),
        (11, "Odalys Fennimore", Member, Active, true),
        (12, "Bram Okonjo-Vance", Member, Idle, true),
        (13, "Priya Sundaresh", Member, Active, true),
        (14, "Juniper Achterberg", Member, Active, false),
        (15, "Lucho Marivales", Member, Idle, true),
        (16, "Sunniva Rask", Member, Active, false),
        (17, "Dov Lindqvist", Member, Unseen, true),
        (18, "Mirembe Atuhaire", Member, Active, true),
        (
            19,
            "Kasimir Oyelaran-Featherstonehaugh",
            Member,
            Idle,
            false,
        ),
        (20, "Noa Tamsin", Member, Active, true),
        (21, "Ezekiel Prout", Member, Unseen, false),
        (22, "Yuki Hanamori", Member, Idle, true),
        (23, "Farrah Delacroix-Nwosu", Member, Active, true),
        (24, "Gideon Sprake", Member, Unseen, true),
        (25, "Leocadia Mbeki-Strand", Member, Away, false),
        (26, "Rafferty Quill", Member, Unseen, true),
        (27, "Zofia", Member, Active, false),
        (28, "Hamish Tolliver", Member, Away, true),
        (29, "Anneliese van der Hoogenband", Guest, Unseen, false),
        (30, "Teodor Iliescu", Member, Unseen, true),
        (31, "明里 Sakamoto", Member, Idle, true),
        (32, "Perpetua Glass", Guest, Active, true),
        (33, "Corwin Ashdown", Deactivated, Unseen, false),
        (40, "Gauge Bot", Bot, Unseen, true),
        (41, "Release Bot", Bot, Unseen, true),
        (42, "GitHub", Bot, Unseen, true),
    ]
    .into_iter()
    .map(|(id, name, role, presence, picture)| {
        outline::person(id, name, DOMAIN, role, presence, picture)
    })
    .collect()
}

const WORKSHOP: i64 = 1;
const ON_THE_WATER: i64 = 2;
const FRONT_DESK: i64 = 3;

/// The folders. Their order differs from the order of their ids.
pub fn folders() -> Vec<Folder> {
    [
        (WORKSHOP, "Workshop", 1),
        (ON_THE_WATER, "Out on the water", 2),
        (FRONT_DESK, "Front desk", 0),
    ]
    .into_iter()
    .map(|(id, name, order)| Folder { id, name, order })
    .collect()
}

/// The linkifiers. An issue without a repository is one of the firmware.
pub fn linkifiers() -> Vec<Linkifier> {
    [
        (
            r"(?P<repository>gauge-firmware|forecast|kiosk)#(?P<id>\d+)",
            "https://github.com/tidepool-workshop/{repository}/issues/{id}",
        ),
        (
            r"#(?P<id>\d+)",
            "https://github.com/tidepool-workshop/gauge-firmware/issues/{id}",
        ),
    ]
    .into_iter()
    .zip(1..)
    .map(|((pattern, template), id)| Linkifier {
        id,
        pattern: pattern.to_owned(),
        template: template.to_owned(),
    })
    .collect()
}

pub fn channels() -> Vec<Channel> {
    let mut channels = vec![
        outline::channel(
            1,
            "announcements",
            "#f4a261",
            "News for everyone. Replies go in #general.",
        ),
        outline::channel(2, "general", "#76ce90", "Whatever doesn't fit elsewhere."),
        outline::channel(
            3,
            "design",
            "#c2726a",
            "Charts, enclosures and the words on both.",
        ),
        outline::channel(
            4,
            "engineering",
            "#4f8de4",
            "Services, the forecast and the website.",
        ),
        outline::channel(
            5,
            "firmware",
            "#e4523d",
            "Everything that runs on the gauge itself.",
        ),
        outline::channel(
            6,
            "help",
            "#fae589",
            "Ask anything. One question per topic.",
        ),
        outline::channel(
            7,
            "proposals",
            "#95a5fd",
            "Bigger changes, written down before they happen.",
        ),
        outline::channel(
            8,
            "showcase",
            "#e79ab5",
            "Gauges in the wild. Pictures, please.",
        ),
        outline::channel(
            9,
            "reading-group",
            "#bfd56f",
            "One paper every other Thursday.",
        ),
        outline::channel(10, "releases", "#53a063", "What shipped, and when."),
        outline::channel(
            11,
            "buoy-log",
            "#9987e1",
            "Every reading worth a sentence, since spring.",
        ),
        outline::channel(12, "random", "#a6c7e5", "Birds, bread and bicycles."),
        outline::channel(13, "field-trips", "#f5ce6e", ""),
        outline::channel(
            14,
            "northern-harbours-installation-and-maintenance-crew",
            "#b0a5fd",
            "Planning for the winter installation round: who drives, who climbs, which harbour \
             master wants which form, and what to do when the ferry doesn't run.",
        ),
        outline::channel(15, "leads", "#c8bebf", "Budgets and hiring."),
        outline::channel(
            16,
            "build-status",
            "#94c849",
            "Machines talking to machines.",
        ),
        outline::channel(17, "coffee-orders", "#ee7e4a", "Closes at ten sharp."),
        outline::channel(
            18,
            "rules",
            "#8a8f98",
            "How we treat each other, and the lathe.",
        ),
        outline::channel(
            19,
            "brass-gauges",
            "#a47462",
            "The first generation. Closed for good.",
        ),
        outline::channel(
            20,
            "projects",
            "#e0a458",
            "What people made on their own time. Pictures first.",
        ),
        outline::channel(
            21,
            "repositories",
            "#6f7bd9",
            "What happens to our code, from GitHub.",
        ),
    ];
    for channel in &mut channels {
        channel.folder = match channel.name {
            "announcements" | "rules" => Some(FRONT_DESK),
            "design" | "engineering" | "firmware" | "releases" | "build-status" | "proposals"
            | "repositories" => Some(WORKSHOP),
            "showcase"
            | "buoy-log"
            | "field-trips"
            | "projects"
            | "northern-harbours-installation-and-maintenance-crew" => Some(ON_THE_WATER),
            _ => None,
        };
        match channel.name {
            "help" | "proposals" | "projects" => channel.topics = Topics::Named,
            "coffee-orders" => {
                channel.topics = Topics::Unnamed;
                channel.muted = true;
            }
            "announcements" => channel.restricted = true,
            "brass-gauges" => channel.archived = true,
            "build-status" => channel.muted = true,
            "general" => channel.pinned = true,
            "leads" => channel.members = Some(vec![8, 9, 12, 13, 18]),
            _ => {}
        }
    }
    channels
}

pub fn talks() -> Vec<Talk> {
    let mut talks = vec![
        topic("announcements", "Autumn install round", 6, 200)
            .say("ines", 0, "@**all** The autumn round is on. We are installing **nine** gauges between the 4th and the 19th.\n\nWhat we need from you:\n\n1. Tell #**northern-harbours-installation-and-maintenance-crew** which days you can travel\n2. Check that your harness is in date\n3. Send me your dietary requirements, *including* the unusual ones")
            .react("tada", &["wren", "tomasz", "odalys", "priya", "juniper", "noa", "farrah"])
            .react("sailboat", &["lucho", "mirembe"]),
        topic("announcements", "Office closed Friday", 1, 300)
            .say("ines", 0, "The building has no water on Friday, so please work from elsewhere. The parcel shelf will be emptied on Thursday evening.")
            .react("+1", &["bram", "sunniva", "zofia", "wren"])
            .react("ocean", &["juniper"]),
        topic("rules", "", 1, 90_000)
            .say("ines", 0, "Three rules:\n\n1. Be kind\n2. Answer the question that was asked\n3. Nobody uses the lathe alone"),
        topic("brass-gauges", "The last one", 1, 200_000)
            .say("tomasz", 0, "The last brass gauge came home today. It goes in the glass case by the door.")
            .react("tada", &["wren", "ines"]),
        topic("general", "", 3, 400)
            .say("juniper", 0, "Morning all :wave:")
            .say("sunniva", 2, "Morning! Is the big meeting room free at eleven?")
            .say("juniper", 1, "It is now. I moved the pottery people.")
            .react("joy", &["sunniva", "wren", "noa"])
            .say("noa", 41, "The pottery people are in the corridor and they are *not* happy")
            .say("noa", 0, "One of them is glazing.")
            .react("fire", &["wren", "lucho", "farrah", "tomasz"])
            .react("scream", &["juniper"]),
        topic("general", "", 1, 130)
            .say("wren", 0, "Whoever left the soldering iron on last night: it's off now, and we should talk about a timer plug.")
            .say("tomasz", 4, "That was me, sorry. I was sure I had switched it off.")
            .say("tomasz", 1, "Ordering a timer plug right now.")
            .react("pray", &["wren", "ines"])
            .reply(3, "ines", 12, "There are two in the drawer under the kettle. Please label one!")
            .react("+1", &["wren", "tomasz"]),
        topic("general", "", 0, 95)
            .say("mirembe", 0, "Has anyone seen the good tape measure? The yellow one, eight metres.")
            .say("lucho", 3, "The good one or the one that lies?")
            .say("mirembe", 1, "The good one. The one that lies is on my desk, lying.")
            .react("laughing", &["wren", "lucho", "priya", "odalys", "noa"])
            .unread()
            .say("lucho", 22, "Found it in the van, under a sandwich")
            .say("lucho", 0, "The sandwich did not make it.")
            .say("farrah", 9, "@**Wren Halloway** the chandlery called back. They can hold the brackets through Monday, but they want a yes or no **today**.")
            .react("eyes", &["ines"]),
        topic("design", "Chart colours", 4, 260)
            .say("odalys", 0, "First pass at the new tide chart. Low water in sand, high water in deep blue, and the present moment as a single bright line.\n\n[chart-draft.png](/user_uploads/2/seed/chart-draft.png)")
            .react("heart_eyes", &["wren", "ines", "noa", "farrah"])
            .react("+1", &["bram", "priya"])
            .say("bram", 16, "Lovely. My only worry is contrast: grey labels on sand come out at **3.1:1**, and we want at least 4.5:1.")
            .reply(1, "odalys", 5, "Good catch. If I darken the labels to `#4a4338` we get 7.2:1, and the sand can stay.")
            .react("sparkles", &["bram", "wren"])
            .say("wren", 30, "Can we see it in the dark theme before we decide? The blue may sink into the background.")
            .say("odalys", 3, "Yes! Two versions tomorrow.")
            .edited(),
        topic("design", "Chart colours", 1, 220)
            .say("odalys", 0, "As promised, both of them side by side. The dark one lifts the blue by two steps.\n\n[swatches.png](/user_uploads/2/seed/swatches.png) [harbour.png](/user_uploads/2/seed/harbour.png)")
            .say("yuki", 24, "The dark one is my favourite chart we have ever made.")
            .react("heart", &["odalys", "wren"])
            .unread()
            .say("bram", 48, "Both pass, and @*proofreaders* have no notes. Ship it? Then I tell #**announcements**, and @_**Noa Tamsin** can go on with #**design>Enclosure lettering**.")
            .react("rocket", &["odalys", "yuki", "noa"]),
        topic("design", "Enclosure lettering", 2, 100)
            .say("noa", 0, "Should the lid say OPEN HERE or just have an arrow?")
            .say("hamish", 11, "An arrow. Someone always reads OPEN HERE as an invitation.")
            .react("100", &["noa", "tomasz", "wren"]),
        topic("engineering", "Forecast API", 5, 150)
            .say("priya", 0, "The forecast endpoint now takes a harbour and a window:\n\n```http\nGET /v2/forecast?harbour=sunder-point&hours=36\nAccept: application/json\n```\n\nand answers with one entry for each turn of the tide:\n\n```json\n{\n  \"harbour\": \"sunder-point\",\n  \"turns\": [\n    { \"at\": \"2026-12-21T04:12:00Z\", \"kind\": \"high\", \"height_m\": 4.31 },\n    { \"at\": \"2026-12-21T10:27:00Z\", \"kind\": \"low\", \"height_m\": 0.88 }\n  ]\n}\n```")
            .react("rocket", &["wren", "bram", "zofia"])
            .say("zofia", 14, "Is `height_m` above chart datum or mean sea level?")
            .reply(1, "priya", 4, "Chart datum. I'll say so in the docs, because you are the third person to ask.")
            .say("teodor", 52, "Here is how I am reading it in the kiosk, in case it helps:\n\n```rust\n#[derive(Debug, Deserialize)]\nstruct Turn {\n    at: Timestamp,\n    kind: Kind,\n    height_m: f32,\n}\n\nasync fn next_high(harbour: &str) -> Result<Option<Turn>, Error> {\n    let forecast: Forecast = client()\n        .get(format!(\"{BASE}/v2/forecast\"))\n        .query(&[(\"harbour\", harbour), (\"hours\", \"36\")])\n        .send()\n        .await?\n        .json()\n        .await?;\n\n    // The first turn can be the one that has just passed.\n    Ok(forecast.turns.into_iter().find(|turn| turn.kind == Kind::High && turn.at > now()))\n}\n```")
            .react("+1", &["priya", "zofia"])
            .starred(),
        topic("engineering", "Forecast API", 0, 210)
            .say("priya", 0, "Caching is on for all harbours. p95 went from `840 ms` to `62 ms`.")
            .react("zap", &["wren", "zofia", "tomasz", "bram"])
            .unread()
            .say("zofia", 35, "I see old answers for about a minute after each new gauge reading, as in forecast#112 and kiosk#17. Expected?")
            .say("priya", 6, "Expected, but not nice. @**Wren Halloway** are you fine with a minute, or should readings clear the cache?"),
        topic("engineering", "✔ Flaky harbour test", 3, 90)
            .say("sunniva", 0, "`harbour_opens_at_dawn` fails about one time in twenty on the build machine.")
            .say("sunniva", 18, "Found it. The test asks for sunrise in local time, and the build machine lives in UTC:\n\n```diff\n-let dawn = sunrise(harbour, today());\n+let dawn = sunrise(harbour, today_in(harbour.zone()));\n```")
            .react("bug", &["priya", "wren"])
            .react("clap", &["priya", "zofia", "teodor"]),
        topic("engineering", "Database upgrade", 2, 340)
            .say("mirembe", 0, "Plan for Tuesday night:\n\n- 21:00 stop the importers\n- 21:10 take a snapshot\n- 21:30 upgrade the replica, then the primary\n  - if the replica takes longer than 40 minutes, we stop and roll back\n- 22:30 importers back on\n\nI need one more pair of eyes. Any takers?")
            .react("raised_hands", &["wren"])
            .say("wren", 7, "I'm in.")
            .say("mirembe", 1, "You are the best. Snacks are on me."),
        topic("firmware", "sleep current", 2, 420)
            .say("tomasz", 0, "The gauge draws 38 µA asleep. The budget says 15.")
            .say("明里", 9, "Is the level shifter still powered? On the last board it leaked through the pull-ups.")
            .say("tomasz", 26, "It is. Cutting it:\n\n```c\nvoid enter_sleep(void) {\n    gpio_put(PIN_SHIFTER_EN, 0);   /* the pull-ups leak otherwise */\n    rtc_arm(next_reading());\n    __wfi();\n}\n```\n\n**17 µA.** So close.")
            .react("fire", &["明里", "wren", "gideon"])
            .reply(1, "明里", 3, "Now the RTC trim register. There are 3 µA hiding in there, I promise."),
        topic("firmware", "sleep current", 0, 160)
            .unread()
            .say("tomasz", 0, "`13.8 µA` :tada: you were right about the trim register")
            .react("tada", &["明里", "ines", "mirembe", "gideon"])
            .react("tide", &["明里"])
            .say("明里", 2, "I am always right about the trim register."),
        topic("firmware", "Radio range", 5, 40)
            .say("gideon", 0, "Range test from the lighthouse: solid to 6.2 km, patchy to 9, and then a hill.")
            .say("dov", 33, "Have we thought about removing the hill?")
            .react("joy", &["gideon", "tomasz", "wren", "明里", "lucho", "ines", "bram", "noa", "yuki", "farrah", "zofia"]),
        topic("help", "Gauge reads 4 cm high after the battery swap, only at spring tide", 1, 500)
            .say("perpetua", 0, "Hello! Our gauge at the slipway has read about 4 cm high since we changed the battery, but **only** around spring tides. Neaps look fine. Is that something we broke?\n\n[gauge-readings.csv](/user_uploads/2/seed/gauge-readings.csv)")
            .say("tomasz", 21, "You didn't break it. When the lid goes back on, the pressure vent can end up pinched, and that shows most when the water is high. Could you check whether the little white disc sits flat?")
            .say("perpetua", 65, "It does not sit flat! It is folded over like a taco.")
            .react("open_mouth", &["tomasz"])
            .react("pizza", &["noa", "wren"])
            .unread()
            .say("tomasz", 4, "That's it, then. I'll post you a new vent, and in the meantime you can smooth it by hand."),
        topic("help", "How do I export a year of readings?", 3, 60)
            .say("anneliese", 0, "I need all of last year for a school project. Is there a button?")
            .say("priya", 12, "No button yet, but this works:\n\n`curl -o year.csv \"https://tides.example/export?harbour=mill-quay&year=2025\"`")
            .react("heart", &["anneliese"]),
        topic("help", "Kiosk shows a white screen", 9, 0)
            .say("rafferty", 0, "After a power cut the kiosk starts to a white page. Turning it off and on brings it back.")
            .say("teodor", 180, "It starts faster than the network does. That is kiosk#17, and the fix is in tonight's build."),
        topic("proposals", "Solar lid for the mark 3", 7, 300)
            .say("明里", 0, "## Why\nBatteries are the reason for two of every three visits.\n\n## What\nA 1 W panel laminated into the lid, and a smaller cell under it.\n\n## Cost\n| Part | Now | Then |\n|---|---|---|\n| Battery | €14 | €6 |\n| Panel | – | €9 |\n| Visits per year | 2 | 0 or 1 |\n\n## Open questions\n- Gulls\n- What do we do north of 60°?")
            .react("sunny", &["wren", "tomasz", "ines", "yuki"])
            .react("eyes", &["mirembe"])
            .say("leocadia", 240, "On gulls: we tried a wire on the old buoys, and they treated it as a perch with a safety rail.")
            .react("laughing", &["明里", "wren", "ines"])
            .say("ines", 60, "I like this a lot. Can we have a prototype on the pontoon before the frost?"),
        topic("proposals", "Retire the text message alerts", 4, 20)
            .say("mirembe", 0, "Eleven people still use them, and they cost more than the server. I propose we call all eleven.")
            .react("+1", &["ines", "bram"])
            .say("hamish", 95, "One of the eleven is my mother. Good luck."),
        topic("showcase", "", 5, 260)
            .say("lucho", 0, "Buoy 7 at dawn. Worth the alarm clock.\n\n[buoy-at-dawn.png](/user_uploads/2/seed/buoy-at-dawn.png)")
            .react("heart_eyes", &["wren", "odalys", "ines", "yuki", "noa", "juniper"])
            .react("ocean", &["wren", "gideon"])
            .react("lantern", &["ines"])
            .say("juniper", 15, "New wallpaper, thank you"),
        topic("showcase", "", 0, 330)
            .unread()
            .say("yuki", 0, "The whole bay from the ridge. If you squint, there are three gauges in this.\n\n[panorama.png](/user_uploads/2/seed/panorama.png)")
            .react("open_mouth", &["lucho", "farrah"])
            .say("lucho", 4, "The [ladder](/user_uploads/2/seed/ladder.png) at the end of the pier is worth it too.")
            .say("yuki", 3, "[harbour.png](/user_uploads/2/seed/harbour.png)\n[beds.png](/user_uploads/2/seed/beds.png)\n[chart-draft.png](/user_uploads/2/seed/chart-draft.png)")
            .say("farrah", 2, "[dot.png](/user_uploads/2/seed/dot.png)")
            .say("farrah", 1, "These two did not make it over the harbour wifi:\n[torn.png](/user_uploads/2/seed/torn.png) [gone.png](/user_uploads/2/seed/gone.png)"),
        topic("projects", "Slipway camera, mark two", 2, 90)
            .say("lucho", 0, "It survived the storm this time.\n\n[launch.png](/user_uploads/2/seed/launch.png)")
            .react("tada", &["wren", "ines", "noa", "odalys", "farrah"])
            .react("ocean", &["yuki"])
            .say("ines", 30, "Is that the same box?")
            .say("lucho", 4, "Same box, new gasket."),
        topic("projects", "A clock that shows the tide instead of the time", 5, 40)
            .say("kasimir", 0, "One hand, no numbers. Files are here: https://example.com/tide-clock")
            .react("heart_eyes", &["wren", "leocadia"])
            .say("wren", 12, "I want one for the kitchen."),
        topic("projects", "Bay in four seasons", 9, 10)
            .say("yuki", 0, "A year from the same spot on the ridge.\n\n[harbour.png](/user_uploads/2/seed/harbour.png) [beds.png](/user_uploads/2/seed/beds.png) [chart-draft.png](/user_uploads/2/seed/chart-draft.png) [panorama.png](/user_uploads/2/seed/panorama.png) [buoy-at-dawn.png](/user_uploads/2/seed/buoy-at-dawn.png) [ladder.png](/user_uploads/2/seed/ladder.png)")
            .react("open_mouth", &["lucho", "farrah", "juniper"]),
        topic("projects", "Sweeping chart display", 12, 300)
            .say("odalys", 0, "The needle moves now!\n\n[sweep.gif](/user_uploads/2/seed/sweep.gif) [swatches.png](/user_uploads/2/seed/swatches.png)")
            .react("sailboat", &["tomasz"])
            .say("tomasz", 9, "Lovely. How warm does it get?"),
        topic("projects", "Buoy drop, filmed from the kayak", 15, 0)
            .say("farrah", 0, "https://video.example/watch/buoy-at-dawn.png"),
        topic("projects", "Three gauges and a gull", 22, 0)
            .say("noa", 0, "[launch.png](/user_uploads/2/seed/launch.png) [harbour.png](/user_uploads/2/seed/harbour.png) [beds.png](/user_uploads/2/seed/beds.png)"),
        topic("projects", "Would anyone use a paper version?", 48, 0)
            .say("leocadia", 0, "I have been folding a pocket tide table for my mother. It fits in a wallet, survives rain for about an hour, and has never needed an update. If five of you want one I will print a sheet.")
            .react("+1", &["wren", "kasimir", "hamish"])
            .say("hamish", 60, "Two, please."),
        topic("reading-group", "Next paper", 2, 700)
            .say("kasimir", 0, "Thursday's reading: [The Harbour Almanac](https://example.com/harbour-almanac). It is long, but the appendix is a joy.")
            .react("books", &["wren", "leocadia", "yuki"])
            .say("leocadia", 50, "```spoiler The best line in the appendix\n\"The clerk notes that the tide was late, and declines to say by whose watch.\"\n```")
            .react("joy", &["kasimir"]),
        topic("releases", "", 8, 100)
            .say("release", 0, "**gauge-firmware 2.8.0** is out\n- Survives a power cut during an update\n- Reports its own temperature"),
        topic("releases", "", 1, 60)
            .say("release", 0, "**forecast 5.1.0** is out\n- Answers are cached for each harbour\n- `height_m` is documented as height above chart datum")
            .react("tada", &["priya", "zofia"])
            .unread()
            .say("release", 700, "**kiosk 3.0.2** is out\n- Waits for the network before it draws the first page"),
        topic("random", "bread", 1, 600)
            .say("hamish", 0, "The starter is alive. I have named it Kevin.")
            .react("tada", &["noa", "juniper"])
            .say("noa", 8, "Does Kevin take visitors?")
            .say("hamish", 2, "Kevin takes flour."),
        topic("random", "Supercalifragilistic-length-words-without-a-single-space", 2, 15)
            .say("dov", 0, "Testing how clients deal with this: Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft https://example.com/a/very/long/address/that/goes/on/and/on/and/on/without/any/spaces/and/then/runs/out/of/window?and=then&some=more")
            .react("thumbs_down", &["bram"]),
        topic("random", "lost and found", 0, 400)
            .unread()
            .say("juniper", 0, "One glove, left, optimistic pattern."),
        topic("northern-harbours-installation-and-maintenance-crew", "Who drives", 1, 260)
            .say("farrah", 0, "I can drive the 4th to the 9th.")
            .say("gideon", 7, "10th onwards for me. The van's heater works if you hit it.")
            .react("wrench", &["farrah"])
            .unread()
            .say("ines", 90, "@**all** the ferry company has changed the timetable *again*. Please check your crossing."),
        topic("leads", "Hiring", 1, 380)
            .say("ines", 0, "Two very good candidates for the field role. Can we talk on Wednesday?")
            .say("bram", 18, "Yes. I have notes on both.")
            .react("memo", &["ines"]),
        topic("coffee-orders", "", 0, 280)
            .unread()
            .say("sunniva", 0, "Flat white")
            .say("zofia", 1, "Same, oat")
            .say("lucho", 2, "Whatever is largest"),
        direct(&["wren", "ines"], 2, 200)
            .say("ines", 0, "Do you have ten minutes tomorrow? Nothing bad!")
            .say("wren", 6, "Of course. After lunch?")
            .say("ines", 1, "Perfect.")
            .react("+1", &["wren"]),
        direct(&["wren", "ines"], 0, 70)
            .unread()
            .say("ines", 0, "Thank you for earlier. That helped a lot.")
            .say("ines", 1, "Also: I may have promised Farrah that you'd call the chandlery :sweat_smile:"),
        direct(&["wren", "tomasz"], 4, 80)
            .say("wren", 0, "Is the spare gauge calibrated?")
            .say("tomasz", 14, "As of this morning. It's on the shelf with the green sticker:\n\n```\nserial  TG-0419\noffset  -0.012 m\nchecked today\n```"),
        direct(&["wren", "odalys", "bram"], 1, 340)
            .say("odalys", 0, "Making this so we stop hijacking the design channel.")
            .say("bram", 3, "A wise move.")
            .unread()
            .say("odalys", 260, "New labels are in the shared folder. Tell me if the sevens look like ones."),
        direct(&["wren", "kasimir"], 11, 0)
            .say("kasimir", 0, "Would you like to lead the discussion next month?")
            .say("wren", 300, "I'd love to. Can I pick the paper?"),
        direct(&["wren"], 6, 30)
            .say("wren", 0, "- [ ] renew the domain\n- [ ] ask Hamish about Kevin\n- [x] timer plug"),
        direct(&["tomasz", "明里"], 3, 0)
            .say("tomasz", 0, "Are you sure about the trim register?")
            .say("明里", 1, "Yes."),
    ];
    talks.push(builds());
    talks.extend(repositories());
    talks.extend(buoy_log());
    talks
}

fn builds() -> Talk {
    (0..36).fold(topic("build-status", "main", 2, 0), |talk, build| {
        let result = if build % 11 == 7 {
            ":cross_mark: failed"
        } else {
            ":check: passed"
        };
        talk.say(
            "release",
            47,
            format!(
                "Build `{}` {result} in {} s",
                2_140 + build,
                96 + build * 7 % 31
            ),
        )
    })
}

/// Messages of the GitHub integration, in the words of Zulip's templates. The
/// titles are only in the text where a topic holds more than one pull request.
fn repositories() -> [Talk; 2] {
    const CLIENT: &str = "ZulipGitHubWebhook";
    const FIRMWARE: &str = "https://github.com/tidepool-workshop/gauge-firmware";

    let every = topic("repositories", "Everything", 0, 300)
        .client(CLIENT)
        .say("github", 0, format!("priyasun [pushed]({FIRMWARE}/compare/3f0c1ab72d9e...a41c09be77d2) 1 commit to branch main.\n\n* Wake the radio before the first reading ([a41c09be77d]({FIRMWARE}/commit/a41c09be77d2))"))
        .say("github", 12, format!("wrenhalloway [pushed]({FIRMWARE}/compare/a41c09be77d2...5be2f7710c3a) 4 commits to branch sleep. Commits by wrenhalloway (3) and tbrzeg (1).\n\n* Sleep between readings ([91d3e0c8a42]({FIRMWARE}/commit/91d3e0c8a42f))\n* Keep the clock running in `deep_sleep` ([c07ab15f9e3]({FIRMWARE}/commit/c07ab15f9e33))\n* Measure the current with the lid closed, as the light sensor wakes the board otherwise ([2d88f4e61b0]({FIRMWARE}/commit/2d88f4e61b0c))\n* Merge branch 'main' into sleep ([5be2f7710c3]({FIRMWARE}/commit/5be2f7710c3a))"))
        .say("github", 9, format!("wrenhalloway opened [PR #41 Sleep between readings]({FIRMWARE}/pull/41) from `tidepool-workshop:sleep` to `tidepool-workshop:main`:\n\n``` quote\nThe gauge now sleeps for **nine minutes out of ten**, which takes it from 11 mA to 0.4 mA on average.\n\n- The radio wakes first, as it needs 80 ms\n- The clock goes on in `deep_sleep`\n- A reading that is late is sent with the next one\n\nTested on the slipway for two days, in rain.\n\n### What is left\n\nThe light sensor still wakes the board when someone opens the lid. That is fine for now, since nobody does.\n\nCloses #38, and makes #29 easier.\n\n### How to try it\n\n1. Flash the board with `just flash sleep`\n2. Put it in a bucket\n```"))
        .say("github", 34, format!("odalysf [commented]({FIRMWARE}/pull/41#issuecomment-2209) on [PR #41 Sleep between readings]({FIRMWARE}/pull/41):\n\n``` quote\nThe numbers look great. Could we keep the *old* interval while the lid is open?\n```"))
        .say("github", 21, format!("wrenhalloway merged [PR #41 Sleep between readings]({FIRMWARE}/pull/41)."))
        .say("github", 0, format!("wrenhalloway closed [issue #38 The battery lasts only nine days]({FIRMWARE}/issues/38)."));
    let own = topic(
        "repositories",
        "gauge-firmware / PR #44 Send late readings in one packet",
        0,
        120,
    )
    .client(CLIENT)
    .say("github", 0, format!("luchomar opened [PR #44]({FIRMWARE}/pull/44) from `luchomar:packets` to `tidepool-workshop:main` (assigned to priyasun)."))
    .say("github", 6, format!("priyasun submitted [PR review]({FIRMWARE}/pull/44#pullrequestreview-77):\n\n``` quote\nOne question about the order, the rest is good.\n```"))
    .say("github", 15, format!("luchomar closed without merge [PR #44]({FIRMWARE}/pull/44)."))
    .say("github", 3, "luchomar created tag v2.3.0.")
    .say("github", 1, format!("luchomar published release [Quiet nights]({FIRMWARE}/releases/tag/v2.3.0) for tag v2.3.0."))
    .say("github", 2, format!(":check: Check [build]({FIRMWARE}/actions/runs/9) completed (success). ([5be2f7710c3]({FIRMWARE}/commit/5be2f7710c3a))"));
    [every, own]
}

/// Six weeks of readings, for paging through history.
fn buoy_log() -> [Talk; 2] {
    const NOTES: [(&str, &str); 9] = [
        (
            "lucho",
            "Swell from the west, about a metre. All gauges answering.",
        ),
        (
            "yuki",
            "Buoy 3 was quiet for ten minutes and then sent everything at once.",
        ),
        (
            "gideon",
            "Cleaned the mussels off number 5. They'll be back.",
        ),
        (
            "leocadia",
            "Highest water of the month. The slipway is a rumour.",
        ),
        (
            "dov",
            "An otter is using buoy 2 as a pillow, so ignore the tilt sensor.",
        ),
        (
            "明里",
            "Clock drift on number 6 is 0.4 s since the last sync.",
        ),
        ("mirembe", "Fog. I am reporting this from inside the fog."),
        ("teodor", "Nothing to report, which I am reporting."),
        (
            "farrah",
            "Rope replaced on 4, and the old one is in the van.",
        ),
    ];
    let readings = (0..360_usize).fold(topic("buoy-log", "", 42, 0), |talk, step| {
        if step % 3 == 0 {
            let (sender, words) = NOTES[(step / 3 + step / 27) % NOTES.len()];
            return talk.say(sender, 150, words);
        }
        let height = 2.6 + 1.7 * (step as f32 * 0.51).sin();
        talk.say(
            "gauge",
            180,
            format!(
                "Buoy {}: **{height:.2} m**, battery {} %",
                step % 7 + 1,
                99 - step % 40
            ),
        )
    });
    let storm = (0..24).fold(
        topic("buoy-log", "Storm of the 9th", 12, 0),
        |talk, hour| {
            let sender = if hour % 4 == 0 { "leocadia" } else { "gauge" };
            talk.say(
                sender,
                30,
                format!(
                    "Gusts of {} knots, water {:+} cm over forecast",
                    31 + hour % 13 * 2,
                    18 + hour * 2
                ),
            )
        },
    );
    [readings, storm]
}
