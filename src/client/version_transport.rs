//! Normalize the server's ETag header into `attributes.version` (ADR-0008).
//!
//! `planner-server` sends `"v{n}"` in `ETag` but omits `version` from the
//! JSON:API attributes; `planner-client` needs that field when decoding. This
//! adapter injects it from the authoritative header, without changing any
//! other part of the response.

use serde_json::{Value, json};

use super::{Request, Response, Transport, TransportError};

/// Wraps a transport and repairs the ETag-derived version field.
#[derive(Clone, Debug)]
pub struct VersionTransport<T> {
    inner: T,
}

impl<T> VersionTransport<T> {
    /// Wrap an inner transport.
    pub fn new(inner: T) -> Self {
        Self { inner }
    }
}

impl<T: Transport> Transport for VersionTransport<T> {
    async fn send(&self, request: Request) -> Result<Response, TransportError> {
        let mut response = self.inner.send(request).await?;
        let Some(version) = response.header("etag").and_then(parse_version) else {
            return Ok(response);
        };
        let Ok(mut document) = serde_json::from_slice::<Value>(&response.body) else {
            return Ok(response);
        };

        let mut changed = false;
        if let Some(data) = document.get_mut("data") {
            match data {
                Value::Object(resource) => changed |= add_version(resource, version),
                Value::Array(items) => {
                    for item in items.iter_mut().filter_map(Value::as_object_mut) {
                        changed |= add_version(item, version);
                    }
                }
                _ => {}
            }
        }
        if changed && let Ok(bytes) = serde_json::to_vec(&document) {
            response.body = bytes;
        }
        Ok(response)
    }
}

fn add_version(resource: &mut serde_json::Map<String, Value>, version: u64) -> bool {
    let Some(attributes) = resource
        .get_mut("attributes")
        .and_then(Value::as_object_mut)
    else {
        return false;
    };
    if attributes.contains_key("version") {
        return false;
    }
    attributes.insert("version".to_owned(), json!(version));
    true
}

fn parse_version(etag: &str) -> Option<u64> {
    etag.trim()
        .trim_matches('"')
        .strip_prefix('v')?
        .parse::<u64>()
        .ok()
}
