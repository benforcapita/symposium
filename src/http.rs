//! HTTP client abstraction for testability.
//!
//! Provides a [`HttpFetch`] trait so production code uses `reqwest` while tests
//! inject mock responses without needing a live TCP listener.

use std::sync::Mutex;

use async_trait::async_trait;

/// Raw HTTP response returned by [`HttpFetch`] implementations.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// Errors that can occur during HTTP fetch operations.
#[derive(Debug, thiserror::Error)]
pub enum HttpFetchError {
    #[error("request failed: {0}")]
    Request(String),
    #[error("HTTP {status}: {body}")]
    Status { status: u16, body: String },
    #[error("JSON parse error: {0}")]
    Parse(String),
}

/// Abstraction over HTTP requests, allowing tests to inject mock responses.
#[async_trait]
pub trait HttpFetch: Send + Sync {
    async fn post(
        &self,
        url: &str,
        headers: Vec<(String, String)>,
        body: &serde_json::Value,
    ) -> Result<HttpResponse, HttpFetchError>;

    async fn get(&self, url: &str) -> Result<HttpResponse, HttpFetchError>;
}

/// Production HTTP client backed by `reqwest`.
pub struct ReqwestClient {
    client: reqwest::Client,
}

impl ReqwestClient {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for ReqwestClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl HttpFetch for ReqwestClient {
    async fn post(
        &self,
        url: &str,
        headers: Vec<(String, String)>,
        body: &serde_json::Value,
    ) -> Result<HttpResponse, HttpFetchError> {
        let mut req = self.client.post(url).json(body);
        for (key, value) in &headers {
            req = req.header(key.as_str(), value.as_str());
        }
        let resp = req
            .send()
            .await
            .map_err(|e| HttpFetchError::Request(e.to_string()))?;
        let status = resp.status().as_u16();
        let text = resp
            .text()
            .await
            .map_err(|e| HttpFetchError::Request(e.to_string()))?;
        Ok(HttpResponse { status, body: text })
    }

    async fn get(&self, url: &str) -> Result<HttpResponse, HttpFetchError> {
        let resp = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| HttpFetchError::Request(e.to_string()))?;
        let status = resp.status().as_u16();
        let text = resp
            .text()
            .await
            .map_err(|e| HttpFetchError::Request(e.to_string()))?;
        Ok(HttpResponse { status, body: text })
    }
}

/// Mock HTTP client for tests. Returns responses from a preset sequence.
#[derive(Debug, Default)]
pub struct MockFetch {
    responses: Mutex<Vec<(String, HttpResponse)>>,
}

impl MockFetch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueue a response for the next request matching the given URL path substring.
    pub fn push(&self, path: &str, response: HttpResponse) {
        self.responses
            .lock()
            .unwrap()
            .push((path.to_string(), response));
    }
}

#[async_trait]
impl HttpFetch for MockFetch {
    async fn post(
        &self,
        url: &str,
        _headers: Vec<(String, String)>,
        _body: &serde_json::Value,
    ) -> Result<HttpResponse, HttpFetchError> {
        let mut responses = self.responses.lock().unwrap();
        let idx = responses
            .iter()
            .position(|(p, _)| url.contains(p))
            .ok_or_else(|| HttpFetchError::Request(format!("no mock response for POST {url}")))?;
        Ok(responses.remove(idx).1)
    }

    async fn get(&self, url: &str) -> Result<HttpResponse, HttpFetchError> {
        let mut responses = self.responses.lock().unwrap();
        let idx = responses
            .iter()
            .position(|(p, _)| url.contains(p))
            .ok_or_else(|| HttpFetchError::Request(format!("no mock response for GET {url}")))?;
        Ok(responses.remove(idx).1)
    }
}
