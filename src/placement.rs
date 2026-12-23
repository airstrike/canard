//! Where the window was last, to open it there again at the next start.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use ui::runtime::Task;
use ui::runtime::window::{self, Id, Mode, Opened, Placement};

use crate::storage;

const VERSION: u32 = 1;

/// What happens to the window.
#[derive(Debug, Clone)]
pub enum Message {
    /// It is there.
    Opened(Opened),
    /// It was moved or got another size, and is still now.
    Settled,
    /// Where it is, unless it is out of view.
    Found(Option<Placement>),
    /// Someone wants to close it.
    Closing(Id),
    /// Where it is just before it closes.
    Left(Id, Option<Placement>),
}

/// Where the window is, and where it was when it last had a size of its own.
#[derive(Debug, Default)]
pub struct State {
    /// While the window fills the screen, all but the mode is from before.
    last: Option<Placement>,
}

/// Named fields that may all be missing, so that older and newer versions
/// read each other's files.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    version: u32,
    position: Option<(f32, f32)>,
    size: (f32, f32),
    scale: f32,
    is_maximized: bool,
    is_full_screen: bool,
}

impl State {
    /// What was saved. Without a file, or with a damaged one, it is nothing.
    pub fn load() -> Self {
        let path = path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let file: File = serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!("{} can not be read: {error}", path.display());
            File::default()
        });
        let last = Placement {
            position: file.position,
            size: file.size,
            scale: file.scale,
            mode: match (file.is_full_screen, file.is_maximized) {
                (true, _) => Mode::FullScreen,
                (false, true) => Mode::Maximized,
                (false, false) => Mode::Normal,
            },
        };
        Self {
            last: Some(last).filter(Placement::is_sound),
        }
    }

    /// Where the window is to open, if that is known.
    pub fn last(&self) -> Option<Placement> {
        self.last
    }

    /// React to what happens to the window.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Opened(opened) => window::arrange(opened, self.last),
            Message::Settled => window::placement().map(Message::Found),
            Message::Found(found) => {
                if !self.take(found) {
                    return Task::none();
                }
                let last = self.last;
                let saved = async move { tokio::task::spawn_blocking(move || save(last)).await };
                Task::future(saved).discard()
            }
            Message::Closing(id) => window::placement().map(move |it| Message::Left(id, it)),
            Message::Left(id, found) => {
                // The app ends with its window, and would not wait.
                if self.take(found) {
                    save(self.last);
                }
                window::close(id)
            }
        }
    }

    /// Take in where the window is. Returns whether that is news.
    fn take(&mut self, found: Option<Placement>) -> bool {
        let Some(found) = found else {
            return false;
        };
        let next = match self.last {
            Some(last) if found.mode != Mode::Normal => Placement {
                mode: found.mode,
                ..last
            },
            _ => found,
        };
        self.last.replace(next) != Some(next)
    }
}

/// Write it down. It is a small file.
fn save(last: Option<Placement>) {
    let Some(last) = last else {
        return;
    };
    let file = File {
        version: VERSION,
        position: last.position,
        size: last.size,
        scale: last.scale,
        is_maximized: last.mode == Mode::Maximized,
        is_full_screen: last.mode == Mode::FullScreen,
    };
    let written = serde_json::to_vec_pretty(&file)
        .map_err(Into::into)
        .and_then(|bytes| storage::write(&path(), &bytes));
    if let Err(error) = written {
        tracing::warn!("The place of the window was not saved: {error}");
    }
}

/// Tests run side by side, and each keeps a file of its own.
fn path() -> PathBuf {
    let folder = crate::directory::config();
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join("window.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Placement = Placement {
        position: Some((-900.0, 40.5)),
        size: (1100.0, 700.0),
        scale: 2.0,
        mode: Mode::Normal,
    };

    /// Close the window, and start again with what that saved.
    fn reopened(state: &mut State, found: Option<Placement>) -> State {
        let _ = state.update(Message::Left(Id::unique(), found));
        State::load()
    }

    #[test]
    fn a_window_is_found_where_it_was_closed() {
        let mut state = State::load();
        assert_eq!(state.last(), None);
        assert_eq!(reopened(&mut state, Some(WINDOW)).last(), Some(WINDOW));
        let wayland = Placement {
            position: None,
            ..WINDOW
        };
        assert_eq!(reopened(&mut state, Some(wayland)).last(), Some(wayland));
    }

    #[test]
    fn a_window_that_filled_the_screen_keeps_its_own_size() {
        for mode in [Mode::Maximized, Mode::FullScreen] {
            let mut state = State { last: Some(WINDOW) };
            let filled = Placement {
                position: Some((0.0, 0.0)),
                size: (1728.0, 1117.0),
                mode,
                ..WINDOW
            };
            let mut state = reopened(&mut state, Some(filled));
            assert_eq!(state.last(), Some(Placement { mode, ..WINDOW }));
            assert_eq!(reopened(&mut state, Some(WINDOW)).last(), Some(WINDOW));
        }
    }

    #[test]
    fn a_window_out_of_view_changes_nothing() {
        let mut state = State { last: Some(WINDOW) };
        save(state.last);
        assert_eq!(reopened(&mut state, None).last(), Some(WINDOW));
    }

    #[test]
    fn a_damaged_file_is_as_if_there_were_none() {
        let path = path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        for text in [
            "",
            "{",
            "[]",
            "{}",
            r#"{"size": "large"}"#,
            r#"{"size": [0, 0], "scale": 1}"#,
            r#"{"size": [1e30, 700], "scale": 1}"#,
            r#"{"size": [1100, 700], "scale": 1, "position": [-32000, -32000]}"#,
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(State::load().last(), None, "{text}");
        }
    }

    #[tokio::test]
    async fn a_move_is_saved_only_where_it_is_news() {
        let mut state = State::default();
        assert!(state.take(Some(WINDOW)));
        assert!(!state.take(Some(WINDOW)));
        assert!(!state.take(None));
    }
}
