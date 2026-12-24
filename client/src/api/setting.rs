//! Changing the settings that the signed-in user has for a whole organization.

use serde::Deserialize;

use crate::error::{self, Error};
use crate::event_queue::setting::Name;
use crate::response;
use crate::zulip;

/// Turn a setting on or off.
pub async fn set(client: &zulip::Client, name: Name, value: bool) -> error::Result<()> {
    #[derive(Deserialize)]
    struct Content {
        #[serde(default)]
        ignored_parameters_unsupported: Vec<String>,
    }

    let name = name.to_wire();
    let request = client
        .patch("/api/v1/settings")
        .form(&[(name, value.to_string())]);
    let content: Content = response::read(request).await?;
    // A server responds with success even if it doesn't know the setting, and
    // lists the setting here.
    let mut ignored = content.ignored_parameters_unsupported.iter();
    if ignored.any(|it| it == name) {
        return Err(Error::Unsupported(name));
    }
    Ok(())
}
