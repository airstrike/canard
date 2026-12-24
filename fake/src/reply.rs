//! A successful response.

use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

/// A JSON object, sent with Zulip's `result` and `msg` added.
#[derive(Debug, Clone)]
pub struct Reply(Value);

impl Reply {
    /// A success without any data.
    pub fn done() -> Self {
        Self(json!({}))
    }
}

impl From<Value> for Reply {
    fn from(value: Value) -> Self {
        Self(value)
    }
}

impl IntoResponse for Reply {
    fn into_response(mut self) -> Response {
        self.0["result"] = json!("success");
        self.0["msg"] = json!("");
        axum::Json(self.0).into_response()
    }
}
