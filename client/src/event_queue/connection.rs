//! Registers an event queue, polls it, and reconnects when that fails.

use sipper::{Never, Sipper, sipper};

use super::{Signal, backoff, channel, parse, registration};
use crate::{error, response, timeout, zulip};

/// Connect to a Zulip event queue. Returns a Sipper that yields Events.
///
/// The loop: register -> poll -> dispatch events -> on error, reconnect. The
/// delay grows with each request that brings no new events, so that no response
/// of a server can make this loop flood it.
pub fn connect(client: zulip::Client) -> impl Sipper<Never, Signal> {
    sipper(async move |mut output| {
        let mut backoff = backoff::Backoff::new();

        loop {
            // Register event queue
            let registration = match registration::register(&client).await {
                Ok(r) => r,
                Err(e) => {
                    let delay = backoff.advance();
                    tracing::warn!("failed to register event queue: {e}; retrying in {delay:?}");
                    tokio::time::sleep(delay).await;
                    continue;
                }
            };

            let queue_id = registration.queue_id;
            let mut policy = registration.policy;
            let mut last_event_id = registration.last_event_id;

            // Emit initial state
            output.send(Signal::Connected(registration.initial)).await;

            // Poll loop
            loop {
                match poll_events(&client, &queue_id, last_event_id, &mut policy).await {
                    Ok(batch) => {
                        for event in batch.events {
                            output.send(Signal::Dispatch(event)).await;
                        }
                        if let Some(id) = batch.last_event_id {
                            last_event_id = id;
                            backoff.reset();
                        } else {
                            // A server holds the request open while there are
                            // no events, so an empty response is unexpected.
                            let delay = backoff.advance();
                            tracing::warn!("poll without new events, next in {delay:?}");
                            tokio::time::sleep(delay).await;
                        }
                    }
                    Err(error::Error::QueueExpired) => {
                        tracing::warn!("event queue expired, re-registering");
                        break; // Break inner loop to re-register
                    }
                    Err(e) => {
                        tracing::warn!("event poll error: {e}");
                        break; // Break to reconnect
                    }
                }
            }

            output.send(Signal::Disconnected).await;

            // The delay is only reset by new events, and not by registering.
            let delay = backoff.advance();
            tracing::info!("reconnecting in {delay:?}");
            tokio::time::sleep(delay).await;
        }
    })
}

/// Poll for events from an existing event queue.
async fn poll_events(
    client: &zulip::Client,
    queue_id: &str,
    last_event_id: i64,
    policy: &mut channel::Policy,
) -> error::Result<parse::Batch> {
    let request = client.get("/api/v1/events").timeout(timeout::POLL).query(&[
        ("queue_id", queue_id),
        ("last_event_id", &last_event_id.to_string()),
    ]);
    let body: serde_json::Value = response::read(request).await?;
    Ok(parse::batch(&body, last_event_id, policy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn events_are_waited_for_longer_than_a_server_holds_on() {
        let polled = timeout::patience(async |client, _| {
            poll_events(&client, "queue", 1, &mut channel::Policy::default()).await
        });
        assert_eq!(polled.await, timeout::POLL);
        let registered =
            timeout::patience(async |client, _| registration::register(&client).await.map(|_| ()));
        assert_eq!(registered.await, timeout::REGISTER);
    }
}
