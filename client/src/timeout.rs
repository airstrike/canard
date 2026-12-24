//! Time limits for requests to a server.

use std::time::Duration;

const MINUTE: u64 = 60;

/// For opening the connection.
pub const CONNECT: Duration = Duration::from_secs(15);
/// For an ordinary request, including the whole response.
pub const ORDINARY: Duration = Duration::from_secs(MINUTE);
/// For registering an event queue. The response has the whole state of the
/// organization, which can be large.
pub const REGISTER: Duration = Duration::from_secs(3 * MINUTE);
/// For polling events. If nothing happens, a server responds after about a
/// minute.
pub const POLL: Duration = Duration::from_secs(5 * MINUTE);
/// For downloading a file.
pub const DOWNLOAD: Duration = Duration::from_secs(5 * MINUTE);
/// For uploading a file, which can take long on a slow connection.
pub const UPLOAD: Duration = Duration::from_secs(30 * MINUTE);

#[cfg(test)]
pub use tests::patience;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::{Client, api, upload};
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;
    use tokio::time::{self, Instant};

    /// How long a request waits for a server that accepts it and never
    /// responds.
    pub async fn patience<T>(
        ask: impl AsyncFnOnce(Client, String) -> Result<T, Error>,
    ) -> Duration {
        const FOREVER: Duration = Duration::from_secs(24 * 60 * MINUTE);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let client = Client::new(&server, "me@example.com", "key");
        let silence = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            stream.read_exact(&mut [0; 16]).await.unwrap();
            // With a paused clock, tokio skips ahead to the next timer, so the
            // test doesn't wait.
            time::pause();
            std::future::pending::<()>().await;
            drop(stream);
        };
        let start = Instant::now();
        let waited = tokio::select! {
            result = time::timeout(FOREVER, ask(client, server)) => {
                assert!(matches!(result, Ok(Err(Error::Http(_)))), "it gives up");
                start.elapsed()
            }
            () = silence => unreachable!(),
        };
        time::resume();
        Duration::from_secs(waited.as_secs())
    }

    #[tokio::test]
    async fn an_ordinary_request_is_given_up_after_a_while() {
        let sent = patience(async |client, _| api::message::send(&client, 1, "a", "b").await);
        assert_eq!(sent.await, ORDINARY);
        let read = patience(async |client, _| api::stream::list_subscribed(&client).await);
        assert_eq!(read.await, ORDINARY);
    }

    #[tokio::test]
    async fn signing_in_is_given_up_after_a_while() {
        let asked = patience(async |_, server| {
            api::auth::fetch_api_key(&server, "me", &"secret".into()).await
        });
        assert_eq!(asked.await, ORDINARY);
    }

    #[tokio::test]
    async fn files_have_more_time() {
        let thumbnail = patience(async |client, server| {
            let path = upload::Path::parse(&server, "/user_uploads/2/cat.png").unwrap();
            api::upload::thumbnail(&client, &path).await
        });
        assert_eq!(thumbnail.await, DOWNLOAD);
        let uploaded = patience(async |client, _| {
            api::upload::post(&client, "cat.png", b"meow".to_vec()).await
        });
        assert_eq!(uploaded.await, UPLOAD);
    }
}
