//! Saves the position and size of the window, to restore them at the next
//! start.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use ui::runtime::Task;
use ui::runtime::window::{self, Id, Mode, Opened, Placement};

use crate::storage;

const VERSION: u32 = 1;

/// A message about the window.
#[derive(Debug, Clone)]
pub enum Message {
    /// The window was opened.
    Opened(Opened),
    /// The window was moved or resized, and the user has stopped.
    Moved,
    /// The current position and size. `None` if the window is not visible.
    Found(Option<Placement>),
    /// The user wants to close the window.
    Closing(Id),
    /// The position and size right before the window closes.
    Left(Id, Option<Placement>),
}

/// The saved position and size of the window.
#[derive(Debug, Default)]
pub struct State {
    /// While the window is maximized or full screen, this keeps the size and
    /// position from before, and only the mode changes.
    last: Option<Placement>,
}

/// The JSON format. Every field can be missing, so that older and newer
/// versions can read each other's files.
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
    /// Load the saved state. It is empty if the file is missing or damaged.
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

    /// The position and size to open the window with, if any are saved.
    pub fn last(&self) -> Option<Placement> {
        self.last
    }

    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Opened(opened) => window::arrange(opened, self.last),
            Message::Moved => window::placement().map(Message::Found),
            Message::Found(found) => {
                if !self.record(found) {
                    return Task::none();
                }
                let last = self.last;
                let saved = async move { tokio::task::spawn_blocking(move || save(last)).await };
                Task::future(saved).discard()
            }
            Message::Closing(id) => window::placement().map(move |it| Message::Left(id, it)),
            Message::Left(id, found) => {
                // Save on this thread: the app ends with its window, and
                // doesn't wait for other threads.
                if self.record(found) {
                    save(self.last);
                }
                window::close(id)
            }
        }
    }

    /// Record the position and size. Returns whether they changed.
    fn record(&mut self, found: Option<Placement>) -> bool {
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

/// Save the position and size. This blocks, because the file is small.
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

/// Tests run in parallel, so each thread uses its own file.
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

    /// Close the window, and load the state that this saved.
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
    async fn a_move_is_saved_only_if_the_position_changed() {
        let mut state = State::default();
        assert!(state.record(Some(WINDOW)));
        assert!(!state.record(Some(WINDOW)));
        assert!(!state.record(None));
    }
}
