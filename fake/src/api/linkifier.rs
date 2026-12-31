//! Changes to the linkifiers of the organization.

use axum::extract::{Path, State};
use serde_json::json;

use super::caller::Caller;
use crate::Error;
use crate::fields::Fields;
use crate::reply::Reply;
use crate::server::Shared;

/// Add a linkifier.
pub async fn add(State(shared): State<Shared>, _: Caller, fields: Fields) -> Result<Reply, Error> {
    let pattern = fields.required("pattern")?;
    let template = fields.required("url_template")?;
    let id = shared.change(|organization| organization.add_linkifier(pattern, template));
    Ok(json!({"id": id}).into())
}

/// Remove a linkifier.
pub async fn remove(
    State(shared): State<Shared>,
    _: Caller,
    Path(id): Path<i64>,
) -> Result<Reply, Error> {
    shared.change(|organization| organization.remove_linkifier(id))?;
    Ok(Reply::done())
}
