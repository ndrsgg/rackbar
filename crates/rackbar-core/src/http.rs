//! One GET with a bearer token. A trait so the tests can answer for the
//! providers.

use std::future::Future;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("timed out")]
    Timeout,
    #[error("the answer was larger than Rackbar reads")]
    TooLarge,
    #[error("{0}")]
    Connection(String),
}

pub trait Transport: Send + Sync + 'static {
    /// The body and the status. Refuses, rather than truncates, a body over
    /// `limit` bytes, and gives up with `Timeout` past `timeout` for the
    /// whole answer, not just between packets.
    fn get(
        &self,
        url: &str,
        token: &str,
        timeout: Duration,
        limit: usize,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send;
}

/// The real network. One client for the life of the process: no cookies, no
/// cache, nothing of a token on disk.
#[derive(Clone)]
pub struct HttpTransport {
    client: reqwest::Client,
}

impl HttpTransport {
    pub fn new() -> Result<Self, TransportError> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("Rackbar/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| TransportError::Connection(error.to_string()))?;
        Ok(Self { client })
    }

    async fn load(&self, url: &str, token: &str, limit: usize) -> Result<Response, TransportError> {
        let connection = |error: reqwest::Error| TransportError::Connection(describe(&error));
        let mut response = self
            .client
            .get(url)
            .bearer_auth(token)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(connection)?;
        if response.content_length().is_some_and(|length| length > limit as u64) {
            return Err(TransportError::TooLarge);
        }
        let status = response.status().as_u16();
        // Read to the ceiling and refuse past it, so a broken or hostile
        // answer cannot make the process grow without bound.
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(connection)? {
            body.extend_from_slice(&chunk);
            if body.len() > limit {
                return Err(TransportError::TooLarge);
            }
        }
        Ok(Response { status, body })
    }
}

impl Transport for HttpTransport {
    async fn get(&self, url: &str, token: &str, timeout: Duration, limit: usize) -> Result<Response, TransportError> {
        tokio::time::timeout(timeout, self.load(url, token, limit)).await.unwrap_or(Err(TransportError::Timeout))
    }
}

/// The innermost cause: "dns error: failed to lookup address" says more than
/// "error sending request".
fn describe(error: &reqwest::Error) -> String {
    let mut source: &dyn std::error::Error = error;
    while let Some(next) = source.source() {
        source = next;
    }
    source.to_string()
}
