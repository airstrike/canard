//! The `topics_policy` field on a Zulip channel (and realm).
//!
//! Introduced in Zulip feature level 392. Says whether the empty / general
//! chat topic is permitted, and whether named topics are permitted.
//!
//! Wire format is a snake_case string; older servers omit the field entirely
//! (represented as `Option<Policy>` on the parent struct, parsed as
//! `None`).
//!
//! See <https://zulip.com/api/register-queue> for reference.

use serde::{Deserialize, Serialize};

/// Whether a channel (or realm default) permits named topics, the empty
/// "general chat" topic, or both.
///
/// `Inherit` on a channel defers to the realm-level `realm_topics_policy`.
/// The "forum" shape in Canard's sidebar corresponds to
/// [`Policy::DisableEmptyTopic`] once inheritance is resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Policy {
    /// Defer to the realm-level default (`realm_topics_policy`).
    Inherit,
    /// Named topics and the empty topic are both allowed.
    AllowEmptyTopic,
    /// Named topics only; the empty topic is disabled. This is Canard's
    /// "forum" shape.
    DisableEmptyTopic,
    /// Empty topic only; named topics are disabled. Rare.
    EmptyTopicOnly,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_each_variant() {
        for (variant, wire) in [
            (Policy::Inherit, "\"inherit\""),
            (Policy::AllowEmptyTopic, "\"allow_empty_topic\""),
            (Policy::DisableEmptyTopic, "\"disable_empty_topic\""),
            (Policy::EmptyTopicOnly, "\"empty_topic_only\""),
        ] {
            let serialized = serde_json::to_string(&variant).unwrap();
            assert_eq!(serialized, wire, "{variant:?} should serialize to {wire}");
            let parsed: Policy = serde_json::from_str(wire).unwrap();
            assert_eq!(parsed, variant);
        }
    }

    #[test]
    fn unknown_variant_fails_to_deserialize() {
        // Direct deserialization of an unknown string errs. Callers that want
        // to tolerate future variants must parse into `Option<Policy>`
        // via an intermediate `Value` and treat a failing parse as `None`
        // (see `Stream::from_value`).
        let result: Result<Policy, _> = serde_json::from_str("\"future_policy\"");
        assert!(result.is_err());
    }
}
