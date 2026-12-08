//! Typed upstream client re-exported from `planner-client` (ADR-0001).
//!
//! The library owns JSON:API envelopes, the vendor media type, Bearer
//! injection, ETag handling, transport and typed errors. This façade adds no
//! business logic. MCP-specific error presentation belongs to the MCP layer;
//! the bounded retry policy lives in [`retry`] (ADR-0002).

pub mod retry;
pub mod version_transport;

pub use planner_client::{
    Client, ClientBuilder, ETag, Error, ErrorKind, Method, Problem, Request, ReqwestTransport,
    Response, TaskId, Transport, TransportError, TransportErrorKind,
};
