//! Presence status and info parsed from the Zulip slim-presence format.
//!
//! The Zulip server exposes presence data in two related shapes:
//!
//! 1. Aggregated form (returned by `/api/v1/register` with
//!    `slim_presence=true` and by fetch_event_types): per-user records of
//!    `{active_timestamp, idle_timestamp}`.
//! 2. Client-keyed form (emitted in presence events): a map keyed by
//!    client name (e.g. `"website"`) whose values carry `status` and
//!    `timestamp` fields.
//!
//! Both shapes describe "the most recent activity we know of for a user,"
//! just at different granularities. [`Info::from_slim`] accepts either.

use serde_json::Value;

/// A user's high-level presence status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Status {
    /// The user is actively using a client.
    Active,
    /// The user has a client connected but is idle.
    Idle,
    /// The user has no known active client.
    Offline,
}

/// A parsed presence record for a single user.
#[derive(Debug, Clone)]
pub struct Info {
    /// The user this record describes.
    pub user_id: i64,
    /// Aggregated status derived from the underlying record.
    pub status: Status,
    /// Unix seconds of last activity, if reported.
    pub last_active: Option<i64>,
}

impl Status {
    /// Parse the wire value of a presence status string.
    ///
    /// The wire only carries `"active"` and `"idle"`; [`Status::Offline`]
    /// is derived semantically (e.g. no recent timestamp) and has no wire
    /// form.
    pub(crate) fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "active" => Some(Self::Active),
            "idle" => Some(Self::Idle),
            _ => None,
        }
    }
}

impl Info {
    /// Parse a single user's slim-format presence entry.
    ///
    /// `user_id` comes from the outer map key; `v` is the inner record,
    /// which may be in either aggregated or client-keyed form (see the
    /// module docs). Returns `None` if the record is unrecognizable.
    pub(crate) fn from_slim(user_id: i64, v: &Value) -> Option<Self> {
        let obj = v.as_object()?;

        // Aggregated form: {active_timestamp, idle_timestamp}.
        if obj.contains_key("active_timestamp") || obj.contains_key("idle_timestamp") {
            let active_ts = obj
                .get("active_timestamp")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let idle_ts = obj
                .get("idle_timestamp")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            let status = if active_ts > 0 && active_ts >= idle_ts {
                Status::Active
            } else if idle_ts > 0 {
                Status::Idle
            } else {
                Status::Offline
            };

            let last_active = match active_ts.max(idle_ts) {
                n if n > 0 => Some(n),
                _ => None,
            };

            return Some(Self {
                user_id,
                status,
                last_active,
            });
        }

        // Client-keyed form: {client_name: {status, timestamp}}.
        // Pick the status of the client with the most recent timestamp.
        let mut best_status = Status::Offline;
        let mut best_timestamp: i64 = 0;

        for (_client_name, client_data) in obj {
            let timestamp = client_data
                .get("timestamp")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            if timestamp >= best_timestamp {
                best_timestamp = timestamp;
                best_status = client_data
                    .get("status")
                    .and_then(|v| v.as_str())
                    .and_then(Status::from_wire)
                    .unwrap_or(Status::Offline);
            }
        }

        let last_active = if best_timestamp > 0 {
            Some(best_timestamp)
        } else {
            None
        };

        Some(Self {
            user_id,
            status: best_status,
            last_active,
        })
    }

    /// Parse the `presences` map from a register response.
    ///
    /// Keys are stringified user ids; values are slim records (aggregated
    /// or client-keyed). Entries whose key is not a valid i64, whose
    /// value fails [`Info::from_slim`], or whose resulting status is
    /// [`Status::Offline`] are dropped: whoever is not there is offline.
    pub(crate) fn parse_initial(v: &Value) -> Vec<Self> {
        let Some(obj) = v.as_object() else {
            return Vec::new();
        };

        obj.iter()
            .filter_map(|(user_id_str, data)| {
                let user_id: i64 = user_id_str.parse().ok()?;
                let info = Self::from_slim(user_id, data)?;
                (info.status != Status::Offline).then_some(info)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_from_wire_recognizes_active_and_idle() {
        assert_eq!(Status::from_wire("active"), Some(Status::Active));
        assert_eq!(Status::from_wire("idle"), Some(Status::Idle));
    }

    #[test]
    fn status_from_wire_rejects_unknown() {
        assert_eq!(Status::from_wire("offline"), None);
        assert_eq!(Status::from_wire(""), None);
        assert_eq!(Status::from_wire("mystery"), None);
    }

    #[test]
    fn from_slim_aggregated_active_when_active_ts_is_recent() {
        let v = serde_json::json!({
            "active_timestamp": 100,
            "idle_timestamp": 50,
        });
        let info = Info::from_slim(42, &v).unwrap();
        assert_eq!(info.user_id, 42);
        assert_eq!(info.status, Status::Active);
        assert_eq!(info.last_active, Some(100));
    }

    #[test]
    fn from_slim_aggregated_idle_when_only_idle_ts() {
        let v = serde_json::json!({
            "idle_timestamp": 50,
        });
        let info = Info::from_slim(42, &v).unwrap();
        assert_eq!(info.status, Status::Idle);
        assert_eq!(info.last_active, Some(50));
    }

    #[test]
    fn from_slim_aggregated_offline_when_no_timestamps() {
        let v = serde_json::json!({
            "active_timestamp": 0,
            "idle_timestamp": 0,
        });
        let info = Info::from_slim(42, &v).unwrap();
        assert_eq!(info.status, Status::Offline);
        assert_eq!(info.last_active, None);
    }

    #[test]
    fn from_slim_client_keyed_picks_latest() {
        let v = serde_json::json!({
            "website": {"status": "idle", "timestamp": 100},
            "mobile":  {"status": "active", "timestamp": 200},
        });
        let info = Info::from_slim(42, &v).unwrap();
        assert_eq!(info.status, Status::Active);
        assert_eq!(info.last_active, Some(200));
    }

    #[test]
    fn from_slim_rejects_non_object() {
        assert!(Info::from_slim(42, &serde_json::Value::Null).is_none());
    }

    #[test]
    fn parse_initial_skips_offline_entries() {
        let v = serde_json::json!({
            "1": {"active_timestamp": 100, "idle_timestamp": 0},
            "2": {"active_timestamp": 0, "idle_timestamp": 0},
            "3": {"idle_timestamp": 50},
        });
        let mut parsed = Info::parse_initial(&v);
        parsed.sort_by_key(|i| i.user_id);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].user_id, 1);
        assert_eq!(parsed[0].status, Status::Active);
        assert_eq!(parsed[1].user_id, 3);
        assert_eq!(parsed[1].status, Status::Idle);
    }

    #[test]
    fn parse_initial_skips_non_integer_keys() {
        let v = serde_json::json!({
            "42": {"active_timestamp": 100},
            "not-a-number": {"active_timestamp": 100},
        });
        let parsed = Info::parse_initial(&v);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].user_id, 42);
    }

    #[test]
    fn parse_initial_empty_on_missing_object() {
        assert!(Info::parse_initial(&serde_json::Value::Null).is_empty());
    }
}
