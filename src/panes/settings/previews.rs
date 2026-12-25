//! The settings page for the previews of websites: whether to show them, and
//! clearing the cache on disk.

use ui::Widget;
use ui::component::{button, settings};
use ui::interaction::sensor;
use ui::runtime::Task;

use super::{Row, row};
use crate::appearance;
use crate::embeds::Cache;
use crate::panes::chat::time;

/// The messages about the preview cache.
#[derive(Debug, Clone)]
pub enum Message {
    /// The row of the cache scrolled into view, so measure its size.
    Shown,
    /// The cache takes up this many bytes.
    Measured(u64),
    /// Clear the cache.
    Clear,
    /// Clearing ended. `is_done` is `false` if it failed. The files that are
    /// left take up `size` bytes.
    Cleared { is_done: bool, size: u64 },
}

/// The progress of clearing the cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Idle,
    Clearing,
    Cleared,
    Failed,
}

/// The state of the row about the cache.
#[derive(Debug, Default)]
pub struct State {
    /// The size of the cache in bytes, if it is measured.
    size: Option<u64>,
    stage: Stage,
}

impl State {
    /// React to a message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        let cache = Cache::shared();
        match message {
            Message::Shown => {
                if self.stage != Stage::Clearing {
                    self.stage = Stage::Idle;
                }
                let size = async move { cache.size(time::now()).await };
                Task::perform(size, Message::Measured)
            }
            Message::Measured(size) => {
                self.size = Some(size);
                Task::none()
            }
            Message::Clear => {
                self.stage = Stage::Clearing;
                Task::future(async move {
                    let cleared = cache.clear().await;
                    if let Err(error) = &cleared {
                        tracing::warn!("The previews of websites were not deleted: {error}");
                    }
                    Message::Cleared {
                        is_done: cleared.is_ok(),
                        size: cache.size(time::now()).await,
                    }
                })
            }
            Message::Cleared { is_done, size } => {
                self.size = Some(size);
                self.stage = if is_done {
                    Stage::Cleared
                } else {
                    Stage::Failed
                };
                Task::none()
            }
        }
    }
}

/// The rows of the page.
pub(super) fn rows<'a>(
    looks: &appearance::State,
    state: &'a State,
) -> [Row<'a, super::Message>; 2] {
    let visits = row(
        "show website previews link embed picture privacy",
        settings::setting("Show Website Previews")
            .description(
                "Canard visits the sites that messages link to. \
                 Without it, only previews from your server are shown.",
            )
            .control(settings::switch(
                !looks.hides_previews,
                appearance::Message::Previews,
            )),
    );
    [
        visits.map(super::Message::Appearance),
        cache(state).map(super::Message::Previews),
    ]
}

/// The row that shows the size of the cache, with the button to clear it.
fn cache(state: &State) -> Row<'_, Message> {
    let words = match (state.stage, state.size) {
        (Stage::Failed, _) => "Couldn't clear the cache. Try again.".to_owned(),
        (_, None) => KEPT.to_owned(),
        (_, Some(size)) => format!("{KEPT} They take up {}.", bytes(size)),
    };
    let label = match state.stage {
        Stage::Idle | Stage::Failed => "Clear Cache",
        Stage::Clearing => "Clearing...",
        Stage::Cleared => "Cleared",
    };
    let is_ready = matches!(state.stage, Stage::Idle | Stage::Failed);
    let clear = button::small(label)
        .disabled(!is_ready)
        .on_press_maybe(is_ready.then_some(Message::Clear));
    let setting = settings::setting("Preview Cache")
        .description(words)
        .control(clear);
    row(
        "website preview cache clear storage disk space size privacy",
        sensor(ui::Element::from(setting))
            .on_show(|_| Message::Shown)
            .boxed(),
    )
}

const KEPT: &str = "Website previews are saved on this computer, so sites are visited less often.";

/// A number of bytes as text, in KB or MB.
fn bytes(size: u64) -> String {
    const KILOBYTE: u64 = 1000;
    const MEGABYTE: u64 = 1000 * KILOBYTE;

    match size {
        0 => "no space".to_owned(),
        1..MEGABYTE => format!("{} KB", size.div_ceil(KILOBYTE)),
        _ => format!("{}.{} MB", size / MEGABYTE, size % MEGABYTE / 100_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short() {
        for (size, words) in [
            (0, "no space"),
            (1, "1 KB"),
            (999_000, "999 KB"),
            (1_000_000, "1.0 MB"),
            (104_857_600, "104.8 MB"),
        ] {
            assert_eq!(bytes(size), words);
        }
    }
}
