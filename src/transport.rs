use reqwest::{blocking::Client, Url};
use serde_json::Value;
use std::path::PathBuf;
use std::{io::Read, time::Instant};
use {reqwest::redirect::Policy, std::time::Duration};

pub type Result<T> = std::result::Result<T, &'static str>;

pub struct Transport {
    client: Client,
    origin: Url,
    subject: String,
    expires: Instant,
    writes: bool,
    pub root: PathBuf,
    scope: Vec<String>,
    platform: String,
    terminal: std::cell::Cell<Option<&'static str>>,
}

pub struct Grant {
    subject: String,
    root: PathBuf,
    platform: String,
    scope: Vec<String>,
    expires: Instant,
    origin: Url,
    writes: bool,
}

pub fn grant(_platform: &str, _subject: &str, _required: &[&str], _write: bool) -> Result<Grant> {
    Err("authorization_missing")
}

impl Transport {
    pub fn open(platform: &str, subject: &str, required: &[&str], write: bool) -> Result<Self> {
        let permit = grant(platform, subject, required, write)?;
        if required.is_empty()
            || permit.subject != subject
            || permit.platform != platform
            || (write && !permit.writes)
            || required
                .iter()
                .any(|op| !permit.scope.iter().any(|key| key == op))
        {
            return Err("permission_denied");
        }
        if permit.expires <= Instant::now() {
            return Err("login_required");
        }
        let origin = &permit.origin;
        if origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
            || origin.password().is_some()
            || !origin.username().is_empty()
        {
            return Err("invalid_origin");
        }
        if origin.scheme() != "https" {
            return Err("invalid_origin");
        }
        let client = Client::builder()
            .https_only(true)
            .no_proxy()
            .http1_only()
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(6))
            .build()
            .map_err(|_| "transport_unavailable")?;
        Ok(Self {
            client,
            origin: permit.origin,
            subject: permit.subject,
            expires: permit.expires,
            writes: permit.writes,
            root: permit.root,
            scope: required.iter().map(|name| name.to_string()).collect(),
            platform: permit.platform,
            terminal: Default::default(),
        })
    }
    pub fn stopped(&self) -> Option<&'static str> {
        self.terminal.get()
    }
    #[cfg(test)]
    pub fn fixture(base: &str, writes: bool) -> Self {
        let origin = Url::parse(base).unwrap();
        assert_eq!(origin.scheme(), "http");
        assert_eq!(origin.host_str(), Some("127.0.0.1"));
        assert_eq!(origin.path(), "/");
        assert!(
            origin.port().is_some() && origin.username().is_empty() && origin.password().is_none()
        );
        Self {
            root: PathBuf::new(),
            scope: vec![],
            platform: String::new(),
            terminal: Default::default(),
            client: Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .retry(reqwest::retry::never())
                .timeout(Duration::from_secs(4))
                .build()
                .unwrap(),
            origin,
            subject: "mocktenant".into(),
            expires: Instant::now() + Duration::from_secs(90),
            writes,
        }
    }

    pub fn subject(&self) -> &str {
        &self.subject
    }

    pub fn read_json(&self, path: &str, data: &Value) -> Result<Value> {
        self.send(
            path,
            Some(("application/json", data.to_string().into_bytes())),
            false,
        )
    }

    pub fn send(&self, path: &str, body: Option<(&str, Vec<u8>)>, write: bool) -> Result<Value> {
        let bytes = self.bytes(path, body, write)?;
        serde_json::from_slice(&bytes).map_err(|_| {
            if write {
                "pending_verification"
            } else {
                "invalid_response"
            }
        })
    }
    pub fn bytes(&self, path: &str, body: Option<(&str, Vec<u8>)>, write: bool) -> Result<Vec<u8>> {
        if let Some(code) = self.stopped() {
            return Err(code);
        }
        let result = self.request(path, body, write);
        if let Err(code) = result {
            if code != "endpoint_denied"
                && code != "write_forbidden"
                && !(cfg!(test) && self.scope.is_empty())
            {
                self.terminal.set(Some(code));
            }
        }
        result
    }
    fn request(&self, path: &str, body: Option<(&str, Vec<u8>)>, write: bool) -> Result<Vec<u8>> {
        if !path.starts_with('/')
            || path.contains('\\')
            || path.contains("..")
            || path.contains('#')
            || path.starts_with("//")
        {
            return Err("endpoint_denied");
        }
        let url = self.origin.join(path).map_err(|_| "endpoint_denied")?;
        if url.origin() != self.origin.origin() {
            return Err("endpoint_denied");
        }
        // No verified endpoint-to-scope contract has been installed.
        if !cfg!(test) || !self.scope.is_empty() {
            return Err("endpoint_denied");
        }
        let mutating = matches!(
            url.path(),
            "/product/tcomment/shopBatchReply"
                | "/product/tcomment/getCommentGptReply"
                | "/api/main/base/putObject"
                | "/api/main/wms/stockin/order/statement/create"
        );
        if (write || mutating) && !self.writes {
            return Err("write_forbidden");
        }
        if Instant::now() >= self.expires {
            return Err("login_required");
        }
        let request = match body {
            Some((mime, data)) => self
                .client
                .post(url)
                .header("Content-Type", mime)
                .body(data),
            None => self.client.get(url),
        };
        let response = request
            .header("Cache-Control", "no-cache, no-store")
            .send()
            .map_err(|_| {
                if write {
                    "pending_verification"
                } else {
                    "transport_error"
                }
            })?;
        match response.status().as_u16() {
            401 => return Err("login_required"),
            403 => return Err("permission_denied"),
            429 => return Err("rate_limited"),
            200..=299 => (),
            _ if write => return Err("pending_verification"),
            _ => return Err("http_error"),
        }
        let mut bytes = Vec::new();
        const LIMIT: u64 = 16 * 1024 * 1024;
        response
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "incomplete_response")?;
        if bytes.len() as u64 > LIMIT {
            return Err("response_too_large");
        }
        if Instant::now() >= self.expires {
            return Err("login_required");
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platforms::stockin::tests::start_mock_server;
    use serde_json::json;

    #[test]
    fn expiry_scope_and_origin_rejected_before_network() {
        let mut client = Transport::fixture("http://127.0.0.1:1", false);
        assert_eq!(
            client.send("//other.invalid", None, false),
            Err("endpoint_denied")
        );
        assert_eq!(
            client.read_json("/product/tcomment/shopBatchReply", &json!({})),
            Err("write_forbidden")
        );
        client.expires = Instant::now();
        assert_eq!(client.send("/fixture", None, false), Err("login_required"));
    }

    #[test]
    fn explicit_read_retry_but_no_redirect_or_automatic_write_retry() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let step = AtomicUsize::new(0);
        let (base, server) = start_mock_server(6, move |_| {
            let status = [503, 200, 302, 403, 429, 503][step.fetch_add(1, Ordering::Relaxed)];
            (status, json!({"ok":true}))
        });
        let net = Transport::fixture(&base, true);
        assert_eq!(net.send("/fixture", None, false), Err("http_error"));
        assert_eq!(net.send("/fixture", None, false).unwrap()["ok"], true);
        assert_eq!(net.send("/fixture", None, false), Err("http_error"));
        assert_eq!(net.send("/fixture", None, false), Err("permission_denied"));
        assert_eq!(net.send("/fixture", None, false), Err("rate_limited"));
        assert_eq!(
            net.send("/fixture", Some(("application/json", vec![])), true),
            Err("pending_verification")
        );
        assert_eq!(server.join().unwrap().len(), 6);
    }
}
