//! Typed upstream client re-exported from `planner-client` (ADR-0001).
//!
//! The library owns JSON:API envelopes, the vendor media type, Bearer
//! injection, ETag handling, transport and typed errors. This façade adds no
//! business logic; MCP-specific retry, CA-file and error presentation policy
//! belongs to this crate's own layers.

pub use planner_client::{
    Client, ClientBuilder, ETag, Error, ErrorKind, Method, Problem, Request, ReqwestTransport,
    Response, TaskId, Transport, TransportError, TransportErrorKind,
};
