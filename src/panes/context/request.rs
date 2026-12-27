//! The requests to the server that menu items send.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use canard_client::error::Error;
use canard_client::{Client, api, upload};
use ui::runtime::clipboard;

use crate::panes::chat::Place;
use crate::panes::chat::content::links;
use crate::panes::gallery::bitmap;
use crate::panes::relocation::Topic;
use crate::{directory, storage};

/// A request to the server.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Mark a single channel, topic or direct conversation as read.
    Read(Place),
    /// Mark all channel messages as read, leaving direct messages alone.
    ReadChannels,
    /// Mark a message and all later ones in its topic or direct conversation as
    /// unread.
    Unread {
        place: Place,
        id: i64,
    },
    Star {
        id: i64,
        is_starred: bool,
    },
    Delete(i64),
    /// Remove the link previews from a message, for everyone.
    Strip(i64),
    Pin {
        id: i64,
        is_pinned: bool,
    },
    /// Unsubscribe from a channel. `name` is shown in the dialog.
    Leave {
        id: i64,
        name: String,
        is_private: bool,
    },
    /// Rename a thread or a post.
    Rename {
        place: Place,
        name: String,
        is_post: bool,
    },
    CopyPicture(upload::Path),
    SavePicture(upload::Path),
}

/// Why a request failed.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Failure {
    #[error(transparent)]
    Server(#[from] Error),
    #[error("the picture could not be read: {0}")]
    Decode(#[from] bitmap::Error),
    #[error("the file could not be written: {0}")]
    Write(String),
    #[error("there is nothing left to change")]
    Gone,
}

impl Failure {
    /// The error message to show to the user.
    pub fn reason(&self) -> String {
        match self {
            Self::Server(Error::Api { msg, .. }) => msg.clone(),
            Self::Server(_) => "Check your connection.".into(),
            Self::Decode(_) => "Couldn't read the image.".into(),
            Self::Write(reason) => reason.clone(),
            Self::Gone => "There are no messages left.".into(),
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Write(error.to_string())
    }
}

impl Request {
    /// The title of the dialog that reports a failure.
    pub fn failure(&self) -> &'static str {
        match self {
            Self::Read(_) | Self::ReadChannels => "Couldn't mark as read",
            Self::Unread { .. } => "Couldn't mark as unread",
            Self::Star {
                is_starred: true, ..
            } => "Couldn't star message",
            Self::Star { .. } => "Couldn't unstar message",
            Self::Delete(_) => "Couldn't delete message",
            Self::Strip(_) => "Couldn't remove embeds",
            Self::Pin {
                is_pinned: true, ..
            } => "Couldn't pin channel",
            Self::Pin { .. } => "Couldn't unpin channel",
            Self::Leave { .. } => "Couldn't leave channel",
            Self::Rename { is_post: true, .. } => "Couldn't rename post",
            Self::Rename { .. } => "Couldn't rename thread",
            Self::CopyPicture(_) => "Couldn't copy image",
            Self::SavePicture(_) => "Couldn't save image",
        }
    }

    /// Send the request. Returns the picture if the request copies one.
    pub async fn perform(self, client: Client) -> Result<Option<clipboard::Image>, Failure> {
        let client = &client;
        match self {
            Self::ReadChannels => api::flag::read_channels(client).await?,
            Self::Read(Place::Direct(people)) => api::flag::read_direct(client, &people).await?,
            Self::Read(Place::Channel(id)) => api::flag::read(client, Some(id), None).await?,
            Self::Read(Place::Topic(Topic { stream_id, name })) => {
                api::flag::read(client, Some(stream_id), Some(name.as_str())).await?;
            }
            Self::Unread { place, id } => match place {
                Place::Direct(people) => {
                    api::flag::unread_direct_from(client, &people, id).await?;
                }
                Place::Topic(Topic { stream_id, name }) => {
                    api::flag::unread_from(client, stream_id, name.as_str(), id).await?;
                }
                Place::Channel(_) => return Err(Failure::Gone),
            },
            Self::Star { id, is_starred } => api::flag::star(client, id, is_starred).await?,
            Self::Delete(id) => api::message::delete(client, id).await?,
            Self::Strip(id) => {
                // The message can have been edited on another device, so load
                // it first.
                let found = api::message::by_ids(client, &[id]).await?;
                let message = found.into_iter().find(|it| it.id == id);
                let content = message.ok_or(Failure::Gone)?.content;
                let stripped = links::refuse(&content, client.base_url());
                if stripped != content {
                    api::message::edit(client, id, &stripped).await?;
                }
            }
            Self::Pin { id, is_pinned } => api::stream::pin(client, id, is_pinned).await?,
            Self::Leave { id, .. } => api::stream::leave(client, id).await?,
            Self::Rename { place, name, .. } => {
                let topic = place.as_topic().ok_or(Failure::Gone)?;
                let (id, topic) = (topic.stream_id, topic.name.as_str());
                let newest = api::message::newest_of_topic(client, id, topic).await?;
                let newest = newest.ok_or(Failure::Gone)?;
                api::message::rename_topic(client, newest.id, &name).await?;
            }
            Self::CopyPicture(path) => {
                let bytes = api::upload::original(client, &path).await?;
                return Ok(Some(bitmap::copy(bytes).await?));
            }
            Self::SavePicture(path) => {
                let bytes = api::upload::original(client, &path).await?;
                save(directory::downloads(), path.name(), &bytes)?;
            }
        }
        Ok(None)
    }
}

/// Write a file to a folder. If the name exists already, a number is added to
/// it.
fn save(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    const MAX: usize = 1000;

    // The name is from the server, so it must not lead out of the folder.
    let name = storage::file_name(name);
    let name = match name.trim_start_matches('.') {
        "" => "image",
        name => name,
    };
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) => (stem, format!(".{extension}")),
        None => (name, String::new()),
    };
    std::fs::create_dir_all(folder)?;
    for number in 0..MAX {
        let name = match number {
            0 => format!("{stem}{extension}"),
            _ => format!("{stem} ({number}){extension}"),
        };
        let path = folder.join(name);
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(bytes)?;
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    /// A channel of the fake server.
    const GENERAL: i64 = 1;

    #[tokio::test]
    async fn a_request_succeeds_or_shows_the_reason_of_the_server() {
        let (_server, client) = fixture::server().await;
        let place = Place::topic(GENERAL, "boats");
        let id = api::message::send(&client, GENERAL, "boats", "ahoy").await;
        let id = id.unwrap();
        let perform = |request: Request| request.perform(client.clone());
        for request in [
            Request::Star {
                id,
                is_starred: true,
            },
            Request::Unread {
                place: place.clone(),
                id,
            },
            Request::Read(place.clone()),
            Request::ReadChannels,
            Request::Rename {
                place: place.clone(),
                name: "ships".into(),
                is_post: false,
            },
        ] {
            assert!(perform(request.clone()).await.is_ok(), "{request:?}");
        }
        let newest = |topic: &'static str| {
            let client = client.clone();
            async move {
                let newest = api::message::newest_of_topic(&client, GENERAL, topic).await;
                newest.unwrap()
            }
        };
        let moved = newest("ships").await.unwrap();
        assert_eq!(moved.id, id);
        assert!(moved.flags.iter().any(|flag| flag == "starred"));
        // The topic has no messages left under its old name.
        let again = Request::Rename {
            place,
            name: "vessels".into(),
            is_post: false,
        };
        assert!(matches!(perform(again).await, Err(Failure::Gone)));
        assert!(perform(Request::Delete(id)).await.is_ok());
        assert_ne!(newest("ships").await.map(|message| message.id), Some(id));
        let refused = perform(Request::Delete(id)).await.unwrap_err();
        assert!(
            matches!(&refused, Failure::Server(Error::Api { msg, .. }) if *msg == refused.reason())
        );
    }

    #[test]
    fn a_saved_file_replaces_none_and_stays_in_its_folder() {
        let folder = directory::downloads().join("saved");
        for (name, expected) in [
            ("cat.png", "cat.png"),
            ("cat.png", "cat (1).png"),
            ("../../cat.png", "_.._cat.png"),
            ("..", "image"),
        ] {
            let path = save(&folder, name, b"cat").unwrap();
            assert_eq!(path, folder.join(expected));
            assert_eq!(std::fs::read(path).unwrap(), b"cat");
        }
    }
}
