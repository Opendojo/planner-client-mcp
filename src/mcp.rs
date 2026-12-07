//! MCP presentation layer.
//!
//! G0 holds only the state injected by `main`: a typed upstream client with no
//! credential surface. Tool registration, annotations, scope gating and
//! untrusted-content framing arrive in G2.

use crate::client::{Client, Transport};

/// State shared by the MCP tools once they are registered.
#[derive(Debug)]
pub struct Server<T: Transport> {
    client: Client<T>,
}

impl<T: Transport> Server<T> {
    /// Build the MCP state from a client constructed by the composition root.
    pub fn new(client: Client<T>) -> Self {
        Self { client }
    }

    /// Borrow the injected upstream client.
    pub fn client(&self) -> &Client<T> {
        &self.client
    }
}
