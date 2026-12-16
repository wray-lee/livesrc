use crate::error::Error;
use async_trait::async_trait;
#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// Final URL after redirects (empty/request url for replay without override).
    pub final_url: String,
}

#[async_trait]
pub trait Transport: Send + Sync {
    async fn send(&self, req: &Request) -> Result<Response, Error>;
}

/// Real-network transport (reqwest). Defined here, wired in session.
pub struct HttpTransport {
    pub client: reqwest::Client,
}

#[async_trait]
impl Transport for HttpTransport {
    async fn send(&self, req: &Request) -> Result<Response, Error> {
        let mut b = match req.method.as_str() {
            "GET" => self.client.get(&req.url),
            "POST" => self.client.post(&req.url),
            _ => self.client.request(
                reqwest::Method::from_bytes(req.method.as_bytes()).unwrap_or(reqwest::Method::GET),
                &req.url,
            ),
        };
        for (k, v) in &req.headers {
            b = b.header(k.as_str(), v.as_str());
        }
        if let Some(body) = &req.body {
            b = b.body(body.clone());
        }
        let resp = b
            .send()
            .await
            .map_err(|e| Error::NetworkUnreachable(e.to_string()))?;
        let status = resp.status().as_u16();
        let final_url = resp.url().to_string();
        let headers: Vec<(String, String)> = resp
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_string()))
            .collect();
        let body = resp
            .text()
            .await
            .map_err(|e| Error::NetworkUnreachable(e.to_string()))?;
        Ok(Response {
            status,
            headers,
            body,
            final_url,
        })
    }
}

/// Fixture-replay transport for tests (Seam A). Entries matched by method + url_prefix + body_contains.
pub struct ReplayTransport {
    pub entries: Vec<ReplayEntry>,
}

#[derive(Debug, Clone)]
pub struct ReplayEntry {
    pub method: String,
    pub url_prefix: String,
    pub body_contains: Option<String>,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub final_url: Option<String>,
}

#[async_trait]
impl Transport for ReplayTransport {
    async fn send(&self, req: &Request) -> Result<Response, Error> {
        for e in &self.entries {
            if e.method != req.method {
                continue;
            }
            if !req.url.starts_with(&e.url_prefix) {
                continue;
            }
            if let Some(needle) = &e.body_contains {
                let body = req.body.as_deref().unwrap_or("");
                if !body.contains(needle.as_str()) {
                    continue;
                }
            }
            return Ok(Response {
                status: e.status,
                headers: e.headers.clone(),
                body: e.body.clone(),
                final_url: e.final_url.clone().unwrap_or_else(|| req.url.clone()),
            });
        }
        Err(Error::NetworkUnreachable(format!(
            "no fixture for {} {}",
            req.method, req.url
        )))
    }
}
