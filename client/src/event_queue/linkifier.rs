//! The linkifiers of the organization.

use canard_model::linkifier::Linkifier;
use serde_json::Value;

/// Read the `realm_linkifiers` of a register response or of an event. Both
/// contain the whole list. Its order decides which linkifier applies first.
pub(crate) fn from_value(body: &Value) -> Option<Vec<Linkifier>> {
    let linkifiers = body.get("realm_linkifiers")?.as_array()?;
    let read = linkifiers.iter().filter_map(Linkifier::from_value);
    Some(read.collect())
}
