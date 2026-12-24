//! The emoji names and images that are saved on disk for each server.

use std::path::PathBuf;

use canard_client::api::emoji::Names;
use canard_client::{Client, api};
use serde::{Deserialize, Serialize};
use ui::content::image;

use super::catalog::Standard;
use crate::{cache, directory, picture, storage};

/// The largest side of an image in memory, in pixels: twice the size that is
/// shown.
const LARGEST: u32 = 96;

/// The names and the address that they came from. The server uses a new address
/// when the names change.
#[derive(Debug, Serialize, Deserialize)]
struct File {
    url: String,
    names: Names,
}

/// The saved names for a server.
pub async fn names(server: String) -> Option<(String, Standard)> {
    let read = move || {
        let bytes = std::fs::read(names_path(&server)).ok()?;
        let file: File = serde_json::from_slice(&bytes)
            .inspect_err(|error| tracing::warn!("The kept names of emoji are damaged: {error}"))
            .ok()?;
        Some(prepare(file))
    };
    tokio::task::spawn_blocking(read).await.ok().flatten()
}

/// The names at `url`. They are only downloaded if the saved ones came from
/// another address.
pub async fn refresh(client: Client, url: String) -> Option<(String, Standard)> {
    let server = client.base_url().to_owned();
    if let Some(kept) = names(server.clone()).await.filter(|(from, _)| *from == url) {
        return Some(kept);
    }
    let names = api::emoji::names(&client, &url)
        .await
        .inspect_err(|error| tracing::warn!("The names of emoji did not load: {error}"))
        .ok()?;
    let file = File { url, names };
    let prepared = move || {
        let kept = serde_json::to_vec(&file)
            .map_err(std::io::Error::from)
            .and_then(|bytes| storage::write(&names_path(&server), &bytes));
        if let Err(error) = kept {
            tracing::warn!("The names of emoji were not kept: {error}");
        }
        prepare(file)
    };
    tokio::task::spawn_blocking(prepared).await.ok()
}

fn prepare(file: File) -> (String, Standard) {
    let standard = Standard::new(file.names, ui::component::emoji::can_draw);
    (file.url, standard)
}

/// The image at `url`, from disk or downloaded. A changed image has a new
/// address, so a saved one is always right.
pub async fn picture(client: &Client, url: &str) -> Option<image::Handle> {
    let path = folder(client.base_url()).join(cache::filename_for(url));
    let decode = |bytes: &[u8]| picture::decode_unpadded(bytes, LARGEST);
    if let Some(kept) = std::fs::read(&path).ok().and_then(|it| decode(&it).ok()) {
        return Some(kept);
    }
    let bytes = api::emoji::picture(client, url)
        .await
        .inspect_err(|error| tracing::debug!("An emoji did not load: {error}"))
        .ok()?;
    let picture = decode(&bytes)
        .inspect_err(|error| tracing::debug!("An emoji can't be read: {error}"))
        .ok()?;
    if let Err(error) = storage::write(&path, &bytes) {
        tracing::warn!("An emoji was not kept: {error}");
    }
    Some(picture)
}

/// Delete the emoji of a server that no account uses any more.
pub fn forget(server: &str) {
    match std::fs::remove_dir_all(folder(server)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!("The emoji of an organization were not deleted: {error}");
        }
        _ => {}
    }
}

fn folder(server: &str) -> PathBuf {
    let folder = directory::cache().join("emoji");
    // Each test runs in its own thread, and must not see the files of another.
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join(cache::filename_for(server))
}

fn names_path(server: &str) -> PathBuf {
    folder(server).join("names.json")
}
