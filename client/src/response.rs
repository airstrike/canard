//! What a server answers: whether it did what it was asked, and the content.

use reqwest::RequestBuilder;
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};

use crate::error::{Error, Result};

/// The part that every answer has.
#[derive(Debug, Deserialize)]
struct Outcome {
    #[serde(default)]
    result: String,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    code: Option<String>,
}

/// Send a request, and read the content of an answer that says it succeeded.
pub(crate) async fn read<T: DeserializeOwned>(request: RequestBuilder) -> Result<T> {
    take(request.send().await?).await
}

/// Read the content of an answer that says it succeeded.
pub(crate) async fn take<T: DeserializeOwned>(response: reqwest::Response) -> Result<T> {
    parse(&response.bytes().await?)
}

/// Send a request whose answer has no content beside that it succeeded.
pub(crate) async fn done(request: RequestBuilder) -> Result<()> {
    let _: IgnoredAny = read(request).await?;
    Ok(())
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    let outcome: Outcome = serde_json::from_slice(body)?;
    if outcome.result == "success" {
        return Ok(serde_json::from_slice(body)?);
    }
    if outcome.code.as_deref() == Some("BAD_EVENT_QUEUE_ID") {
        return Err(Error::QueueExpired);
    }
    Err(Error::Api {
        msg: outcome.msg.unwrap_or_else(|| "unknown error".to_owned()),
        code: outcome.code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct Sent {
        id: i64,
    }

    fn sent(body: &str) -> Result<Sent> {
        parse(body.as_bytes())
    }

    #[test]
    fn check_result_success() {
        let sent = sent(r#"{"result": "success", "msg": "", "id": 7}"#).unwrap();
        assert_eq!(sent.id, 7);
    }

    #[test]
    fn a_success_without_its_content_is_none() {
        let sent = sent(r#"{"result": "success", "msg": ""}"#);
        assert!(matches!(sent, Err(Error::Json(_))));
    }

    #[test]
    fn check_result_api_error() {
        let body = r#"{"result": "error", "msg": "Invalid API key", "code": "UNAUTHORIZED"}"#;
        match sent(body).unwrap_err() {
            Error::Api { msg, code } => {
                assert_eq!(msg, "Invalid API key");
                assert_eq!(code.as_deref(), Some("UNAUTHORIZED"));
            }
            other => panic!("expected Api error, got: {other:?}"),
        }
    }

    #[test]
    fn check_result_queue_expired() {
        let body = r#"{"result": "error", "msg": "Bad event queue id: ...", "code": "BAD_EVENT_QUEUE_ID"}"#;
        assert!(matches!(sent(body), Err(Error::QueueExpired)));
    }

    #[test]
    fn check_result_missing_result_field() {
        assert!(matches!(sent(r#"{"id": 7}"#), Err(Error::Api { .. })));
        assert!(matches!(sent("<html>"), Err(Error::Json(_))));
    }
}
