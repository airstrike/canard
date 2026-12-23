//! What is said on a timer.

/// Something said on the timer.
#[derive(Debug, Clone, Copy)]
pub struct Line {
    pub sender: &'static str,
    /// Empty for a direct message to whoever is signed in.
    pub channel: &'static str,
    pub topic: &'static str,
    pub words: &'static str,
}

/// What `chatter` sends, over and over. Lines whose sender or channel a
/// community doesn't have are skipped there.
pub const LINES: &[Line] = &[
    line(
        "ines",
        "general",
        "",
        "Kettle's on if anyone is in the building.",
    ),
    line(
        "tomasz",
        "firmware",
        "sleep current",
        "Down to 11 µA with the radio off :tada:",
    ),
    line(
        "tomasz",
        "firmware",
        "sleep current",
        "Correction, 11.4. I was holding the probe.",
    ),
    line(
        "odalys",
        "design",
        "Chart colours",
        "Trying the darker sand for the low band now.",
    ),
    line("bram", "", "", "Quick one: are you around this afternoon?"),
    line(
        "priya",
        "engineering",
        "Forecast API",
        "Cache hit rate is up to `94%` since the deploy.",
    ),
    line(
        "juniper",
        "general",
        "",
        "The courier is here and has *opinions* about our stairs.",
    ),
    line(
        "hollis",
        "general",
        "",
        "Hose is fixed. Please stop stepping on the hose.",
    ),
    line(
        "maud",
        "seed-swap",
        "",
        "I have far too much kale again. Bring bags.",
    ),
    line("anselm", "", "", "Did you take the shed key home?"),
];

const fn line(
    sender: &'static str,
    channel: &'static str,
    topic: &'static str,
    words: &'static str,
) -> Line {
    Line {
        sender,
        channel,
        topic,
        words,
    }
}
